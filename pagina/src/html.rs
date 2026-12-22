//! The HTML parser (HTML Standard, 13.2): the tokens, then the construction of the tree with its error recovery (formatting
//! elements, foster parenting, templates, foreign content). It works on any `Pagina`, only through the trait. The test page
//! (`arbore.rs`) reads everything with it; the bridge itself uses it where the standard cleans or streams HTML while it is
//! being read (`setHTML`, `streamHTML`): the parser of the browser (`web/`) needs to know nothing about those.

use crate::curat::{Fate, Rules};
use crate::{encoding, entity_table};
use crate::tree::*;
use alloc::borrow::ToOwned;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub struct Parser {
    src: Vec<char>,
    pos: usize,
    doc: Node,
    /// Fragment mode: the context element (its `node` is 0).
    ctx: Option<Open>,
    stack: Vec<Open>,
    /// The list of active formatting elements.
    active: Vec<Active>,
    mode: Mode,
    /// The stack of template insertion modes.
    templates: Vec<Mode>,
    head: Option<Open>,
    form: Option<Node>,
    frameset_ok: bool,
    /// Foster parenting is on.
    foster: bool,
    /// `<noscript>` is text: the page runs scripts.
    scripting: bool,
    done: bool,
    /// More of the text will come (`feed`).
    open: bool,
    /// The last piece ended with a CR: a LF that follows belongs to it.
    cr: bool,
    /// After `<plaintext>`: all the rest is text.
    plain: bool,
    /// The text of a fragment whose context takes only text: `Some(true)` = with character references.
    raw: Option<bool>,
    /// A LF that comes next is dropped (after `<pre>`, `<textarea>`).
    skip_lf: bool,
    text: String,
    /// A script that has just ended.
    script: Option<Node>,
    /// (place, line) of the text of the last script.
    script_at: (usize, u32),
    /// The column (from 1) of `script_at`.
    script_col: u32,
    /// Where `document.write` puts its text, counted from the end; one for each script that runs inside another's writing.
    points: Vec<usize>,
    /// A written script waits: nothing more is read.
    blocked: bool,
    /// The cleaning rules, and the elements that they keep out of the tree.
    rules: Option<Rc<Rules>>,
    ghosts: BTreeMap<Node, Ghost>,
    /// The root of a fragment is a place in a living tree: new children go before this node.
    before: Option<Node>,
    /// In a living tree: the nodes put there, and the texts that grew, with what they were.
    log: Option<Vec<Node>>,
    grown: Vec<(Node, String)>,
    /// In a living tree: an element whose text has not ended yet.
    half: Option<Half>,
    /// The place in the living tree is gone: something was dropped.
    lost: bool,
    /// `<template shadowrootmode>` that stay templates: the element around them is the root, or is not in the tree.
    plain_templates: Vec<Node>,
    /// Scripts without an end tag: they never run.
    unfinished: Vec<Node>,
    /// Fields that were put outside of the form they belong to (a form among the rows of a table): (field, form).
    fields: Vec<(Node, Node)>,
    /// Scripts whose tag had an attribute twice: no nonce is believed of them (`Pagina::parser_doubled`).
    doubled: Vec<Node>,
    /// `<template for>` open now: what is in them goes to a place marked before.
    patches: Vec<Patch>,
    /// What the page has to do now for one of them (`next_patch`); true = it has ended.
    due: Option<(Patch, bool)>,
    /// The marks `<?start?>` and `<?marker?>` of the tree with this top, by name; `None` = scripts may have moved them.
    marks: Option<(Node, BTreeMap<String, Vec<Node>>)>,
    /// Nodes taken out of the tree here: nobody needs them.
    gone: Vec<Node>,
    merged: Vec<Node>,
    /// The names of the custom elements that the scripts have defined: the parser stops at them, so that they are made by their class.
    customs: BTreeSet<String>,
    /// The custom element that is being made: it goes into the tree when the parser goes on.
    making: Option<(Open, Place)>,
}

/// `<template for="name">`: its content replaces what is between `<?start name="name"?>` and its `<?end?>` (or the end of the parent), or
/// goes where `<?marker name="name"?>` is.
#[derive(Clone, Copy)]
struct Patch {
    /// The template: read, never in the tree.
    node: Node,
    parent: Node,
    start: Option<Node>,
    /// The `<?end?>` or the `<?marker?>`: the content goes before it, as long as it stays in the same parent.
    end: Option<Node>,
}

/// An element that has only text, read in part.
struct Half {
    name: Rc<str>,
    decode: bool,
    /// Where its text begins, and how far it is already in the tree.
    from: usize,
    done: usize,
}

/// What has changed in a living tree since the last time (`Parser::changes`).
pub struct Changes {
    /// The texts that grew, with what they were.
    pub grown: Vec<(Node, String)>,
    pub new: Vec<Node>,
    pub lost: bool,
    /// The element whose text has not ended yet.
    pub half: Option<Node>,
}

/// An element that was read but is not in the tree.
#[derive(Clone, Copy)]
enum Ghost {
    /// Removed: it has its children, and none of them is seen.
    Gone,
    /// Replaced by its children: they go where it would be.
    Open(Option<Place>),
}

/// A parent, and the child before which something goes.
type Place = (Node, Option<Node>);

#[derive(Clone)]
struct Open {
    node: Node,
    ns: &'static str,
    name: Rc<str>,
    /// `<annotation-xml>` that holds HTML.
    holds_html: bool,
}

impl Open {
    fn is(&self, name: &str) -> bool {
        self.ns == HTML_NS && &*self.name == name
    }
    fn any(&self, names: &[&str]) -> bool {
        self.ns == HTML_NS && names.contains(&&*self.name)
    }
    /// "MathML text integration point"
    fn math_text(&self) -> bool {
        self.ns == MATHML_NS && matches!(&*self.name, "mi" | "mo" | "mn" | "ms" | "mtext")
    }
    /// "HTML integration point"
    fn html_point(&self) -> bool {
        self.holds_html || self.ns == SVG_NS && matches!(&*self.name, "foreignObject" | "desc" | "title")
    }
    fn special(&self) -> bool {
        match self.ns {
            HTML_NS => SPECIAL.contains(&&*self.name),
            MATHML_NS => self.math_text() || &*self.name == "annotation-xml",
            SVG_NS => matches!(&*self.name, "foreignObject" | "desc" | "title"),
            _ => false,
        }
    }
    /// Stops the search for an open element ("in scope").
    fn stops(&self) -> bool {
        match self.ns {
            HTML_NS => matches!(&*self.name, "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "select" | "template"),
            _ => self.special(),
        }
    }
}

enum Active {
    Marker,
    El(Open, Rc<Vec<(String, String)>>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    InTable,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    self_closing: bool,
    /// An attribute came twice (the second is dropped).
    doubled: bool,
}

enum Token {
    Start(Tag),
    End(String),
    Comment(String),
    Instruction(String, String),
    Doctype { name: Option<String>, public: Option<String>, system: Option<String>, quirks: bool },
    Text(String),
    Eof,
}

/// What a mode has done with a token.
enum Flow {
    Done,
    /// The mode has changed: the same token again.
    Again,
}
use Flow::{Again, Done};

const SPECIAL: &[&str] = &[
    "address", "applet", "area", "article", "aside", "base", "basefont", "bgsound", "blockquote", "body", "br", "button", "caption", "center", "col",
    "colgroup", "dd", "details", "dir", "div", "dl", "dt", "embed", "fieldset", "figcaption", "figure", "footer", "form", "frame", "frameset", "h1",
    "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "hr", "html", "iframe", "img", "input", "keygen", "li", "link", "listing", "main",
    "marquee", "menu", "meta", "nav", "noembed", "noframes", "noscript", "object", "ol", "p", "param", "plaintext", "pre", "script", "search",
    "section", "select", "source", "style", "summary", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead", "title", "tr",
    "track", "ul", "wbr", "xmp",
];
const FORMATTING: &[&str] = &["a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u"];
const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
const IMPLIED: &[&str] = &["dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc"];
const TABLE_PLACES: &[&str] = &["table", "tbody", "tfoot", "thead", "tr"];
/// How many formatting elements are remembered: more come only from pages made to hurt.
const MOST_ACTIVE: usize = 256;
/// Depth limit of the stack of open elements: deeper elements become siblings.
const MOST_OPEN: usize = 512;

const BREAKOUT: &[&str] = &[
    "b", "big", "blockquote", "body", "br", "center", "code", "dd", "div", "dl", "dt", "em", "embed", "h1", "h2", "h3", "h4", "h5", "h6", "head",
    "hr", "i", "img", "li", "listing", "menu", "meta", "nobr", "ol", "p", "pre", "ruby", "s", "small", "span", "strong", "strike", "sub", "sup",
    "table", "tt", "u", "ul", "var",
];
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

/// How the text of an element is read: `Some(true)` = text with character references, `Some(false)` = only text.
fn raw_kind(name: &str, scripting: bool) -> Option<bool> {
    match name {
        "title" | "textarea" => Some(true),
        "style" | "xmp" | "iframe" | "noembed" | "noframes" | "script" | "plaintext" => Some(false),
        "noscript" if scripting => Some(false),
        _ => None,
    }
}

/// The tag whose name begins here, and how long it is. (Its end is searched for without copying the whole rest.)
fn read_tag(rest: &[char]) -> Option<(Tag, usize)> {
    let mut take = 256;
    loop {
        let cut = rest.len().min(take);
        let mut p = Parser::tokens(&rest[..cut]);
        if let Some(t) = p.tag_body() {
            return Some((t, p.pos));
        }
        if cut == rest.len() {
            return None;
        }
        take *= 8;
    }
}

/// How much of this text does not end inside the name of a character (`&am`).
fn open_name(t: &[char]) -> usize {
    let from = t.len().saturating_sub(32);
    match t[from..].iter().rposition(|c| *c == '&') {
        Some(i) if t[from + i + 1..].iter().all(|c| c.is_ascii_alphanumeric() || *c == '#') => from + i,
        _ => t.len(),
    }
}

/// The end of the text of a raw element that begins at `from`: (where `</name` is, where the text goes on after it; `None` =
/// the text ends inside that tag). `None` = its end is not here.
fn raw_end(src: &[char], from: usize, name: &str) -> Option<(usize, Option<usize>)> {
    let is = |i: usize, w: &str| w.chars().enumerate().all(|(k, c)| src.get(i + k).is_some_and(|d| d.eq_ignore_ascii_case(&c)));
    let ends = |i: usize| src.get(i).is_some_and(|c| is_ascii_ws(*c) || matches!(c, '/' | '>'));
    let script = name == "script";
    // Inside `<!--` of a script, and inside a `<script>` written there: an end tag closes only that one.
    let (mut hidden, mut twice, mut i) = (false, false, from);
    while i < src.len() {
        if hidden && is(i, "-->") {
            (hidden, twice) = (false, false);
            i += 3;
            continue;
        }
        if src[i] != '<' {
            i += 1;
            continue;
        }
        if src.get(i + 1) == Some(&'/') && is(i + 2, name) && ends(i + 2 + name.len()) {
            if !twice {
                // (The end tag may have attributes.)
                return Some((i, read_tag(&src[i + 2..]).map(|(_, n)| i + 2 + n)));
            }
            twice = false;
            i += 2 + name.len();
            continue;
        }
        if script && !hidden && is(i, "<!--") {
            hidden = true;
            i += 2;
            continue;
        }
        if hidden && !twice && is(i, "<script") && ends(i + 7) {
            twice = true;
            i += 7;
            continue;
        }
        i += 1;
    }
    None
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
    /// `ctx` = (namespace, name) of the context element, `frag` = where the children of the root go: `doc` for a document.
    pub fn new(text: &str, doc: Node, frag: Option<(Node, (String, String))>) -> Self {
        let mut new = Self::tokens(&[]);
        new.doc = doc;
        if let Some((root, (ns, name))) = frag {
            let ns = if ns == HTML_NS { HTML_NS } else if ns == SVG_NS { SVG_NS } else if ns == MATHML_NS { MATHML_NS } else { "" };
            if ns == HTML_NS {
                new.raw = raw_kind(&name, true);
            }
            if ns == HTML_NS && name == "template" {
                new.templates.push(Mode::InTemplate);
            }
            new.ctx = Some(Open { node: 0, ns, name: name.as_str().into(), holds_html: false });
            new.stack.push(Open { node: root, ns: HTML_NS, name: "html".into(), holds_html: false });
            new.reset_mode();
        }
        new.feed(text, true);
        new
    }

    fn tokens(src: &[char]) -> Self {
        Parser {
            src: src.to_vec(), pos: 0, doc: 0, ctx: None, stack: Vec::new(), active: Vec::new(), mode: Mode::Initial, templates: Vec::new(), head: None, form: None, frameset_ok: true,
            foster: false, scripting: true, done: false, open: false, cr: false, plain: false, raw: None, skip_lf: false, text: String::new(), script: None, script_at: (0, 1), script_col: 1,
            points: Vec::new(), blocked: false, rules: None, ghosts: BTreeMap::new(), before: None, log: None, grown: Vec::new(), half: None, lost: false, plain_templates: Vec::new(), unfinished: Vec::new(), fields: Vec::new(), doubled: Vec::new(),
            patches: Vec::new(), due: None, marks: None, gone: Vec::new(), merged: Vec::new(), customs: BTreeSet::new(), making: None,
        }
    }

    /// The page does not run scripts: what is inside `<noscript>` counts.
    pub fn without_scripts(mut self) -> Self {
        self.scripting = false;
        if self.ctx.as_ref().is_some_and(|c| c.is("noscript")) {
            self.raw = None;
        }
        self
    }

    /// The context is an `annotation-xml` that holds HTML.
    pub fn in_html_point(mut self) -> Self {
        if let Some(c) = &mut self.ctx {
            c.holds_html = true;
        }
        self
    }

    /// The form around the context element.
    pub fn in_form(mut self, form: Option<Node>) -> Self {
        self.form = form;
        self
    }

    /// Cleaned by these rules.
    pub fn cleaned(mut self, rules: Option<Rc<Rules>>) -> Self {
        self.rules = rules;
        self
    }

    /// The root is a place in a living tree, `before` this child of it; `log` tells what was put there.
    pub fn living(mut self, before: Option<Node>) -> Self {
        self.before = before;
        self.log = Some(Vec::new());
        self
    }

    pub fn changes(&mut self) -> Changes {
        Changes {
            grown: core::mem::take(&mut self.grown),
            new: self.log.as_mut().map(core::mem::take).unwrap_or_default(),
            lost: core::mem::take(&mut self.lost),
            half: self.half.as_ref().and(self.stack.last()).map(|o| o.node),
        }
    }

    /// See `Pagina::parser_watch`.
    pub fn watch(&mut self, name: &str) {
        self.customs.insert(name.into());
    }

    /// The custom element `n`, that the parser has stopped at, is another node: the one that its class has made.
    pub fn made(&mut self, n: Node, instead: Node) {
        for o in self.stack.iter_mut().chain(self.making.as_mut().map(|m| &mut m.0)) {
            if o.node == n {
                o.node = instead;
            }
        }
        self.gone.push(n);
    }

    /// The custom element that has been made goes into the tree; the parser stops once more, for what its class does about it.
    fn next_made<P: Pagina>(&mut self, p: &mut P) -> Option<Node> {
        let (o, at) = self.making.take()?;
        self.put(p, o.node, at);
        self.belongs(p, o.node, &o);
        Some(o.node)
    }

    /// Templates with `shadowrootmode` that stay templates, and scripts that never run, since the last time.
    pub fn special(&mut self) -> (Vec<Node>, Vec<Node>) {
        (core::mem::take(&mut self.plain_templates), core::mem::take(&mut self.unfinished))
    }

    /// The elements that did not come into the tree: nobody needs them after the parser.
    pub fn left_out(&self) -> Vec<Node> {
        self.ghosts.keys().chain(&self.gone).copied().collect()
    }

    /// The next piece of the text; `last` = there is no other.
    pub fn feed(&mut self, text: &str, last: bool) {
        // What was read is not needed any more.
        if self.pos > 4096 && self.pos * 2 > self.src.len() && self.points.is_empty() {
            let (at, line) = self.script_at;
            let (lines, col) = Self::moved(&self.src[at.min(self.pos)..self.pos], self.script_col);
            self.src.drain(..self.pos);
            self.script_at = (0, line + lines);
            self.script_col = col;
            self.pos = 0;
        }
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
    /// The column (from 1) at which the text of that script begins.
    pub fn script_column(&self) -> u32 {
        self.script_col
    }
    /// Lines passed over in `text`, and the column after it when it began at column `col`.
    fn moved(text: &[char], col: u32) -> (u32, u32) {
        let lines = text.iter().filter(|c| **c == '\n').count() as u32;
        let col = match text.iter().rposition(|c| *c == '\n') {
            Some(i) => (text.len() - i) as u32,
            None => col.saturating_add(text.len() as u32),
        };
        (lines, col)
    }
    /// The text of a script begins here.
    fn mark_script(&mut self) {
        let (from, line, col) = if self.script_at.0 <= self.pos { (self.script_at.0, self.script_at.1, self.script_col) } else { (0, 1, 1) };
        let (lines, col) = Self::moved(&self.src[from..self.pos], col);
        self.script_at = (self.pos, line + lines);
        self.script_col = col;
    }

    /// Reads until a script ends or the text does.
    pub fn run<P: Pagina>(&mut self, p: &mut P) -> ParserStop {
        self.points.clear();
        self.blocked = false;
        self.look_again(p);
        loop {
            if let Some(n) = self.next_made(p).or_else(|| self.next_patch(p)) {
                return ParserStop::Script(n);
            }
            if self.done {
                break;
            }
            if self.half.is_some() {
                if !self.more_text(p) {
                    return ParserStop::More;
                }
                if let Some(script) = self.script.take() {
                    return ParserStop::Script(script);
                }
                continue;
            }
            if self.open && !self.whole() {
                self.some_text();
                self.flush_here(p);
                return ParserStop::More;
            }
            if self.pos >= self.src.len() {
                self.flush(p);
                self.token(p, &Token::Eof);
                self.done = true;
                continue;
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
                // (The script that has just run has written one that has to be brought.)
                if self.blocked {
                    return ParserStop::End;
                }
            }
            Written::Block => {
                self.points.pop();
                self.blocked = true;
                return ParserStop::End;
            }
            Written::Turn => {
                self.points.clear();
                self.blocked = false;
                return ParserStop::End;
            }
            Written::Rest => {
                self.points.clear();
                self.points.push(0);
                self.blocked = false;
            }
        }
        let Some(after) = self.points.last().copied() else { return ParserStop::End };
        // What follows the insertion point is put aside.
        let rest = self.src.split_off(self.src.len().saturating_sub(after).max(self.pos).min(self.src.len()));
        let mut stop = ParserStop::End;
        self.look_again(p);
        loop {
            let next = self.next_made(p).or_else(|| self.next_patch(p));
            if next.is_none() && !self.whole() {
                break;
            }
            if let Some(s) = next.or_else(|| self.step(p)) {
                stop = ParserStop::Script(s);
                break;
            }
        }
        self.flush_here(p);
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
        // Text: a name of a character that may go on.
        let text = |end: usize| end < rest.len() || !rest[..end].iter().rev().take(32).take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '&' | '#')).any(|c| *c == '&');
        if rest.is_empty() {
            return false;
        }
        if self.plain || self.raw == Some(false) {
            return true;
        }
        if self.raw == Some(true) {
            return text(rest.len());
        }
        match (rest.first(), rest.get(1)) {
            (None, _) | (Some('<'), None) => false,
            (Some('<'), Some('!')) if self.starts("<!--") => self.starts("<!-->") || self.starts("<!--->") || has(4, "-->").or_else(|| has(4, "--!>")).is_some(),
            (Some('<'), Some('!')) if self.starts("<![CDATA[") && self.cdata() => has(9, "]]>").is_some(),
            (Some('<'), Some('!')) if rest.len() < 9 && ["<!--", "<!doctype", "<![CDATA["].iter().any(|w| w.len() > rest.len() && self.same(&w[..rest.len()])) => false,
            (Some('<'), Some('!' | '?')) => has(2, ">").is_some(),
            (Some('<'), Some('/')) if rest.len() == 2 => false,
            (Some('<'), Some('/')) if !rest[2].is_ascii_alphabetic() => has(2, ">").is_some(),
            (Some('<'), Some(c)) if c.is_ascii_alphabetic() || *c == '/' => {
                let from = if *c == '/' { 2 } else { 1 };
                let Some((tag, n)) = read_tag(&rest[from..]) else { return false };
                let end = from + n;
                if from == 2 || tag.name == "plaintext" {
                    return true;
                }
                self.log.is_some() || raw_kind(&tag.name, self.scripting).is_none() || self.foreign(Some(&tag.name)) || (tag.name == "title" && self.stack.last().is_some_and(|o| o.ns == SVG_NS && !o.html_point())) || raw_end(rest, end, &tag.name).is_some_and(|e| e.1.is_some())
            }
            (Some('<'), _) => true,
            _ => text(rest.iter().position(|c| *c == '<').unwrap_or(rest.len())),
        }
    }

    /// In a living tree: the text up to a name of a character that may go on.
    fn some_text(&mut self) {
        let rest = self.src.get(self.pos..).unwrap_or(&[]);
        if self.log.is_none() || self.raw == Some(false) || self.plain || rest.first().is_none_or(|c| *c == '<' && self.raw.is_none()) {
            return;
        }
        let n = open_name(rest);
        let t: String = rest[..n].iter().collect();
        self.pos += n;
        self.collect(&decode_entities(&t, false));
    }

    /// The text of the element that is `half`: what has come of it. false = it goes on.
    fn more_text<P: Pagina>(&mut self, p: &mut P) -> bool {
        let Some(h) = &self.half else { return true };
        let (name, decode, from, mut done) = (h.name.clone(), h.decode, h.from, h.done);
        let found = raw_end(&self.src, from, &name);
        let whole = !self.open || found.is_some_and(|f| f.1.is_some());
        let mut end = found.map_or(self.src.len(), |f| f.0);
        if !whole && found.is_none() {
            // An end tag may begin here.
            let close: Vec<char> = "</".chars().chain(name.chars()).collect();
            let back = self.src.len().saturating_sub(close.len()).max(done);
            if let Some(i) = (back..self.src.len()).find(|i| self.src[*i..].iter().zip(&close).all(|(a, b)| a.eq_ignore_ascii_case(b))) {
                end = i;
            }
            if decode && end > done {
                end = done + open_name(&self.src[done..end]);
            }
        }
        if &*name == "textarea" && done == from && self.src.get(from) == Some(&'\n') {
            done += 1;
        }
        let t: String = self.src[done.min(end)..end].iter().collect();
        let t = t.replace('\0', "\u{fffd}");
        self.add_text(p, &if decode { decode_entities(&t, false) } else { t });
        if !whole {
            if let Some(h) = &mut self.half {
                h.done = end.max(done);
            }
            return false;
        }
        self.half = None;
        let next = found.and_then(|f| f.1);
        self.pos = next.unwrap_or(self.src.len());
        self.end_raw(&name, next.is_some());
        true
    }

    /// The element that has only text is complete, or the text has ended before it.
    fn end_raw(&mut self, name: &str, closed: bool) {
        let Some(n) = self.stack.pop().map(|o| o.node).filter(|n| name == "script" && !self.ghosts.contains_key(n)) else { return };
        if closed {
            self.script = Some(n);
        } else {
            self.unfinished.push(n);
        }
    }

    fn peek(&self, k: usize) -> Option<char> {
        self.src.get(self.pos + k).copied()
    }

    fn starts(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(i, c)| self.peek(i).is_some_and(|d| d.eq_ignore_ascii_case(&c)))
    }
    fn same(&self, s: &str) -> bool {
        self.starts(s)
    }

    /// Is `<![CDATA[` the beginning of text here?
    fn cdata(&self) -> bool {
        self.adjusted().is_some_and(|o| o.ns != HTML_NS)
    }

    fn step<P: Pagina>(&mut self, p: &mut P) -> Option<Node> {
        if let Some(decode) = self.raw.or(self.plain.then_some(false)) {
            let rest: String = self.src[self.pos..].iter().collect();
            self.pos = self.src.len();
            self.flush(p);
            let rest = rest.replace('\0', "\u{fffd}");
            if self.plain {
                self.token(p, &Token::Text(rest));
            } else {
                self.add_text(p, &if decode { decode_entities(&rest, false) } else { rest });
            }
            return None;
        }
        let c = self.peek(0)?;
        if c != '<' {
            let start = self.pos;
            while self.peek(0).is_some_and(|c| c != '<') {
                self.pos += 1;
            }
            let raw: String = self.src[start..self.pos].iter().collect();
            self.collect(&decode_entities(&raw, false));
            return None;
        }
        let at = self.pos;
        let Some(token) = self.tag() else {
            // Not a tag: the '<' is text, or nothing is left of it.
            if self.pos == at {
                self.collect("<");
                self.pos += 1;
            }
            return None;
        };
        self.flush(p);
        self.skip_lf = false;
        self.token(p, &token);
        self.script.take()
    }

    fn collect(&mut self, t: &str) {
        let t = if core::mem::take(&mut self.skip_lf) { t.strip_prefix('\n').unwrap_or(t) } else { t };
        self.text.push_str(t);
    }

    // ---- tokens

    /// What begins with the '<' here. `None` with the place unchanged = it is text; with the place moved = nothing comes of it.
    fn tag(&mut self) -> Option<Token> {
        match self.peek(1) {
            Some('!') => {
                if self.starts("<!--") {
                    self.pos += 4;
                    return Some(Token::Comment(self.comment_text()));
                }
                if self.starts("<!doctype") {
                    self.pos += 9;
                    let start = self.pos;
                    let end = self.src[start..].iter().position(|c| *c == '>');
                    let t: String = self.src[start..end.map_or(self.src.len(), |e| start + e)].iter().collect();
                    self.pos = end.map_or(self.src.len(), |e| start + e + 1);
                    return Some(doctype(&t.replace('\0', "\u{fffd}"), end.is_none()));
                }
                if self.starts("<![CDATA[") && self.cdata() {
                    self.pos += 9;
                    let start = self.pos;
                    while self.pos < self.src.len() && !self.starts("]]>") {
                        self.pos += 1;
                    }
                    let t: String = self.src[start..self.pos].iter().collect();
                    self.collect(&t);
                    self.pos = (self.pos + 3).min(self.src.len());
                    return None;
                }
                self.pos += 2;
                Some(Token::Comment(self.until_gt()))
            }
            Some('?') => {
                self.pos += 1;
                let at = self.pos + 1;
                let end = self.src[at..].iter().position(|c| *c == '>').map(|e| e + at);
                let all = &self.src[at..end.unwrap_or(self.src.len())];
                let len = all.iter().position(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))).unwrap_or(all.len());
                let name: String = all[..len].iter().collect();
                let named = all.first().is_none_or(|c| c.is_ascii_alphabetic() || *c == '_') && all.get(len).is_none_or(|c| is_ascii_ws(*c) || *c == '?');
                if !named || (name.is_empty() && end.is_some()) || name.eq_ignore_ascii_case("xml") || name.eq_ignore_ascii_case("xml-stylesheet") {
                    return Some(Token::Comment(self.until_gt()));
                }
                if end.is_none() {
                    self.pos = self.src.len();
                    return None;
                }
                self.pos = at + len;
                let data = self.until_gt();
                let data = data.trim_start_matches(is_ascii_ws);
                Some(Token::Instruction(name, data.strip_suffix('?').unwrap_or(data).to_string()))
            }
            Some('/') if self.peek(2).is_some_and(|c| c.is_ascii_alphabetic()) => {
                self.pos += 2;
                let t = self.tag_body();
                if t.is_none() {
                    self.pos = self.src.len();
                }
                t.map(|t| Token::End(t.name))
            }
            Some('/') if self.peek(2) == Some('>') => {
                self.pos += 3;
                None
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
            _ => None,
        }
    }

    /// After `<!--`.
    fn comment_text(&mut self) -> String {
        for w in [">", "->"] {
            if self.starts(w) {
                self.pos += w.len();
                return String::new();
            }
        }
        let start = self.pos;
        while self.pos < self.src.len() {
            let n = if self.starts("-->") { 3 } else if self.starts("--!>") { 4 } else { 0 };
            if n > 0 {
                let t: String = self.src[start..self.pos].iter().collect();
                self.pos += n;
                return t.replace('\0', "\u{fffd}");
            }
            self.pos += 1;
        }
        let t: String = self.src[start..].iter().collect();
        let t = t.strip_suffix("--!").or_else(|| t.strip_suffix("--")).or_else(|| t.strip_suffix('-')).unwrap_or(&t);
        t.replace('\0', "\u{fffd}")
    }

    fn until_gt(&mut self) -> String {
        let start = self.pos;
        while self.peek(0).is_some_and(|c| c != '>') {
            self.pos += 1;
        }
        let t: String = self.src[start..self.pos].iter().collect();
        self.pos = (self.pos + 1).min(self.src.len());
        t.replace('\0', "\u{fffd}")
    }

    /// Name and attributes, up to and with '>'.
    fn tag_body(&mut self) -> Option<Tag> {
        let clean = |c: char| if c == '\0' { '\u{fffd}' } else { c };
        let mut name = String::new();
        while let Some(c) = self.peek(0) {
            if is_ascii_ws(c) || c == '/' || c == '>' {
                break;
            }
            name.push(clean(c.to_ascii_lowercase()));
            self.pos += 1;
        }
        let mut t = Tag { name, attrs: Vec::new(), self_closing: false, doubled: false };
        loop {
            let c = self.peek(0)?;
            if is_ascii_ws(c) {
                self.pos += 1;
            } else if c == '>' {
                self.pos += 1;
                return Some(t);
            } else if c == '/' {
                self.pos += 1;
                t.self_closing = self.peek(0) == Some('>');
            } else {
                let mut n = String::new();
                n.push(clean(c.to_ascii_lowercase()));
                self.pos += 1;
                while let Some(c) = self.peek(0) {
                    if is_ascii_ws(c) || matches!(c, '/' | '>' | '=') {
                        break;
                    }
                    n.push(clean(c.to_ascii_lowercase()));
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
                                v.push(clean(self.src[self.pos]));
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
                                v.push(clean(c));
                                self.pos += 1;
                            }
                        }
                    }
                }
                if !t.attrs.iter().any(|(k, _)| *k == n) {
                    t.attrs.push((n, decode_entities(&v, true)));
                } else {
                    t.doubled = true;
                }
            }
        }
    }

    // ---- the tree: places

    fn current(&self) -> Option<&Open> {
        self.stack.last()
    }
    fn now(&self, names: &[&str]) -> bool {
        self.stack.last().is_some_and(|o| o.any(names))
    }
    /// "Adjusted current node"
    fn adjusted(&self) -> Option<&Open> {
        match &self.ctx {
            Some(c) if self.stack.len() == 1 => Some(c),
            _ => self.stack.last(),
        }
    }

    /// Is a token read by the rules of foreign content here? `tag` = the name of a start tag, "" = of another tag, `None` = text.
    fn foreign(&self, start: Option<&str>) -> bool {
        let Some(o) = self.adjusted() else { return false };
        if o.ns == HTML_NS {
            return false;
        }
        match start {
            None => !(o.math_text() || o.html_point()),
            Some("") => true,
            Some(t) => !((o.math_text() && !matches!(t, "mglyph" | "malignmark")) || (o.ns == MATHML_NS && &*o.name == "annotation-xml" && t == "svg") || o.html_point()),
        }
    }

    /// `<template for>` (`o`, not in the tree yet) in `scope`: the marks that it speaks of. `None` = there are none, it is a template like others.
    fn patch_for<P: Pagina>(&mut self, p: &mut P, o: &Open, at: Place) -> Option<Patch> {
        if self.ghosts.contains_key(&o.node) || attr(p, o.node, "shadowrootmode").is_some_and(|m| m.eq_ignore_ascii_case("open") || m.eq_ignore_ascii_case("closed")) {
            return None;
        }
        let name = attr(p, o.node, "for").filter(|n| !n.is_empty())?.to_string();
        // (What is in the body may speak of the head too; a fragment only of itself.)
        let mut scope = at.0;
        if p.local_name(scope) == "body" && p.namespace(scope) == HTML_NS && !(self.ctx.is_some() && self.stack.first().is_some_and(|r| r.node == scope)) {
            scope = p.parent(scope).unwrap_or(scope);
        }
        // (What was read of a declarative shadow root may be already in it.)
        if p.kind(scope) == Some(NodeKind::Fragment) {
            let around: Vec<Node> = self.stack.iter().rev().filter(|t| t.is("template")).map(|t| t.node).collect();
            if let Some(t) = around.into_iter().find(|t| p.template_content(*t) == Some(scope)) {
                scope = attr(p, t, "patch-root").and_then(|r| r.parse().ok()).filter(|r| p.kind(*r) == Some(NodeKind::Fragment)).unwrap_or(scope);
            }
        }
        let mut top = scope;
        while let Some(up) = p.parent(top) {
            top = up;
        }
        if self.marks.as_ref().is_none_or(|m| m.0 != top) {
            let mut all: BTreeMap<String, Vec<Node>> = BTreeMap::new();
            let mut n = Some(top);
            while let Some(x) = n {
                if let Some(name) = mark_name(p, x) {
                    all.entry(name).or_default().push(x);
                }
                n = next_in_tree(p, x, top);
            }
            self.marks = Some((top, all));
        }
        let mut first: Option<Node> = None;
        for &x in self.marks.as_ref()?.1.get(&name)? {
            let mut up = p.parent(x);
            while up.is_some_and(|u| u != scope) {
                up = p.parent(up?);
            }
            if up.is_some() && first.is_none_or(|f| comes_before(p, x, f)) {
                first = Some(x);
            }
        }
        let start = first?;
        let parent = p.parent(start)?;
        // (Among drawings and formulas the same text would mean something else when it is read again.)
        let foreign = if self.ctx.is_some() && self.stack.first().is_some_and(|r| r.node == parent) { self.ctx.as_ref().is_some_and(|c| c.ns != HTML_NS) } else { p.kind(parent) == Some(NodeKind::Element) && p.namespace(parent) != HTML_NS };
        if foreign {
            return None;
        }
        if p.local_name(start) == "marker" {
            return Some(Patch { node: o.node, parent, start: None, end: Some(start) });
        }
        let (mut end, mut depth) = (p.next_sibling(start), 0);
        while let Some(x) = end {
            if p.kind(x) == Some(NodeKind::Pi) {
                match p.local_name(x) {
                    "start" => depth += 1,
                    "end" if depth == 0 => break,
                    "end" => depth -= 1,
                    _ => {}
                }
            }
            end = p.next_sibling(x);
        }
        Some(Patch { node: o.node, parent, start: Some(start), end })
    }

    /// What the page has to do for a `<template for>` before anything else is read: take out what was between its marks, then, when it has
    /// ended, the marks. The parser stops at the template as it does at a script, with the marks in its attributes. A page that does nothing
    /// about it (nobody can see that tree yet) leaves the attribute `patch` there, and the parser does the work.
    fn next_patch<P: Pagina>(&mut self, p: &mut P) -> Option<Node> {
        if let Some((patch, ended)) = self.due.take() {
            if attr(p, patch.node, "patch").is_some_and(|v| v != "done") {
                let mut out = Vec::new();
                if ended {
                    out.extend(patch.start.into_iter().chain(patch.end));
                } else {
                    let mut n = patch.start.and_then(|s| p.next_sibling(s));
                    while let Some(x) = n.filter(|x| Some(*x) != patch.end) {
                        out.push(x);
                        n = p.next_sibling(x);
                    }
                }
                for n in out {
                    take_out(p, n);
                    self.gone.push(n);
                }
            }
            if ended {
                self.gone.push(patch.node);
            }
        }
        let last = *self.patches.last()?;
        if self.stack.iter().any(|o| o.node == last.node) {
            return None;
        }
        self.patches.pop();
        self.ask_patch(p, last, true);
        Some(last.node)
    }

    /// Scripts may have run since the last piece: the marks are looked for again. (Not after a `<template for>` whose attribute is still there:
    /// "done" = the page has done its part and no script has run, anything else = nobody has done anything.)
    fn look_again<P: Pagina>(&mut self, p: &P) {
        if !self.due.is_some_and(|d| attr(p, d.0.node, "patch").is_some()) {
            self.marks = None;
        }
    }

    fn ask_patch<P: Pagina>(&mut self, p: &mut P, patch: Patch, ended: bool) {
        let id = |n: Option<Node>| n.map(|n| n.to_string()).unwrap_or_default();
        p.set_attr(patch.node, "", "", "patch", &format!("{} {} {} {}", if ended { "end" } else { "start" }, patch.parent, id(patch.start.or(Some(0))), id(patch.end)));
        self.due = Some((patch, ended));
    }

    /// Inside a template: its content. Outside the tree: where what is inside goes. `None` = nowhere.
    fn settle<P: Pagina>(&mut self, p: &mut P, mut at: Place) -> Option<Place> {
        if let Some(t) = self.patches.iter().find(|t| t.node == at.0) {
            return Some((t.parent, t.end.filter(|e| p.parent(*e) == Some(t.parent))));
        }
        for _ in 0..=self.ghosts.len() {
            match self.ghosts.get(&at.0) {
                Some(Ghost::Open(to)) => {
                    if p.kind(at.0) == Some(NodeKind::Element) && p.local_name(at.0) == "template" && p.namespace(at.0) == HTML_NS {
                        return None;
                    }
                    at = (*to)?;
                }
                _ => break,
            }
        }
        if p.kind(at.0) == Some(NodeKind::Element) && p.local_name(at.0) == "template" && p.namespace(at.0) == HTML_NS {
            at = (p.template_content(at.0)?, None);
        }
        if at.1.is_none() && self.ctx.is_some() && self.stack.first().is_some_and(|r| r.node == at.0) {
            at.1 = self.before;
            if at.1.is_some_and(|b| p.parent(b) != Some(at.0)) {
                self.lost = true;
            }
        }
        if at.1.is_some_and(|b| p.parent(b) != Some(at.0)) {
            return None;
        }
        Some(at)
    }

    /// "Appropriate place for inserting a node"
    fn place<P: Pagina>(&self, p: &P, target: Option<&Open>) -> Place {
        let Some(target) = target.or(self.stack.last()) else { return (self.doc, None) };
        if !(self.foster && target.any(TABLE_PLACES)) {
            return (target.node, None);
        }
        let table = self.stack.iter().rposition(|o| o.is("table"));
        let template = self.stack.iter().rposition(|o| o.is("template"));
        match (template, table) {
            (Some(t), b) if b.is_none_or(|b| b < t) => (self.stack[t].node, None),
            (_, None) => (self.stack[0].node, None),
            (_, Some(i)) => {
                let table = self.stack[i].node;
                match (self.ghosts.get(&table), p.parent(table)) {
                    (Some(Ghost::Open(Some(to))), _) => *to,
                    (_, Some(parent)) => (parent, Some(table)),
                    _ => (self.stack[i.saturating_sub(1)].node, None),
                }
            }
        }
    }

    /// Puts a node (new, or taken from its parent) in its place.
    fn put<P: Pagina>(&mut self, p: &mut P, n: Node, at: Place) {
        match self.ghosts.get_mut(&n) {
            Some(Ghost::Gone) => return,
            Some(Ghost::Open(to)) => {
                *to = Some(at);
                return;
            }
            None => {}
        }
        let Some((parent, before)) = self.settle(p, at) else { return };
        if parent == n {
            return;
        }
        match p.kind(parent) {
            Some(NodeKind::Document) => {
                let what = p.kind(n);
                let mut c = p.first_child(parent);
                while let Some(x) = c {
                    if p.kind(x) == what && matches!(what, Some(NodeKind::Element | NodeKind::Doctype)) {
                        return;
                    }
                    c = p.next_sibling(x);
                }
                if what == Some(NodeKind::Text) {
                    return;
                }
            }
            Some(NodeKind::Element | NodeKind::Fragment) => {
                // (Only a node that already has children could hold its own parent: a script may have moved things.)
                let mut up = p.first_child(n).and(Some(parent));
                while let Some(x) = up {
                    if x == n {
                        return;
                    }
                    up = p.parent(x);
                }
            }
            _ => return,
        }
        let doc = p.owner_document(parent);
        if p.owner_document(n) != doc {
            change_document(p, n, doc);
        }
        p.insert(parent, n, before);
        if self.log.is_some() && self.seen(p, parent) {
            if let Some(l) = &mut self.log {
                l.push(n);
            }
        }
    }

    /// Is this node in the tree, not inside an element that was left out?
    fn seen<P: Pagina>(&self, p: &P, mut n: Node) -> bool {
        if self.ghosts.is_empty() {
            return true;
        }
        while let Some(up) = p.parent(n) {
            n = up;
        }
        !self.ghosts.contains_key(&n)
    }

    fn add_text<P: Pagina>(&mut self, p: &mut P, t: &str) {
        if t.is_empty() {
            return;
        }
        let at = self.place(p, None);
        if self.ghosts.get(&at.0).is_some_and(|g| matches!(g, Ghost::Gone)) {
            return;
        }
        let Some((parent, before)) = self.settle(p, at) else { return };
        if !matches!(p.kind(parent), Some(NodeKind::Element | NodeKind::Fragment)) {
            return;
        }
        let prev = match before {
            Some(b) => p.prev_sibling(b),
            None => p.last_child(parent),
        };
        if let Some(prev) = prev.filter(|l| p.kind(*l) == Some(NodeKind::Text)) {
            let old = p.data(prev).to_owned();
            p.set_data(prev, &(old.clone() + t));
            if self.log.as_ref().is_some_and(|l| !l.contains(&prev)) && !self.grown.iter().any(|g| g.0 == prev) {
                self.grown.push((prev, old));
            }
        } else {
            let doc = p.owner_document(parent);
            let n = p.new_node(doc, NewNode::Text(t));
            p.insert(parent, n, before);
            if self.log.is_some() && self.seen(p, parent) {
                if let Some(l) = &mut self.log {
                    l.push(n);
                }
            }
        }
    }

    fn add_comment<P: Pagina>(&mut self, p: &mut P, t: &Token, at: Option<Place>) {
        let at = at.unwrap_or_else(|| self.place(p, None));
        let n = match t {
            Token::Comment(t) => {
                if self.rules.as_ref().is_some_and(|r| !r.comments()) {
                    return;
                }
                p.new_node(self.doc, NewNode::Comment(t))
            }
            Token::Instruction(target, data) => {
                if self.rules.as_ref().is_some_and(|r| !r.instruction(target)) {
                    return;
                }
                p.new_node(self.doc, NewNode::Pi { target, data })
            }
            _ => return,
        };
        self.put(p, n, at);
        if let Some(name) = self.marks.as_ref().and_then(|_| mark_name(p, n)) {
            let mut top = n;
            while let Some(up) = p.parent(top) {
                top = up;
            }
            if let Some(m) = self.marks.as_mut().filter(|m| m.0 == top) {
                m.1.entry(name).or_default().push(n);
            }
        }
    }

    /// "Create an element for the token"
    fn make<P: Pagina>(&mut self, p: &mut P, ns: &'static str, name: &str, attrs: &[(String, String)], doc: Node) -> Open {
        let n = p.new_node(doc, NewNode::Element { ns, prefix: "", local: name });
        let rules = self.rules.clone();
        let fate = rules.as_ref().map_or(Fate::Keep, |r| r.element(ns, name));
        let mut holds_html = false;
        for (k, v) in attrs {
            let (ans, prefix, local) = if ns == HTML_NS { ("", "", k.as_str()) } else { foreign_attr(ns, k) };
            if rules.as_ref().is_none_or(|r| r.attribute((ns, name), ans, local, v)) {
                p.set_attr(n, ans, prefix, local, v);
            }
            holds_html |= ns == MATHML_NS && name == "annotation-xml" && k == "encoding" && (v.eq_ignore_ascii_case("text/html") || v.eq_ignore_ascii_case("application/xhtml+xml"));
        }
        match fate {
            Fate::Keep => {}
            Fate::Gone => {
                self.ghosts.insert(n, Ghost::Gone);
            }
            Fate::Open => {
                self.ghosts.insert(n, Ghost::Open(None));
            }
        }
        if fate != Fate::Keep && ns == HTML_NS && name == "template" {
            if let Some(c) = p.template_content(n) {
                self.ghosts.insert(c, Ghost::Gone);
            }
        }
        Open { node: n, ns, name: name.into(), holds_html }
    }

    /// "Insert a foreign element"
    fn open_ns<P: Pagina>(&mut self, p: &mut P, ns: &'static str, name: &str, attrs: &[(String, String)]) -> Node {
        while self.stack.len() > MOST_OPEN {
            self.stack.pop();
        }
        let at = self.place(p, None);
        let doc = self.settle(p, at).map_or(self.doc, |a| p.owner_document(a.0));
        let o = self.make(p, ns, name, attrs, doc);
        let n = o.node;
        if ns == HTML_NS && name == "template" && attr(p, n, "for").is_some() {
            if let Some(patch) = self.settle(p, at).and_then(|at| self.patch_for(p, &o, at)) {
                self.patches.push(patch);
                self.stack.push(o);
                if patch.start.is_some_and(|s| p.next_sibling(s) != patch.end) {
                    self.ask_patch(p, patch, false);
                    self.script = Some(n);
                }
                return n;
            }
        }
        if ns == HTML_NS && name == "template" && self.ctx.is_some() && (self.stack.len() == 1 || self.current().is_some_and(|o| self.ghosts.contains_key(&o.node))) && attr(p, n, "shadowrootmode").is_some() {
            self.plain_templates.push(n);
        }
        if ns == HTML_NS && !self.customs.is_empty() && self.ctx.is_none() && doc == self.doc && (!self.in_template() || !self.patches.is_empty()) && (self.customs.contains(name) || attrs.iter().any(|a| a.0 == "is" && self.customs.contains(&a.1))) {
            self.making = Some((o.clone(), at));
            self.stack.push(o);
            self.script = Some(n);
            return n;
        }
        self.put(p, n, at);
        self.belongs(p, n, &o);
        self.stack.push(o);
        n
    }
    /// "Associate element with the form element pointed to by the form element pointer": remembered only when the form is not around it.
    fn belongs<P: Pagina>(&mut self, p: &P, n: Node, o: &Open) {
        let Some(form) = self.form.filter(|f| *f != n && o.ns == HTML_NS && self.templates.is_empty()) else { return };
        if !matches!(&*o.name, "button" | "fieldset" | "input" | "object" | "output" | "select" | "textarea" | "img") || (&*o.name != "img" && attr(p, n, "form").is_some()) {
            return;
        }
        let mut top = n;
        while let Some(up) = p.parent(top) {
            if up == form {
                return;
            }
            top = up;
        }
        let mut home = form;
        while let Some(up) = p.parent(home) {
            home = up;
        }
        if home == top && self.fields.len() < 100_000 {
            self.fields.push((n, form));
        }
    }
    /// The (field, form) pairs found since the last time (`Pagina::parser_fields`).
    pub fn fields(&mut self) -> Vec<(Node, Node)> {
        core::mem::take(&mut self.fields)
    }
    /// The scripts found since the last time whose tag had an attribute twice (`Pagina::parser_doubled`).
    pub fn doubled(&mut self) -> Vec<Node> {
        core::mem::take(&mut self.doubled)
    }
    fn open<P: Pagina>(&mut self, p: &mut P, name: &str, attrs: &[(String, String)]) -> Node {
        self.open_ns(p, HTML_NS, name, attrs)
    }
    /// An element that has nothing inside.
    fn single<P: Pagina>(&mut self, p: &mut P, name: &str, attrs: &[(String, String)]) -> Node {
        let n = self.open(p, name, attrs);
        self.stack.pop();
        n
    }

    /// The element just opened has only text: up to its end tag.
    fn raw_text<P: Pagina>(&mut self, p: &mut P, name: &str, decode: bool) {
        if name == "script" {
            self.mark_script();
        }
        let start = self.pos;
        if self.log.is_some() && self.open {
            self.half = Some(Half { name: name.into(), decode, from: start, done: start });
            return;
        }
        let (end, next) = raw_end(&self.src, start, name).unwrap_or((self.src.len(), None));
        let mut t: String = self.src[start..end].iter().collect();
        self.pos = next.unwrap_or(self.src.len());
        if name == "textarea" && t.starts_with('\n') {
            t.remove(0);
        }
        let t = t.replace('\0', "\u{fffd}");
        self.add_text(p, &if decode { decode_entities(&t, false) } else { t });
        self.end_raw(name, next.is_some());
    }

    // ---- the stack of open elements

    fn cut(&mut self, to: usize) {
        // (The root stays.)
        self.stack.truncate(to.max(1));
    }
    fn find(&self, names: &[&str], extra: &[&str]) -> Option<usize> {
        for (i, o) in self.stack.iter().enumerate().rev() {
            if o.any(names) {
                return Some(i);
            }
            if o.stops() || o.any(extra) {
                return None;
            }
        }
        None
    }
    fn in_scope(&self, name: &str) -> bool {
        self.find(&[name], &[]).is_some()
    }
    fn in_table_scope(&self, names: &[&str]) -> Option<usize> {
        for (i, o) in self.stack.iter().enumerate().rev() {
            if o.any(names) {
                return Some(i);
            }
            if o.any(&["html", "table", "template"]) {
                return None;
            }
        }
        None
    }
    fn has(&self, name: &str) -> bool {
        self.stack.iter().any(|o| o.is(name))
    }
    fn pop_to(&mut self, names: &[&str]) {
        if let Some(i) = self.stack.iter().rposition(|o| o.any(names)) {
            self.cut(i);
        }
    }
    fn imply(&mut self, but: &str) {
        while self.stack.last().is_some_and(|o| o.any(IMPLIED) && !o.is(but)) {
            self.stack.pop();
        }
    }
    fn imply_all(&mut self) {
        while self.stack.last().is_some_and(|o| o.any(IMPLIED) || o.any(&["caption", "colgroup", "tbody", "td", "tfoot", "th", "thead", "tr"])) {
            self.stack.pop();
        }
    }
    fn close_p(&mut self) {
        if self.find(&["p"], &["button"]).is_some() {
            self.imply("p");
            self.pop_to(&["p"]);
        }
    }
    /// "Clear the stack back to a table (table body, table row) context"
    fn clear_to(&mut self, names: &[&str]) {
        while self.stack.len() > 1 && !self.stack.last().is_some_and(|o| o.any(names) || o.any(&["html", "template"])) {
            self.stack.pop();
        }
    }

    // ---- formatting elements

    fn remember(&mut self, o: Open, attrs: &[(String, String)]) {
        // "Noah's Ark": three of a kind.
        let mut same = Vec::new();
        for (i, a) in self.active.iter().enumerate().rev() {
            match a {
                Active::Marker => break,
                Active::El(x, at) => {
                    if x.name == o.name && x.ns == o.ns && at.len() == attrs.len() && attrs.iter().all(|a| at.contains(a)) {
                        same.push(i);
                    }
                }
            }
        }
        if same.len() >= 3 {
            self.active.remove(same[same.len() - 1]);
        }
        if self.active.len() >= MOST_ACTIVE {
            self.active.remove(0);
        }
        self.active.push(Active::El(o, Rc::new(attrs.to_vec())));
    }

    fn reconstruct<P: Pagina>(&mut self, p: &mut P) {
        let open = |s: &Self, i: usize| match &s.active[i] {
            Active::Marker => true,
            Active::El(o, _) => s.stack.iter().rev().any(|x| x.node == o.node),
        };
        let mut i = self.active.len();
        while i > 0 && !open(self, i - 1) {
            i -= 1;
        }
        while i < self.active.len() {
            if let Active::El(o, attrs) = &self.active[i] {
                let (name, attrs) = (o.name.clone(), attrs.clone());
                self.open(p, &name, &attrs);
                if let Some(o) = self.stack.last().cloned() {
                    self.active[i] = Active::El(o, attrs);
                }
            }
            i += 1;
        }
    }

    fn clear_to_marker(&mut self) {
        while let Some(Active::El(..)) = self.active.pop() {}
    }

    fn active_at(&self, n: Node) -> Option<usize> {
        self.active.iter().position(|a| matches!(a, Active::El(o, _) if o.node == n))
    }

    /// "Adoption agency algorithm"; false = the tag is read as any other end tag.
    fn adopt<P: Pagina>(&mut self, p: &mut P, name: &str) -> bool {
        if self.current().is_some_and(|o| o.is(name) && self.active_at(o.node).is_none()) {
            self.stack.pop();
            return true;
        }
        for _ in 0..8 {
            let found = self.active.iter().enumerate().rev().take_while(|(_, a)| !matches!(a, Active::Marker)).find_map(|(i, a)| match a {
                Active::El(o, at) if o.is(name) => Some((i, o.clone(), at.clone())),
                _ => None,
            });
            let Some((at, fmt, attrs)) = found else { return false };
            let Some(place) = self.stack.iter().rposition(|o| o.node == fmt.node) else {
                self.active.remove(at);
                return true;
            };
            if self.stack[place + 1..].iter().any(Open::stops) {
                return true;
            }
            let Some(far) = self.stack[place + 1..].iter().position(Open::special).map(|i| i + place + 1) else {
                self.cut(place);
                self.active.remove(at);
                return true;
            };
            let block = self.stack[far].clone();
            let Some(above) = place.checked_sub(1).and_then(|i| self.stack.get(i)).cloned() else { return true };
            let mut mark = at;
            let (mut last, mut i, mut inner, mut first) = (block.node, far, 0, true);
            // Elements that are replaced by their children: what would go into them goes where they go.
            let mut open = Vec::new();
            loop {
                inner += 1;
                i -= 1;
                let node = self.stack[i].clone();
                if node.node == fmt.node {
                    break;
                }
                let mut listed = self.active_at(node.node);
                if inner > 3 {
                    if let Some(x) = listed.take() {
                        self.active.remove(x);
                        if x < mark {
                            mark -= 1;
                        }
                    }
                }
                let Some(x) = listed else {
                    self.stack.remove(i);
                    continue;
                };
                let given = match &self.active[x] {
                    Active::El(_, at) => at.clone(),
                    Active::Marker => Rc::default(),
                };
                let doc = p.owner_document(above.node);
                let new = self.make(p, HTML_NS, &node.name, &given, doc);
                self.active[x] = Active::El(new.clone(), given);
                self.stack[i] = new.clone();
                if core::mem::take(&mut first) {
                    mark = x + 1;
                }
                take_out(p, last);
                let ghost = |s: &Self, n: Node| matches!(s.ghosts.get(&n), Some(Ghost::Open(_)));
                if ghost(self, new.node) && !ghost(self, last) {
                    open.push(new.node);
                    continue;
                }
                for g in open.drain(..) {
                    self.put(p, g, (new.node, None));
                }
                self.put(p, last, (new.node, None));
                last = new.node;
            }
            let to = self.place(p, Some(&above));
            if self.settle(p, to).is_none() && self.lost {
                return true;
            }
            take_out(p, last);
            let to = self.place(p, Some(&above));
            for g in open.drain(..) {
                self.put(p, g, to);
            }
            self.put(p, last, to);
            let doc = p.owner_document(block.node);
            let new = self.make(p, HTML_NS, name, &attrs, doc);
            // What the block holds goes into the new element, which is then all that the block holds. (One that is replaced by
            // its children leaves them where they are.)
            if !matches!(self.ghosts.get(&new.node), Some(Ghost::Open(_))) {
                for g in self.ghosts.values_mut() {
                    if let Ghost::Open(Some(to)) = g {
                        if to.0 == block.node {
                            *to = (new.node, None);
                        }
                    }
                }
                let from = if block.is("template") { p.template_content(block.node).unwrap_or(block.node) } else { block.node };
                while let Some(c) = p.first_child(from) {
                    p.remove(c);
                    self.put(p, c, (new.node, None));
                }
            }
            self.put(p, new.node, (block.node, None));
            // (The element that was there before leaves the list first.)
            if let Some(x) = self.active_at(fmt.node) {
                self.active.remove(x);
                if x < mark {
                    mark -= 1;
                }
            }
            self.active.insert(mark.min(self.active.len()), Active::El(new.clone(), attrs));
            self.stack.retain(|o| o.node != fmt.node);
            let far = self.stack.iter().rposition(|o| o.node == block.node).unwrap_or(self.stack.len() - 1);
            self.stack.insert(far + 1, new);
        }
        true
    }

    fn reset_mode(&mut self) {
        for i in (0..self.stack.len()).rev() {
            let last = i == 0;
            let o = match &self.ctx {
                Some(c) if last => c,
                _ => &self.stack[i],
            };
            if o.ns == HTML_NS {
                let m = match &*o.name {
                    "td" | "th" if !last => Mode::InCell,
                    "tr" => Mode::InRow,
                    "tbody" | "thead" | "tfoot" => Mode::InTableBody,
                    "caption" => Mode::InCaption,
                    "colgroup" => Mode::InColumnGroup,
                    "table" => Mode::InTable,
                    "template" => self.templates.last().copied().unwrap_or(Mode::InTemplate),
                    "head" if !last => Mode::InHead,
                    "body" => Mode::InBody,
                    "frameset" => Mode::InFrameset,
                    "html" => if self.head.is_none() { Mode::BeforeHead } else { Mode::AfterHead },
                    _ if last => Mode::InBody,
                    _ => continue,
                };
                self.mode = m;
                return;
            }
            if last {
                self.mode = Mode::InBody;
            }
        }
    }

    // ---- the tree: tokens

    fn flush<P: Pagina>(&mut self, p: &mut P) {
        if self.text.is_empty() {
            return;
        }
        let t = Token::Text(core::mem::take(&mut self.text));
        self.token(p, &t);
    }

    /// The same where more text may follow: what is right inside a table waits, because one letter moves all of it.
    fn flush_here<P: Pagina>(&mut self, p: &mut P) {
        if !(self.now(TABLE_PLACES) && matches!(self.mode, Mode::InTable | Mode::InTableBody | Mode::InRow)) {
            self.flush(p);
        }
    }

    fn token<P: Pagina>(&mut self, p: &mut P, t: &Token) {
        let foreign = match t {
            Token::Eof => false,
            Token::Text(_) => self.foreign(None),
            Token::Start(t) => self.foreign(Some(&t.name)),
            _ => self.foreign(Some("")),
        };
        if foreign && self.in_foreign(p, t) {
            return;
        }
        // (Each turn changes the mode; the limit is for what should never be.)
        for _ in 0..4096 {
            match self.by_mode(p, self.mode, t) {
                Done => return,
                Again => {}
            }
        }
    }

    /// The rules of foreign content; false = the rules of the mode are to be used.
    fn in_foreign<P: Pagina>(&mut self, p: &mut P, t: &Token) -> bool {
        match t {
            Token::Text(t) => {
                if t.chars().any(|c| !is_ascii_ws(c) && c != '\0') {
                    self.frameset_ok = false;
                }
                self.add_text(p, &t.replace('\0', "\u{fffd}"));
            }
            Token::Comment(_) | Token::Instruction(..) => self.add_comment(p, t, None),
            Token::Doctype { .. } | Token::Eof => {}
            Token::Start(t) => {
                let name = t.name.as_str();
                if BREAKOUT.contains(&name) || name == "font" && t.attrs.iter().any(|a| matches!(a.0.as_str(), "color" | "face" | "size")) {
                    self.leave_foreign();
                    return false;
                }
                let ns = self.adjusted().map_or(SVG_NS, |o| o.ns);
                let n = if ns == SVG_NS { svg_name(name) } else { name.to_string() };
                let n = self.open_ns(p, ns, &n, &t.attrs);
                if t.doubled && name == "script" {
                    self.doubled.push(n);
                }
                if t.self_closing {
                    self.stack.pop();
                    if ns == SVG_NS && name == "script" && !self.ghosts.contains_key(&n) {
                        self.script = Some(n);
                    }
                } else if name == "script" {
                    self.mark_script();
                }
            }
            Token::End(name) => {
                if matches!(name.as_str(), "br" | "p") {
                    self.leave_foreign();
                    return false;
                }
                if name == "script" && self.current().is_some_and(|o| o.ns == SVG_NS && &*o.name == "script") {
                    let n = self.stack.pop().map(|o| o.node);
                    if n.is_some_and(|n| !self.ghosts.contains_key(&n)) {
                        self.script = n;
                    }
                    return true;
                }
                let mut i = self.stack.len() - 1;
                loop {
                    if i == 0 {
                        return true;
                    }
                    if self.stack[i].name.eq_ignore_ascii_case(name) {
                        self.cut(i);
                        return true;
                    }
                    i -= 1;
                    if self.stack[i].ns == HTML_NS {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn leave_foreign(&mut self) {
        while self.stack.len() > 1 && self.stack.last().is_some_and(|o| o.ns != HTML_NS && !o.math_text() && !o.html_point()) {
            self.stack.pop();
        }
    }

    /// The leading white space of a text and the rest.
    fn split(t: &str) -> (&str, &str) {
        let rest = t.trim_start_matches(is_ascii_ws);
        t.split_at(t.len() - rest.len())
    }

    /// For the modes before the body: white space is for `keep`, then the rest goes on with `then`.
    fn early_text<P: Pagina>(&mut self, p: &mut P, t: &str, keep: bool, then: impl FnOnce(&mut Self, &mut P)) -> Flow {
        let (ws, rest) = Self::split(t);
        if keep {
            self.add_text(p, ws);
        }
        if !rest.is_empty() {
            then(self, p);
            self.token(p, &Token::Text(rest.to_string()));
        }
        Done
    }

    fn by_mode<P: Pagina>(&mut self, p: &mut P, mode: Mode, t: &Token) -> Flow {
        match mode {
            Mode::Initial => match t {
                Token::Text(x) => self.early_text(p, x, false, |s, p| {
                    p.set_quirks(s.doc, true);
                    s.mode = Mode::BeforeHtml;
                }),
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, Some((self.doc, None)));
                    Done
                }
                Token::Doctype { name, public, system, quirks } => {
                    let n = name.as_deref().unwrap_or("");
                    let d = p.new_node(self.doc, NewNode::Doctype { name: n, public_id: public.as_deref().unwrap_or(""), system_id: system.as_deref().unwrap_or("") });
                    self.put(p, d, (self.doc, None));
                    p.set_quirks(self.doc, *quirks || quirky(n, public.as_deref(), system.as_deref()));
                    self.mode = Mode::BeforeHtml;
                    Done
                }
                _ => {
                    p.set_quirks(self.doc, true);
                    self.mode = Mode::BeforeHtml;
                    Again
                }
            },
            Mode::BeforeHtml => match t {
                Token::Doctype { .. } => Done,
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, Some((self.doc, None)));
                    Done
                }
                Token::Text(x) => self.early_text(p, x, false, |s, p| {
                    s.root(p, &[]);
                }),
                Token::Start(t) if t.name == "html" => {
                    self.root(p, &t.attrs);
                    Done
                }
                Token::End(n) if !matches!(n.as_str(), "head" | "body" | "html" | "br") => Done,
                _ => {
                    self.root(p, &[]);
                    Again
                }
            },
            Mode::BeforeHead => match t {
                Token::Text(x) => self.early_text(p, x, false, |s, p| s.make_head(p, &[])),
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, None);
                    Done
                }
                Token::Doctype { .. } => Done,
                Token::Start(x) if x.name == "html" => self.by_mode(p, Mode::InBody, t),
                Token::Start(x) if x.name == "head" => {
                    self.make_head(p, &x.attrs);
                    Done
                }
                Token::End(n) if !matches!(n.as_str(), "head" | "body" | "html" | "br") => Done,
                _ => {
                    self.make_head(p, &[]);
                    Again
                }
            },
            Mode::InHead => self.in_head(p, t),
            Mode::InHeadNoscript => match t {
                Token::Doctype { .. } => Done,
                Token::Start(x) if x.name == "html" => self.by_mode(p, Mode::InBody, t),
                Token::End(n) if n == "noscript" => {
                    self.stack.pop();
                    self.mode = Mode::InHead;
                    Done
                }
                Token::Text(x) => self.early_text(p, x, true, |s, _| {
                    s.stack.pop();
                    s.mode = Mode::InHead;
                }),
                Token::Comment(_) | Token::Instruction(..) => self.in_head(p, t),
                Token::Start(x) if matches!(x.name.as_str(), "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style") => self.in_head(p, t),
                Token::Start(x) if matches!(x.name.as_str(), "head" | "noscript") => Done,
                Token::End(n) if n != "br" => Done,
                _ => {
                    self.stack.pop();
                    self.mode = Mode::InHead;
                    Again
                }
            },
            Mode::AfterHead => match t {
                Token::Text(x) => self.early_text(p, x, true, |s, p| {
                    s.open(p, "body", &[]);
                    s.frameset_ok = true;
                    s.mode = Mode::InBody;
                }),
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, None);
                    Done
                }
                Token::Doctype { .. } => Done,
                Token::Start(x) => match x.name.as_str() {
                    "html" => self.by_mode(p, Mode::InBody, t),
                    "body" => {
                        self.open(p, "body", &x.attrs);
                        self.frameset_ok = false;
                        self.mode = Mode::InBody;
                        Done
                    }
                    "frameset" => {
                        self.open(p, "frameset", &x.attrs);
                        self.mode = Mode::InFrameset;
                        Done
                    }
                    "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => {
                        if let Some(h) = self.head.clone() {
                            self.stack.push(h.clone());
                            self.in_head(p, t);
                            self.stack.retain(|o| o.node != h.node);
                        }
                        Done
                    }
                    "head" => Done,
                    _ => {
                        self.open(p, "body", &[]);
                    self.frameset_ok = true;
                        self.mode = Mode::InBody;
                        Again
                    }
                },
                Token::End(n) if n == "template" => self.in_head(p, t),
                Token::End(n) if !matches!(n.as_str(), "body" | "html" | "br") => Done,
                _ => {
                    self.open(p, "body", &[]);
                    self.frameset_ok = true;
                    self.mode = Mode::InBody;
                    Again
                }
            },
            Mode::InBody => self.in_body(p, t),
            Mode::InTable => self.in_table(p, t),
            Mode::InCaption => {
                let out = match t {
                    Token::Start(x) => matches!(x.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"),
                    Token::End(n) => match n.as_str() {
                        "caption" | "table" => true,
                        "body" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => return Done,
                        _ => false,
                    },
                    _ => false,
                };
                if !out {
                    return self.in_body(p, t);
                }
                if self.in_table_scope(&["caption"]).is_none() {
                    return Done;
                }
                self.imply("");
                self.pop_to(&["caption"]);
                self.clear_to_marker();
                self.mode = Mode::InTable;
                if matches!(t, Token::End(n) if n == "caption") { Done } else { Again }
            }
            Mode::InColumnGroup => match t {
                Token::Text(x) => {
                    let (ws, rest) = Self::split(x);
                    self.add_text(p, ws);
                    if !rest.is_empty() && self.now(&["colgroup"]) {
                        self.stack.pop();
                        self.mode = Mode::InTable;
                        self.token(p, &Token::Text(rest.to_string()));
                    } else if !rest.is_empty() {
                        // (The other letters are ignored, the spaces between them are not.)
                        let ws: String = rest.chars().filter(|c| is_ascii_ws(*c)).collect();
                        self.add_text(p, &ws);
                    }
                    Done
                }
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, None);
                    Done
                }
                Token::Doctype { .. } => Done,
                Token::Eof => self.in_body(p, t),
                Token::Start(x) if x.name == "html" => self.in_body(p, t),
                Token::Start(x) if x.name == "col" => {
                    self.single(p, "col", &x.attrs);
                    Done
                }
                Token::Start(x) if x.name == "template" => self.in_head(p, t),
                Token::End(n) if n == "template" => self.in_head(p, t),
                Token::End(n) if n == "col" => Done,
                _ => {
                    if !self.now(&["colgroup"]) {
                        return Done;
                    }
                    self.stack.pop();
                    self.mode = Mode::InTable;
                    if matches!(t, Token::End(n) if n == "colgroup") { Done } else { Again }
                }
            },
            Mode::InTableBody => match t {
                Token::Start(x) if x.name == "tr" => {
                    self.clear_to(&["tbody", "tfoot", "thead"]);
                    self.open(p, "tr", &x.attrs);
                    self.mode = Mode::InRow;
                    Done
                }
                Token::Start(x) if matches!(x.name.as_str(), "td" | "th") => {
                    self.clear_to(&["tbody", "tfoot", "thead"]);
                    self.open(p, "tr", &[]);
                    self.mode = Mode::InRow;
                    Again
                }
                Token::End(n) if matches!(n.as_str(), "tbody" | "tfoot" | "thead") => {
                    if self.in_table_scope(&[n]).is_some() {
                        self.clear_to(&["tbody", "tfoot", "thead"]);
                        self.stack.pop();
                        self.mode = Mode::InTable;
                    }
                    Done
                }
                Token::Start(Tag { name, .. }) | Token::End(name) if (matches!(t, Token::Start(_)) && matches!(name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead")) || (matches!(t, Token::End(_)) && name == "table") => {
                    if self.in_table_scope(&["tbody", "thead", "tfoot"]).is_none() {
                        return Done;
                    }
                    self.clear_to(&["tbody", "tfoot", "thead"]);
                    self.stack.pop();
                    self.mode = Mode::InTable;
                    Again
                }
                Token::End(n) if matches!(n.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr") => Done,
                _ => self.in_table(p, t),
            },
            Mode::InRow => match t {
                Token::Start(x) if matches!(x.name.as_str(), "td" | "th") => {
                    self.clear_to(&["tr"]);
                    self.open(p, &x.name, &x.attrs);
                    self.mode = Mode::InCell;
                    self.active.push(Active::Marker);
                    Done
                }
                Token::Start(Tag { name, .. }) | Token::End(name) => {
                    let start = matches!(t, Token::Start(_));
                    let out = if start { matches!(name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr") } else { matches!(name.as_str(), "tr" | "table" | "tbody" | "tfoot" | "thead") };
                    if !out {
                        if !start && matches!(name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th") {
                            return Done;
                        }
                        return self.in_table(p, t);
                    }
                    if !start && matches!(name.as_str(), "tbody" | "tfoot" | "thead") && self.in_table_scope(&[name]).is_none() {
                        return Done;
                    }
                    if self.in_table_scope(&["tr"]).is_none() {
                        return Done;
                    }
                    self.clear_to(&["tr"]);
                    self.stack.pop();
                    self.mode = Mode::InTableBody;
                    if !start && name == "tr" { Done } else { Again }
                }
                _ => self.in_table(p, t),
            },
            Mode::InCell => match t {
                Token::End(n) if matches!(n.as_str(), "td" | "th") => {
                    if self.in_table_scope(&[n]).is_some() {
                        self.imply("");
                        self.pop_to(&[n]);
                        self.clear_to_marker();
                        self.mode = Mode::InRow;
                    }
                    Done
                }
                Token::Start(x) if matches!(x.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") => {
                    if self.in_table_scope(&["td", "th"]).is_none() {
                        return Done;
                    }
                    self.close_cell();
                    Again
                }
                Token::End(n) if matches!(n.as_str(), "body" | "caption" | "col" | "colgroup" | "html") => Done,
                Token::End(n) if matches!(n.as_str(), "table" | "tbody" | "tfoot" | "thead" | "tr") => {
                    if self.in_table_scope(&[n]).is_none() {
                        return Done;
                    }
                    self.close_cell();
                    Again
                }
                _ => self.in_body(p, t),
            },
            Mode::InTemplate => match t {
                Token::Text(_) | Token::Comment(_) | Token::Instruction(..) | Token::Doctype { .. } => self.in_body(p, t),
                Token::Start(x) => {
                    let m = match x.name.as_str() {
                        "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => return self.in_head(p, t),
                        "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => Mode::InTable,
                        "col" => Mode::InColumnGroup,
                        "tr" => Mode::InTableBody,
                        "td" | "th" => Mode::InRow,
                        _ => Mode::InBody,
                    };
                    self.templates.pop();
                    self.templates.push(m);
                    self.mode = m;
                    Again
                }
                Token::End(n) if n == "template" => self.in_head(p, t),
                Token::End(_) => Done,
                Token::Eof => {
                    if !self.has("template") {
                        return Done;
                    }
                    self.pop_to(&["template"]);
                    self.clear_to_marker();
                    self.templates.pop();
                    self.reset_mode();
                    Again
                }
            },
            Mode::AfterBody => match t {
                Token::Text(x) => {
                    let (ws, rest) = Self::split(x);
                    if !ws.is_empty() {
                        self.in_body(p, &Token::Text(ws.to_string()));
                    }
                    if !rest.is_empty() {
                        self.mode = Mode::InBody;
                        self.token(p, &Token::Text(rest.to_string()));
                    }
                    Done
                }
                Token::Comment(_) | Token::Instruction(..) => {
                    if let Some(r) = self.stack.first().map(|o| o.node) {
                        self.add_comment(p, t, Some((r, None)));
                    }
                    Done
                }
                Token::Doctype { .. } | Token::Eof => Done,
                Token::Start(x) if x.name == "html" => self.in_body(p, t),
                Token::End(n) if n == "html" => {
                    if self.ctx.is_none() {
                        self.mode = Mode::AfterAfterBody;
                    }
                    Done
                }
                _ => {
                    self.mode = Mode::InBody;
                    Again
                }
            },
            Mode::InFrameset => match t {
                Token::Text(x) => {
                    let ws: String = x.chars().filter(|c| is_ascii_ws(*c)).collect();
                    self.add_text(p, &ws);
                    Done
                }
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, None);
                    Done
                }
                Token::Start(x) => match x.name.as_str() {
                    "html" => self.in_body(p, t),
                    "frameset" => {
                        self.open(p, "frameset", &x.attrs);
                        Done
                    }
                    "frame" => {
                        self.single(p, "frame", &x.attrs);
                        Done
                    }
                    "noframes" => self.in_head(p, t),
                    _ => Done,
                },
                Token::End(n) if n == "frameset" => {
                    if self.stack.len() > 1 {
                        self.stack.pop();
                        if self.ctx.is_none() && !self.now(&["frameset"]) {
                            self.mode = Mode::AfterFrameset;
                        }
                    }
                    Done
                }
                _ => Done,
            },
            Mode::AfterFrameset => match t {
                Token::Text(x) => {
                    let ws: String = x.chars().filter(|c| is_ascii_ws(*c)).collect();
                    self.add_text(p, &ws);
                    Done
                }
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, None);
                    Done
                }
                Token::Start(x) if x.name == "html" => self.in_body(p, t),
                Token::Start(x) if x.name == "noframes" => self.in_head(p, t),
                Token::End(n) if n == "html" => {
                    self.mode = Mode::AfterAfterFrameset;
                    Done
                }
                _ => Done,
            },
            Mode::AfterAfterBody => match t {
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, Some((self.doc, None)));
                    Done
                }
                Token::Doctype { .. } => self.in_body(p, t),
                Token::Start(x) if x.name == "html" => self.in_body(p, t),
                Token::Text(x) => {
                    let (ws, rest) = Self::split(x);
                    if !ws.is_empty() {
                        self.in_body(p, &Token::Text(ws.to_string()));
                    }
                    if !rest.is_empty() {
                        self.mode = Mode::InBody;
                        self.token(p, &Token::Text(rest.to_string()));
                    }
                    Done
                }
                Token::Eof => Done,
                _ => {
                    self.mode = Mode::InBody;
                    Again
                }
            },
            Mode::AfterAfterFrameset => match t {
                Token::Comment(_) | Token::Instruction(..) => {
                    self.add_comment(p, t, Some((self.doc, None)));
                    Done
                }
                Token::Text(x) => {
                    let ws: String = x.chars().filter(|c| is_ascii_ws(*c)).collect();
                    if ws.is_empty() { Done } else { self.in_body(p, &Token::Text(ws)) }
                }
                Token::Start(x) if x.name == "html" => self.in_body(p, t),
                Token::Start(x) if x.name == "noframes" => self.in_head(p, t),
                _ => Done,
            },
        }
    }

    fn root<P: Pagina>(&mut self, p: &mut P, attrs: &[(String, String)]) {
        let o = self.make(p, HTML_NS, "html", attrs, self.doc);
        let n = o.node;
        self.put(p, n, (self.doc, None));
        self.stack.push(o);
        self.mode = Mode::BeforeHead;
    }
    fn make_head<P: Pagina>(&mut self, p: &mut P, attrs: &[(String, String)]) {
        self.open(p, "head", attrs);
        self.head = self.stack.last().cloned();
        self.mode = Mode::InHead;
    }
    fn close_cell(&mut self) {
        self.imply("");
        self.pop_to(&["td", "th"]);
        self.clear_to_marker();
        self.mode = Mode::InRow;
    }

    fn in_head<P: Pagina>(&mut self, p: &mut P, t: &Token) -> Flow {
        match t {
            Token::Text(x) => {
                let (ws, rest) = Self::split(x);
                self.add_text(p, ws);
                if !rest.is_empty() {
                    self.stack.pop();
                    self.mode = Mode::AfterHead;
                    self.token(p, &Token::Text(rest.to_string()));
                }
                return Done;
            }
            Token::Comment(_) | Token::Instruction(..) => {
                self.add_comment(p, t, None);
                return Done;
            }
            Token::Doctype { .. } => return Done,
            Token::Start(x) => match x.name.as_str() {
                "html" => return self.in_body(p, t),
                "base" | "basefont" | "bgsound" | "link" | "meta" => {
                    self.single(p, &x.name, &x.attrs);
                    return Done;
                }
                "title" => {
                    self.open(p, "title", &x.attrs);
                    self.raw_text(p, "title", true);
                    return Done;
                }
                "noframes" | "style" | "script" => {
                    let n = self.open(p, &x.name, &x.attrs);
                    if x.doubled && x.name == "script" {
                        self.doubled.push(n);
                    }
                    self.raw_text(p, &x.name, false);
                    return Done;
                }
                "noscript" => {
                    self.open(p, "noscript", &x.attrs);
                    if self.scripting {
                        self.raw_text(p, "noscript", false);
                    } else {
                        self.mode = Mode::InHeadNoscript;
                    }
                    return Done;
                }
                "template" => {
                    self.active.push(Active::Marker);
                    self.frameset_ok = false;
                    self.mode = Mode::InTemplate;
                    self.templates.push(Mode::InTemplate);
                    self.open(p, "template", &x.attrs);
                    return Done;
                }
                "head" => return Done,
                _ => {}
            },
            Token::End(n) => match n.as_str() {
                "head" => {
                    self.stack.pop();
                    self.mode = Mode::AfterHead;
                    return Done;
                }
                "template" => {
                    if self.has("template") {
                        self.imply_all();
                        self.pop_to(&["template"]);
                        self.clear_to_marker();
                        self.templates.pop();
                        self.reset_mode();
                    }
                    return Done;
                }
                "body" | "html" | "br" => {}
                _ => return Done,
            },
            Token::Eof => {}
        }
        self.stack.pop();
        self.mode = Mode::AfterHead;
        Again
    }

    fn in_table<P: Pagina>(&mut self, p: &mut P, t: &Token) -> Flow {
        match t {
            Token::Text(x) if self.now(TABLE_PLACES) || self.now(&["template"]) => {
                let x = x.replace('\0', "");
                if x.chars().all(is_ascii_ws) {
                    self.add_text(p, &x);
                    return Done;
                }
                self.foster = true;
                self.in_body(p, &Token::Text(x));
                self.foster = false;
                return Done;
            }
            Token::Comment(_) | Token::Instruction(..) => {
                self.add_comment(p, t, None);
                return Done;
            }
            Token::Doctype { .. } => return Done,
            Token::Eof => return self.in_body(p, t),
            Token::Start(x) => match x.name.as_str() {
                "caption" => {
                    self.clear_to(&["table"]);
                    self.active.push(Active::Marker);
                    self.open(p, "caption", &x.attrs);
                    self.mode = Mode::InCaption;
                    return Done;
                }
                "colgroup" => {
                    self.clear_to(&["table"]);
                    self.open(p, "colgroup", &x.attrs);
                    self.mode = Mode::InColumnGroup;
                    return Done;
                }
                "col" => {
                    self.clear_to(&["table"]);
                    self.open(p, "colgroup", &[]);
                    self.mode = Mode::InColumnGroup;
                    return Again;
                }
                "tbody" | "tfoot" | "thead" => {
                    self.clear_to(&["table"]);
                    self.open(p, &x.name, &x.attrs);
                    self.mode = Mode::InTableBody;
                    return Done;
                }
                "td" | "th" | "tr" => {
                    self.clear_to(&["table"]);
                    self.open(p, "tbody", &[]);
                    self.mode = Mode::InTableBody;
                    return Again;
                }
                "table" => {
                    if self.in_table_scope(&["table"]).is_none() {
                        return Done;
                    }
                    self.pop_to(&["table"]);
                    self.reset_mode();
                    return Again;
                }
                "style" | "script" | "template" => return self.in_head(p, t),
                "input" if x.attrs.iter().any(|a| a.0 == "type" && a.1.eq_ignore_ascii_case("hidden")) => {
                    self.single(p, "input", &x.attrs);
                    return Done;
                }
                "form" => {
                    let inside = self.in_template();
                    if inside || self.form.is_none() {
                        let n = self.single(p, "form", &x.attrs);
                        if !inside {
                            self.form = Some(n);
                        }
                    }
                    return Done;
                }
                _ => {}
            },
            Token::End(n) => match n.as_str() {
                "table" => {
                    if self.in_table_scope(&["table"]).is_some() {
                        self.pop_to(&["table"]);
                        self.reset_mode();
                    }
                    return Done;
                }
                "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => return Done,
                "template" => return self.in_head(p, t),
                _ => {}
            },
            Token::Text(_) => {}
        }
        self.foster = true;
        let f = self.in_body(p, t);
        self.foster = false;
        f
    }

    /// The attributes of a second `<html>` or `<body>`.
    fn merge<P: Pagina>(&mut self, p: &mut P, o: &Open, attrs: &[(String, String)]) {
        for (k, v) in attrs {
            if attr(p, o.node, k).is_none() && self.rules.as_ref().is_none_or(|r| r.attribute((HTML_NS, &o.name), "", k, v)) {
                p.set_attr(o.node, "", "", k, v);
                if k.starts_with("on") && self.merged.last() != Some(&o.node) {
                    self.merged.push(o.node);
                }
            }
        }
    }
    /// `<html>` and `<body>` that were already in the page and got a handler (`onload="…"`) from a tag that came later: to be told with the new
    /// nodes (`Pagina::parser_inserted`).
    pub fn merged(&mut self) -> Vec<Node> {
        core::mem::take(&mut self.merged)
    }

    fn in_body<P: Pagina>(&mut self, p: &mut P, t: &Token) -> Flow {
        match t {
            Token::Text(x) => {
                let x = x.replace('\0', "");
                if x.is_empty() {
                    return Done;
                }
                self.reconstruct(p);
                self.add_text(p, &x);
                if !x.chars().all(is_ascii_ws) {
                    self.frameset_ok = false;
                }
                Done
            }
            Token::Comment(_) | Token::Instruction(..) => {
                self.add_comment(p, t, None);
                Done
            }
            Token::Doctype { .. } => Done,
            Token::Eof => {
                if self.templates.is_empty() { Done } else { self.by_mode(p, Mode::InTemplate, t) }
            }
            Token::Start(x) => self.start_in_body(p, t, x),
            Token::End(n) => self.end_in_body(p, t, n),
        }
    }

    fn start_in_body<P: Pagina>(&mut self, p: &mut P, t: &Token, x: &Tag) -> Flow {
        let name = x.name.as_str();
        match name {
            "html" => {
                if !self.has("template") {
                    if let Some(r) = self.stack.first().cloned().filter(|_| self.ctx.is_none()) {
                        self.merge(p, &r, &x.attrs);
                    }
                }
            }
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => return self.in_head(p, t),
            "body" => {
                if let Some(b) = self.stack.get(1).cloned().filter(|o| o.is("body") && !self.has("template")) {
                    self.frameset_ok = false;
                    self.merge(p, &b, &x.attrs);
                }
            }
            "frameset" => {
                if let Some(b) = self.stack.get(1).cloned().filter(|o| o.is("body") && self.frameset_ok) {
                    if p.parent(b.node).is_some() {
                        p.remove(b.node);
                    }
                    self.stack.truncate(1);
                    self.open(p, name, &x.attrs);
                    self.mode = Mode::InFrameset;
                }
            }
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "main" | "menu" | "nav" | "ol" | "p" | "search" | "section" | "summary" | "ul" => {
                self.close_p();
                self.open(p, name, &x.attrs);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.close_p();
                if self.now(HEADINGS) {
                    self.stack.pop();
                }
                self.open(p, name, &x.attrs);
            }
            "pre" | "listing" => {
                self.close_p();
                self.open(p, name, &x.attrs);
                self.skip_lf = true;
                self.frameset_ok = false;
            }
            "form" => {
                let inside = self.in_template();
                if self.form.is_some() && !inside {
                    return Done;
                }
                self.close_p();
                let n = self.open(p, name, &x.attrs);
                if !inside {
                    self.form = Some(n);
                }
            }
            "li" | "dd" | "dt" => {
                self.frameset_ok = false;
                let mates: &[&str] = if name == "li" { &["li"] } else { &["dd", "dt"] };
                for i in (1..self.stack.len()).rev() {
                    let o = &self.stack[i];
                    if o.any(mates) {
                        let mate = o.name.clone();
                        self.imply(&mate);
                        self.pop_to(&[&mate]);
                        break;
                    }
                    if o.special() && !o.any(&["address", "div", "p"]) {
                        break;
                    }
                }
                self.close_p();
                self.open(p, name, &x.attrs);
            }
            "plaintext" => {
                self.close_p();
                self.open(p, name, &x.attrs);
                self.plain = true;
            }
            "button" => {
                if self.in_scope("button") {
                    self.imply("");
                    self.pop_to(&["button"]);
                }
                self.reconstruct(p);
                self.open(p, name, &x.attrs);
                self.frameset_ok = false;
            }
            "a" => {
                let old = self.active.iter().rev().take_while(|a| !matches!(a, Active::Marker)).find_map(|a| match a {
                    Active::El(o, _) if o.is("a") => Some(o.node),
                    _ => None,
                });
                if let Some(old) = old {
                    if !self.adopt(p, "a") {
                        self.end_other("a");
                    }
                    if let Some(i) = self.active_at(old) {
                        self.active.remove(i);
                    }
                    self.stack.retain(|o| o.node != old);
                }
                self.reconstruct(p);
                self.open_formatting(p, x);
            }
            "b" | "big" | "code" | "em" | "font" | "i" | "s" | "small" | "strike" | "strong" | "tt" | "u" => {
                self.reconstruct(p);
                self.open_formatting(p, x);
            }
            "nobr" => {
                self.reconstruct(p);
                if self.in_scope("nobr") {
                    if !self.adopt(p, "nobr") {
                        self.end_other("nobr");
                    }
                    self.reconstruct(p);
                }
                self.open_formatting(p, x);
            }
            "applet" | "marquee" | "object" => {
                self.reconstruct(p);
                self.open(p, name, &x.attrs);
                self.active.push(Active::Marker);
                self.frameset_ok = false;
            }
            "table" => {
                if !p.is_quirks(self.doc) {
                    self.close_p();
                }
                self.open(p, name, &x.attrs);
                self.frameset_ok = false;
                self.mode = Mode::InTable;
            }
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" => {
                self.reconstruct(p);
                self.single(p, name, &x.attrs);
                self.frameset_ok = false;
            }
            "image" => {
                self.reconstruct(p);
                self.single(p, "img", &x.attrs);
                self.frameset_ok = false;
            }
            "input" => {
                if self.in_select_context() {
                    return Done;
                }
                if self.in_scope("select") {
                    self.pop_to(&["select"]);
                }
                self.reconstruct(p);
                self.single(p, name, &x.attrs);
                if !x.attrs.iter().any(|a| a.0 == "type" && a.1.eq_ignore_ascii_case("hidden")) {
                    self.frameset_ok = false;
                }
            }
            "param" | "source" | "track" => {
                self.single(p, name, &x.attrs);
            }
            "hr" => {
                self.close_p();
                if self.in_scope("select") {
                    self.imply("");
                }
                self.single(p, name, &x.attrs);
                self.frameset_ok = false;
            }
            "textarea" => {
                self.open(p, name, &x.attrs);
                self.frameset_ok = false;
                self.raw_text(p, name, true);
            }
            "xmp" => {
                self.close_p();
                self.reconstruct(p);
                self.frameset_ok = false;
                self.open(p, name, &x.attrs);
                self.raw_text(p, name, false);
            }
            "iframe" => {
                self.frameset_ok = false;
                self.open(p, name, &x.attrs);
                self.raw_text(p, name, false);
            }
            "noembed" => {
                self.open(p, name, &x.attrs);
                self.raw_text(p, name, false);
            }
            "noscript" if self.scripting => {
                self.open(p, name, &x.attrs);
                self.raw_text(p, name, false);
            }
            "select" => {
                if self.in_select_context() {
                    return Done;
                }
                if self.in_scope("select") {
                    self.pop_to(&["select"]);
                    return Done;
                }
                self.reconstruct(p);
                self.open(p, name, &x.attrs);
                self.frameset_ok = false;
            }
            "option" | "optgroup" => {
                if self.in_scope("select") {
                    self.imply(if name == "option" { "optgroup" } else { "" });
                } else if self.now(&["option"]) {
                    self.stack.pop();
                }
                self.reconstruct(p);
                self.open(p, name, &x.attrs);
            }
            "rb" | "rtc" => {
                if self.in_scope("ruby") {
                    self.imply("");
                }
                self.open(p, name, &x.attrs);
            }
            "rp" | "rt" => {
                if self.in_scope("ruby") {
                    self.imply("rtc");
                }
                self.open(p, name, &x.attrs);
            }
            "math" | "svg" => {
                self.reconstruct(p);
                self.open_ns(p, if name == "svg" { SVG_NS } else { MATHML_NS }, name, &x.attrs);
                if x.self_closing {
                    self.stack.pop();
                }
            }
            "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {}
            _ => {
                self.reconstruct(p);
                self.open(p, name, &x.attrs);
            }
        }
        Done
    }
    fn in_template(&self) -> bool {
        self.has("template") || self.ctx.as_ref().is_some_and(|c| c.is("template"))
    }
    fn in_select_context(&self) -> bool {
        self.ctx.as_ref().is_some_and(|c| c.is("select"))
    }
    fn open_formatting<P: Pagina>(&mut self, p: &mut P, x: &Tag) {
        self.open(p, &x.name, &x.attrs);
        if let Some(o) = self.stack.last().cloned() {
            self.remember(o, &x.attrs);
        }
    }

    fn end_in_body<P: Pagina>(&mut self, p: &mut P, t: &Token, name: &str) -> Flow {
        match name {
            "template" => return self.in_head(p, t),
            "body" | "html" => {
                if self.in_scope("body") {
                    self.mode = Mode::AfterBody;
                    if name == "html" {
                        return Again;
                    }
                }
            }
            "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "listing" | "main" | "menu" | "nav" | "ol" | "pre" | "search" | "section" | "select" | "summary" | "ul" => {
                if self.in_scope(name) {
                    self.imply("");
                    self.pop_to(&[name]);
                }
            }
            "form" => {
                if self.in_template() {
                    if self.in_scope("form") {
                        self.imply("");
                        self.pop_to(&["form"]);
                    }
                } else if let Some(n) = self.form.take() {
                    let i = self.stack.iter().rposition(|o| o.node == n);
                    if let Some(i) = i.filter(|i| !self.stack[i + 1..].iter().any(Open::stops)) {
                        let node = self.stack[i].node;
                        self.imply("");
                        self.stack.retain(|o| o.node != node);
                    }
                }
            }
            "p" => {
                if self.find(&["p"], &["button"]).is_none() {
                    self.open(p, "p", &[]);
                }
                self.close_p();
            }
            "li" => {
                if self.find(&["li"], &["ol", "ul"]).is_some() {
                    self.imply("li");
                    self.pop_to(&["li"]);
                }
            }
            "dd" | "dt" => {
                if self.in_scope(name) {
                    self.imply(name);
                    self.pop_to(&[name]);
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if self.find(HEADINGS, &[]).is_some() {
                    self.imply("");
                    self.pop_to(HEADINGS);
                }
            }
            "applet" | "marquee" | "object" => {
                if self.in_scope(name) {
                    self.imply("");
                    self.pop_to(&[name]);
                    self.clear_to_marker();
                }
            }
            "br" => {
                self.reconstruct(p);
                self.single(p, "br", &[]);
                self.frameset_ok = false;
            }
            _ if FORMATTING.contains(&name) && self.adopt(p, name) => {}
            _ => self.end_other(name),
        }
        Done
    }

    /// "Any other end tag"
    fn end_other(&mut self, name: &str) {
        for i in (1..self.stack.len()).rev() {
            if self.stack[i].is(name) {
                self.imply(name);
                self.cut(i);
                break;
            }
            if self.stack[i].special() {
                break;
            }
        }
    }
}

/// A parser for a piece of HTML meant for the element `context`; what it reads goes into `root`.
pub fn fragment<P: Pagina>(p: &P, text: &str, context: Node, root: Node) -> Parser {
    let ctx = (p.namespace(context).to_string(), p.local_name(context).to_string());
    let holds = ctx.0 == MATHML_NS && ctx.1 == "annotation-xml" && attr(p, context, "encoding").is_some_and(|v| v.eq_ignore_ascii_case("text/html") || v.eq_ignore_ascii_case("application/xhtml+xml"));
    let mut form = Some(context);
    while let Some(x) = form.filter(|x| !(p.kind(*x) == Some(NodeKind::Element) && p.local_name(*x) == "form" && p.namespace(*x) == HTML_NS)) {
        form = p.parent(x);
    }
    let made = Parser::new(text, p.owner_document(context), Some((root, ctx))).in_form(form);
    if holds { made.in_html_point() } else { made }
}

/// The name of a `<?start?>` or `<?marker?>`.
fn mark_name<P: Pagina>(p: &P, n: Node) -> Option<String> {
    if p.kind(n) != Some(NodeKind::Pi) || !matches!(p.local_name(n), "start" | "marker") {
        return None;
    }
    pseudo_attributes(p.data(n))?.into_iter().find(|a| a.0 == "name").map(|a| a.1)
}
/// Is `a` before `b` in the tree? (Neither holds the other.)
fn comes_before<P: Pagina>(p: &P, a: Node, b: Node) -> bool {
    let line = |mut n: Node| {
        let mut l = alloc::vec![n];
        while let Some(up) = p.parent(n) {
            l.push(up);
            n = up;
        }
        l.reverse();
        l
    };
    let (x, y) = (line(a), line(b));
    let Some(i) = x.iter().zip(&y).position(|(m, n)| m != n) else { return x.len() < y.len() };
    let mut n = p.next_sibling(x[i]);
    while let Some(m) = n {
        if m == y[i] {
            return true;
        }
        n = p.next_sibling(m);
    }
    false
}
/// The attributes written in a processing instruction (DOM, "update attributes from data"; "Associating Style Sheets with XML documents",
/// PseudoAtts): `None` = it does not follow the grammar, so it has none.
pub fn pseudo_attributes(data: &str) -> Option<Vec<(String, String)>> {
    let ws = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
    let mut out: Vec<(String, String)> = Vec::new();
    let mut rest = data.trim_start_matches(ws);
    while !rest.is_empty() {
        let end = rest.find(|c| ws(c) || c == '=')?;
        let name = &rest[..end];
        if !crate::xml::is_name(name) || out.iter().any(|a| a.0 == name) {
            return None;
        }
        rest = rest[end..].trim_start_matches(ws).strip_prefix('=')?.trim_start_matches(ws);
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (raw, after) = rest[1..].split_once(quote)?;
        let mut value = String::new();
        let mut left = raw;
        while let Some(c) = left.chars().next() {
            left = &left[c.len_utf8()..];
            value.push(match c {
                '<' => return None,
                '&' => {
                    let (name, more) = left.split_once(';')?;
                    left = more;
                    match name.strip_prefix('#') {
                        Some(n) => {
                            let (digits, base) = n.strip_prefix('x').map_or((n, 10), |h| (h, 16));
                            if digits.is_empty() || !digits.chars().all(|c| c.is_digit(base)) {
                                return None;
                            }
                            char::from_u32(u32::from_str_radix(digits, base).ok()?).filter(|c| crate::xml::is_char(*c))?
                        }
                        None => match name {
                            "amp" => '&',
                            "lt" => '<',
                            "gt" => '>',
                            "quot" => '"',
                            "apos" => '\'',
                            _ => return None,
                        },
                    }
                }
                c if crate::xml::is_char(c) => c,
                _ => return None,
            });
        }
        out.push((name.to_string(), value));
        rest = after.trim_start_matches(ws);
        if !rest.is_empty() && rest.len() == after.len() {
            return None;
        }
    }
    Some(out)
}

fn take_out<P: Pagina>(p: &mut P, n: Node) {
    if p.parent(n).is_some() {
        p.remove(n);
    }
}

fn change_document<P: Pagina>(p: &mut P, n: Node, doc: Node) {
    let mut todo = alloc::vec![n];
    while let Some(x) = todo.pop() {
        p.set_owner_document(x, doc);
        let mut c = p.first_child(x);
        while let Some(y) = c {
            todo.push(y);
            c = p.next_sibling(y);
        }
    }
}

fn svg_name(n: &str) -> String {
    SVG_NAMES.iter().find(|s| s.eq_ignore_ascii_case(n)).map_or_else(|| n.to_string(), |s| s.to_string())
}

/// (namespace, prefix, name) of an attribute of an SVG or MathML element.
fn foreign_attr<'a>(ns: &str, k: &'a str) -> (&'static str, &'a str, &'a str) {
    match k {
        "xlink:actuate" | "xlink:arcrole" | "xlink:href" | "xlink:role" | "xlink:show" | "xlink:title" | "xlink:type" => (XLINK_NS, "xlink", &k[6..]),
        "xml:lang" | "xml:space" => (XML_NS, "xml", &k[4..]),
        "xmlns" => (XMLNS_NS, "", k),
        "xmlns:xlink" => (XMLNS_NS, "xmlns", "xlink"),
        "definitionurl" if ns == MATHML_NS => ("", "", "definitionURL"),
        _ if ns == SVG_NS => ("", "", SVG_ATTRS.iter().find(|s| s.eq_ignore_ascii_case(k)).copied().unwrap_or(k)),
        _ => ("", "", k),
    }
}

/// `t` = what comes after `<!doctype`; `cut` = the text ended inside it.
fn doctype(t: &str, cut: bool) -> Token {
    let t = t.trim_start_matches(is_ascii_ws);
    let end = t.find(is_ascii_ws).unwrap_or(t.len());
    let mut quirks = cut || t.is_empty();
    let name = (end > 0).then(|| lower(&t[..end]));
    let rest = t[end..].trim_start_matches(is_ascii_ws);
    /// A text in quotes: (the text, what follows, its end was there).
    fn quoted(s: &str) -> Option<(String, &str, bool)> {
        let s = s.trim_start_matches(is_ascii_ws);
        let q = s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let body = &s[1..];
        Some(match body.find(q) {
            Some(e) => (body[..e].to_string(), &body[e + 1..], true),
            None => (body.to_string(), "", false),
        })
    }
    let (mut public, mut system) = (None, None);
    let word = rest.get(..6).map(lower);
    match word.as_deref() {
        Some("public") => match quoted(&rest[6..]) {
            Some((x, r, whole)) => {
                public = Some(x);
                quirks |= !whole;
                match quoted(r) {
                    Some((y, _, whole)) => {
                        system = Some(y);
                        quirks |= !whole;
                    }
                    None => quirks |= !r.trim_start_matches(is_ascii_ws).is_empty(),
                }
            }
            None => quirks = true,
        },
        Some("system") => match quoted(&rest[6..]) {
            Some((x, _, whole)) => {
                system = Some(x);
                quirks |= !whole;
            }
            None => quirks = true,
        },
        _ => quirks |= !rest.is_empty(),
    }
    Token::Doctype { name, public, system, quirks }
}

/// Does this doctype put the document in quirks mode?
fn quirky(name: &str, public: Option<&str>, system: Option<&str>) -> bool {
    const PUBLIC: &[&str] = &[
        "+//silmaril//dtd html pro v0r11 19970101//", "-//as//dtd html 3.0 aswedit + extensions//", "-//advasoft ltd//dtd html 3.0 aswedit + extensions//", "-//ietf//dtd html 2.0 level 1//",
        "-//ietf//dtd html 2.0 level 2//", "-//ietf//dtd html 2.0 strict level 1//", "-//ietf//dtd html 2.0 strict level 2//", "-//ietf//dtd html 2.0 strict//", "-//ietf//dtd html 2.0//",
        "-//ietf//dtd html 2.1e//", "-//ietf//dtd html 3.0//", "-//ietf//dtd html 3.2 final//", "-//ietf//dtd html 3.2//", "-//ietf//dtd html 3//", "-//ietf//dtd html level 0//",
        "-//ietf//dtd html level 1//", "-//ietf//dtd html level 2//", "-//ietf//dtd html level 3//", "-//ietf//dtd html strict level 0//", "-//ietf//dtd html strict level 1//",
        "-//ietf//dtd html strict level 2//", "-//ietf//dtd html strict level 3//", "-//ietf//dtd html strict//", "-//ietf//dtd html//", "-//metrius//dtd metrius presentational//",
        "-//microsoft//dtd internet explorer 2.0 html strict//", "-//microsoft//dtd internet explorer 2.0 html//", "-//microsoft//dtd internet explorer 2.0 tables//",
        "-//microsoft//dtd internet explorer 3.0 html strict//", "-//microsoft//dtd internet explorer 3.0 html//", "-//microsoft//dtd internet explorer 3.0 tables//",
        "-//netscape comm. corp.//dtd html//", "-//netscape comm. corp.//dtd strict html//", "-//o'reilly and associates//dtd html 2.0//", "-//o'reilly and associates//dtd html extended 1.0//",
        "-//o'reilly and associates//dtd html extended relaxed 1.0//", "-//sq//dtd html 2.0 hotmetal + extensions//", "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
        "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//", "-//spyglass//dtd html 2.0 extended//", "-//sun microsystems corp.//dtd hotjava html//",
        "-//sun microsystems corp.//dtd hotjava strict html//", "-//w3c//dtd html 3 1995-03-24//", "-//w3c//dtd html 3.2 draft//", "-//w3c//dtd html 3.2 final//", "-//w3c//dtd html 3.2//",
        "-//w3c//dtd html 3.2s draft//", "-//w3c//dtd html 4.0 frameset//", "-//w3c//dtd html 4.0 transitional//", "-//w3c//dtd html experimental 19960712//",
        "-//w3c//dtd html experimental 970421//", "-//w3c//dtd w3 html//", "-//w3o//dtd w3 html 3.0//", "-//webtechs//dtd mozilla html 2.0//", "-//webtechs//dtd mozilla html//",
    ];
    let id = lower(public.unwrap_or(""));
    name != "html"
        || matches!(id.as_str(), "-//w3o//dtd w3 html strict 3.0//en//" | "-/w3c/dtd html 4.0 transitional/en" | "html")
        || system.is_some_and(|s| s.eq_ignore_ascii_case("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd"))
        || PUBLIC.iter().any(|x| id.starts_with(x))
        || (system.is_none_or(str::is_empty) && (id.starts_with("-//w3c//dtd html 4.01 frameset//") || id.starts_with("-//w3c//dtd html 4.01 transitional//")))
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
