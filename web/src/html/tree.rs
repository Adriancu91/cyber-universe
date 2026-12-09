//! The tree construction stage of the WHATWG HTML standard ("Tree construction"): the insertion modes, the stack of
//! open elements, the list of active formatting elements, foster parenting, the adoption agency algorithm, templates,
//! foreign content (SVG, MathML) and the fragment case. No scripts run (the browser has no JavaScript at step N1), so
//! the parts about script execution, custom elements, the sanitizer and streaming do not apply.

use super::tokenizer::{Doctype, State, Tag, Token, Tokenizer};
use crate::dom::{Attribute, Document, Element, NodeData, NodeId, Ns, Quirks};
use alloc::{string::String, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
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

/// A token as the tree builder sees it: character runs are split so that one run is all whitespace, all NULs or all
/// other characters (every rule of the standard depends only on that class).
#[derive(Clone, Debug)]
enum Tok {
    Ws(String),
    Null(usize),
    Text(String),
    Start(Tag),
    End(Tag),
    Comment(String),
    Doctype(Doctype),
    Eof,
}

#[derive(Clone, Debug)]
enum Entry {
    Marker,
    Elem(NodeId, Tag),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Default,
    ListItem,
    Button,
    Table,
}

fn is_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0C' | '\r' | ' ')
}

/// Splits a character run into class runs.
fn split_chars(s: &str, out: &mut Vec<Tok>) {
    let mut cur = String::new();
    let mut class = 0u8; // 1 = whitespace, 2 = NUL, 3 = other
    let mut nulls = 0usize;
    let flush = |cur: &mut String, class: u8, nulls: &mut usize, out: &mut Vec<Tok>| match class {
        1 => out.push(Tok::Ws(core::mem::take(cur))),
        2 => {
            out.push(Tok::Null(*nulls));
            *nulls = 0;
        }
        3 => out.push(Tok::Text(core::mem::take(cur))),
        _ => {}
    };
    for c in s.chars() {
        let k = if c == '\0' { 2 } else if is_ws(c) { 1 } else { 3 };
        if k != class {
            flush(&mut cur, class, &mut nulls, out);
            class = k;
        }
        if k == 2 {
            nulls += 1;
        } else {
            cur.push(c);
        }
    }
    flush(&mut cur, class, &mut nulls, out);
}

const SPECIAL_HTML: &[&str] = &[
    "address", "applet", "area", "article", "aside", "base", "basefont", "bgsound", "blockquote", "body", "br", "button",
    "caption", "center", "col", "colgroup", "dd", "details", "dir", "div", "dl", "dt", "embed", "fieldset", "figcaption",
    "figure", "footer", "form", "frame", "frameset", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "hr",
    "html", "iframe", "img", "input", "keygen", "li", "link", "listing", "main", "marquee", "menu", "meta", "nav",
    "noembed", "noframes", "noscript", "object", "ol", "p", "param", "plaintext", "pre", "script", "search", "section",
    "select", "source", "style", "summary", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead",
    "title", "tr", "track", "ul", "wbr", "xmp",
];

const IMPLIED_END: &[&str] = &["dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc"];
const IMPLIED_END_THOROUGH: &[&str] =
    &["caption", "colgroup", "dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc", "tbody", "td", "tfoot", "th", "thead", "tr"];
/// The elements that may stay open at the end of the body without a parse error.
const MAY_STAY_OPEN: &[&str] =
    &["dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc", "tbody", "td", "tfoot", "th", "thead", "tr", "body", "html"];

const SVG_TAGS: &[(&str, &str)] = &[
    ("altglyph", "altGlyph"),
    ("altglyphdef", "altGlyphDef"),
    ("altglyphitem", "altGlyphItem"),
    ("animatecolor", "animateColor"),
    ("animatemotion", "animateMotion"),
    ("animatetransform", "animateTransform"),
    ("clippath", "clipPath"),
    ("feblend", "feBlend"),
    ("fecolormatrix", "feColorMatrix"),
    ("fecomponenttransfer", "feComponentTransfer"),
    ("fecomposite", "feComposite"),
    ("feconvolvematrix", "feConvolveMatrix"),
    ("fediffuselighting", "feDiffuseLighting"),
    ("fedisplacementmap", "feDisplacementMap"),
    ("fedistantlight", "feDistantLight"),
    ("fedropshadow", "feDropShadow"),
    ("feflood", "feFlood"),
    ("fefunca", "feFuncA"),
    ("fefuncb", "feFuncB"),
    ("fefuncg", "feFuncG"),
    ("fefuncr", "feFuncR"),
    ("fegaussianblur", "feGaussianBlur"),
    ("feimage", "feImage"),
    ("femerge", "feMerge"),
    ("femergenode", "feMergeNode"),
    ("femorphology", "feMorphology"),
    ("feoffset", "feOffset"),
    ("fepointlight", "fePointLight"),
    ("fespecularlighting", "feSpecularLighting"),
    ("fespotlight", "feSpotLight"),
    ("fetile", "feTile"),
    ("feturbulence", "feTurbulence"),
    ("foreignobject", "foreignObject"),
    ("glyphref", "glyphRef"),
    ("lineargradient", "linearGradient"),
    ("radialgradient", "radialGradient"),
    ("textpath", "textPath"),
];

const SVG_ATTRS: &[(&str, &str)] = &[
    ("attributename", "attributeName"),
    ("attributetype", "attributeType"),
    ("basefrequency", "baseFrequency"),
    ("baseprofile", "baseProfile"),
    ("calcmode", "calcMode"),
    ("clippathunits", "clipPathUnits"),
    ("diffuseconstant", "diffuseConstant"),
    ("edgemode", "edgeMode"),
    ("filterunits", "filterUnits"),
    ("glyphref", "glyphRef"),
    ("gradienttransform", "gradientTransform"),
    ("gradientunits", "gradientUnits"),
    ("kernelmatrix", "kernelMatrix"),
    ("kernelunitlength", "kernelUnitLength"),
    ("keypoints", "keyPoints"),
    ("keysplines", "keySplines"),
    ("keytimes", "keyTimes"),
    ("lengthadjust", "lengthAdjust"),
    ("limitingconeangle", "limitingConeAngle"),
    ("markerheight", "markerHeight"),
    ("markerunits", "markerUnits"),
    ("markerwidth", "markerWidth"),
    ("maskcontentunits", "maskContentUnits"),
    ("maskunits", "maskUnits"),
    ("numoctaves", "numOctaves"),
    ("pathlength", "pathLength"),
    ("patterncontentunits", "patternContentUnits"),
    ("patterntransform", "patternTransform"),
    ("patternunits", "patternUnits"),
    ("pointsatx", "pointsAtX"),
    ("pointsaty", "pointsAtY"),
    ("pointsatz", "pointsAtZ"),
    ("preservealpha", "preserveAlpha"),
    ("preserveaspectratio", "preserveAspectRatio"),
    ("primitiveunits", "primitiveUnits"),
    ("refx", "refX"),
    ("refy", "refY"),
    ("repeatcount", "repeatCount"),
    ("repeatdur", "repeatDur"),
    ("requiredextensions", "requiredExtensions"),
    ("requiredfeatures", "requiredFeatures"),
    ("specularconstant", "specularConstant"),
    ("specularexponent", "specularExponent"),
    ("spreadmethod", "spreadMethod"),
    ("startoffset", "startOffset"),
    ("stddeviation", "stdDeviation"),
    ("stitchtiles", "stitchTiles"),
    ("surfacescale", "surfaceScale"),
    ("systemlanguage", "systemLanguage"),
    ("tablevalues", "tableValues"),
    ("targetx", "targetX"),
    ("targety", "targetY"),
    ("textlength", "textLength"),
    ("viewbox", "viewBox"),
    ("viewtarget", "viewTarget"),
    ("xchannelselector", "xChannelSelector"),
    ("ychannelselector", "yChannelSelector"),
    ("zoomandpan", "zoomAndPan"),
];

const QUIRKS_PUBLIC_PREFIXES: &[&str] = &[
    "+//silmaril//dtd html pro v0r11 19970101//",
    "-//as//dtd html 3.0 aswedit + extensions//",
    "-//advasoft ltd//dtd html 3.0 aswedit + extensions//",
    "-//ietf//dtd html 2.0 level 1//",
    "-//ietf//dtd html 2.0 level 2//",
    "-//ietf//dtd html 2.0 strict level 1//",
    "-//ietf//dtd html 2.0 strict level 2//",
    "-//ietf//dtd html 2.0 strict//",
    "-//ietf//dtd html 2.0//",
    "-//ietf//dtd html 2.1e//",
    "-//ietf//dtd html 3.0//",
    "-//ietf//dtd html 3.2 final//",
    "-//ietf//dtd html 3.2//",
    "-//ietf//dtd html 3//",
    "-//ietf//dtd html level 0//",
    "-//ietf//dtd html level 1//",
    "-//ietf//dtd html level 2//",
    "-//ietf//dtd html level 3//",
    "-//ietf//dtd html strict level 0//",
    "-//ietf//dtd html strict level 1//",
    "-//ietf//dtd html strict level 2//",
    "-//ietf//dtd html strict level 3//",
    "-//ietf//dtd html strict//",
    "-//ietf//dtd html//",
    "-//metrius//dtd metrius presentational//",
    "-//microsoft//dtd internet explorer 2.0 html strict//",
    "-//microsoft//dtd internet explorer 2.0 html//",
    "-//microsoft//dtd internet explorer 2.0 tables//",
    "-//microsoft//dtd internet explorer 3.0 html strict//",
    "-//microsoft//dtd internet explorer 3.0 html//",
    "-//microsoft//dtd internet explorer 3.0 tables//",
    "-//netscape comm. corp.//dtd html//",
    "-//netscape comm. corp.//dtd strict html//",
    "-//o'reilly and associates//dtd html 2.0//",
    "-//o'reilly and associates//dtd html extended 1.0//",
    "-//o'reilly and associates//dtd html extended relaxed 1.0//",
    "-//sq//dtd html 2.0 hotmetal + extensions//",
    "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
    "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//",
    "-//spyglass//dtd html 2.0 extended//",
    "-//sun microsystems corp.//dtd hotjava html//",
    "-//sun microsystems corp.//dtd hotjava strict html//",
    "-//w3c//dtd html 3 1995-03-24//",
    "-//w3c//dtd html 3.2 draft//",
    "-//w3c//dtd html 3.2 final//",
    "-//w3c//dtd html 3.2//",
    "-//w3c//dtd html 3.2s draft//",
    "-//w3c//dtd html 4.0 frameset//",
    "-//w3c//dtd html 4.0 transitional//",
    "-//w3c//dtd html experimental 19960712//",
    "-//w3c//dtd html experimental 970421//",
    "-//w3c//dtd w3 html//",
    "-//w3o//dtd w3 html 3.0//",
    "-//webtechs//dtd mozilla html 2.0//",
    "-//webtechs//dtd mozilla html//",
];

fn doctype_quirks(d: &Doctype) -> Quirks {
    let public = d.public_id.as_deref().map(|s| s.to_ascii_lowercase());
    let system = d.system_id.as_deref().map(|s| s.to_ascii_lowercase());
    let p = public.as_deref().unwrap_or("");
    let starts = |x: &str| public.is_some() && p.starts_with(x);
    if d.force_quirks
        || d.name.as_deref() != Some("html")
        || public.as_deref() == Some("-//w3o//dtd w3 html strict 3.0//en//")
        || public.as_deref() == Some("-/w3c/dtd html 4.0 transitional/en")
        || public.as_deref() == Some("html")
        || system.as_deref() == Some("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd")
        || QUIRKS_PUBLIC_PREFIXES.iter().any(|x| starts(x))
        || (system.is_none() && (starts("-//w3c//dtd html 4.01 frameset//") || starts("-//w3c//dtd html 4.01 transitional//")))
    {
        Quirks::Full
    } else if starts("-//w3c//dtd xhtml 1.0 frameset//")
        || starts("-//w3c//dtd xhtml 1.0 transitional//")
        || (system.is_some() && (starts("-//w3c//dtd html 4.01 frameset//") || starts("-//w3c//dtd html 4.01 transitional//")))
    {
        Quirks::Limited
    } else {
        Quirks::No
    }
}

/// The void elements (HTML §13.1.2): never closed by an end tag.
const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Scripting enabled for the parser (only changes how `noscript` is parsed). The browser has no JavaScript at N1.
    pub scripting: bool,
    /// An XHTML document read with the HTML parser: `<div/>` is an element closed at once, as in XML (the web-platform
    /// tests' `.xht` files use it). Not a full XML parser.
    pub xml: bool,
}

pub struct TreeBuilder {
    pub doc: Document,
    tok: Tokenizer,
    mode: Mode,
    original: Mode,
    templates: Vec<Mode>,
    open: Vec<NodeId>,
    active: Vec<Entry>,
    head: Option<NodeId>,
    form: Option<NodeId>,
    frameset_ok: bool,
    foster: bool,
    scripting: bool,
    xml: bool,
    /// XML: the namespace prefixes declared so far (`xmlns:p="uri"`), for prefixed element names.
    xml_prefixes: Vec<(String, String)>,
    context: Option<NodeId>,
    table_chars: Vec<Tok>,
    skip_lf: bool,
    done: bool,
    pub errors: usize,
}

/// Parses a whole document.
pub fn parse(html: &str, opts: Options) -> Document {
    // A byte order mark is not content (HTML §13.2.3.1: the decoder drops it).
    let html = html.strip_prefix('\u{FEFF}').unwrap_or(html);
    let xml = opts.xml;
    let mut b = TreeBuilder::new(html, opts);
    b.run();
    let mut doc = b.doc;
    doc.xml = xml;
    fill_selected_content(&mut doc);
    doc
}

/// A `select` with a `selectedcontent` element shows a copy of its selected option there (the option with `selected`,
/// the last one if several have it, else the first option) — the standard's "update a select's selectedcontent".
fn fill_selected_content(doc: &mut Document) {
    let selects: Vec<NodeId> = (0..doc.nodes.len()).filter(|&n| doc.is(n, Ns::Html, "select") && doc.parent(n).is_some()).collect();
    for sel in selects {
        let mut target = None;
        let mut options = Vec::new();
        let mut stack: Vec<NodeId> = doc.children(sel).iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            if doc.is(n, Ns::Html, "selectedcontent") && target.is_none() {
                target = Some(n);
            } else if doc.is(n, Ns::Html, "option") {
                options.push(n);
            }
            if !doc.is(n, Ns::Html, "select") {
                stack.extend(doc.children(n).iter().rev());
            }
        }
        let (Some(target), Some(&first)) = (target, options.first()) else { continue };
        let chosen = options.iter().rev().find(|&&o| doc.element(o).is_some_and(|e| e.attr("selected").is_some())).copied().unwrap_or(first);
        for k in doc.children(target).to_vec() {
            doc.detach(k);
        }
        for k in doc.children(chosen).to_vec() {
            let copy = deep_clone(doc, k);
            doc.append(target, copy);
        }
    }
}

fn deep_clone(doc: &mut Document, n: NodeId) -> NodeId {
    let data = doc.nodes[n].data.clone();
    let c = doc.create(data);
    for k in doc.children(n).to_vec() {
        let kc = deep_clone(doc, k);
        doc.append(c, kc);
    }
    c
}

/// The fragment parsing algorithm (innerHTML): `html` parsed as the contents of an element named `context` in
/// namespace `ns`. The result: a document whose node 0 holds the parsed nodes as its children.
pub fn parse_fragment(html: &str, ns: Ns, context: &str, opts: Options) -> Document {
    let mut b = TreeBuilder::new(html, opts);
    let ctx = b.doc.create(NodeData::Element(Element { ns, name: String::from(context), attrs: Vec::new(), template: None }));
    b.context = Some(ctx);
    if ns == Ns::Html {
        b.tok.state = match context {
            "title" | "textarea" => State::RcData,
            "style" | "xmp" | "iframe" | "noembed" | "noframes" => State::RawText,
            "script" => State::ScriptData,
            "noscript" if b.scripting => State::RawText,
            "plaintext" => State::PlainText,
            _ => State::Data,
        };
    }
    let root = b.new_element(Ns::Html, "html", Vec::new());
    b.doc.append(Document::ROOT, root);
    b.open.push(root);
    if ns == Ns::Html && context == "template" {
        b.templates.push(Mode::InTemplate);
    }
    b.reset_mode();
    b.run();
    // The result is the children of the html element, moved under the document node.
    let mut doc = b.doc;
    let kids: Vec<NodeId> = doc.children(root).to_vec();
    doc.detach(root);
    for k in kids {
        doc.append(Document::ROOT, k);
    }
    doc
}

impl TreeBuilder {
    pub fn new(html: &str, opts: Options) -> TreeBuilder {
        TreeBuilder {
            doc: Document::new(),
            tok: Tokenizer::new(html),
            mode: Mode::Initial,
            original: Mode::Initial,
            templates: Vec::new(),
            open: Vec::new(),
            active: Vec::new(),
            head: None,
            form: None,
            frameset_ok: true,
            foster: false,
            scripting: opts.scripting,
            xml: opts.xml,
            xml_prefixes: Vec::new(),
            context: None,
            table_chars: Vec::new(),
            skip_lf: false,
            done: false,
            errors: 0,
        }
    }

    /// An XML element name without a prefix bound to the XHTML, SVG or MathML namespace (`svg:rect` → `rect`): the
    /// tree builder then puts it in that namespace as it would the plain name.
    fn unprefixed(&self, name: &str) -> String {
        if let Some((p, local)) = name.split_once(':')
            && let Some((_, uri)) = self.xml_prefixes.iter().rev().find(|(q, _)| q == p)
            && matches!(uri.as_str(), "http://www.w3.org/2000/svg" | "http://www.w3.org/1998/Math/MathML" | "http://www.w3.org/1999/xhtml")
        {
            return String::from(local);
        }
        String::from(name)
    }

    pub fn run(&mut self) {
        let mut toks = Vec::new();
        while !self.done {
            let t = self.tok.next_token();
            if self.xml {
                self.xml_token(t);
                continue;
            }
            let mut closed_at_once = false;
            toks.clear();
            match t {
                Token::Chars(s) => {
                    let s = if self.skip_lf { s.strip_prefix('\n').map(String::from).unwrap_or(s) } else { s };
                    self.skip_lf = false;
                    split_chars(&s, &mut toks);
                }
                Token::StartTag(mut t) => {
                    if self.xml {
                        for a in &t.attrs {
                            if let Some(p) = a.name.strip_prefix("xmlns:") {
                                self.xml_prefixes.push((String::from(p), a.value.clone()));
                            }
                        }
                        t.name = self.unprefixed(&t.name);
                    }
                    let close = self.xml && t.self_closing && !VOID.contains(&t.name.as_str());
                    let name = t.name.clone();
                    toks.push(Tok::Start(t));
                    if close {
                        toks.push(Tok::End(Tag { name, attrs: Vec::new(), self_closing: false }));
                        closed_at_once = true;
                    }
                }
                Token::EndTag(mut t) => {
                    if self.xml {
                        t.name = self.unprefixed(&t.name);
                    }
                    toks.push(Tok::End(t))
                }
                Token::Comment(c) => toks.push(Tok::Comment(c)),
                Token::Doctype(d) => toks.push(Tok::Doctype(d)),
                Token::Eof => toks.push(Tok::Eof),
            }
            for t in toks.drain(..) {
                if !matches!(t, Tok::Ws(_) | Tok::Text(_) | Tok::Null(_)) {
                    self.skip_lf = false;
                }
                let eof = matches!(t, Tok::Eof);
                self.dispatch(t);
                if eof {
                    self.done = true;
                }
            }
            if closed_at_once {
                // `<style/>`, `<title/>`: no text follows to end them.
                self.tok.state = State::Data;
            }
            self.tok.allow_cdata = self.adjusted_current().is_some_and(|n| self.doc.element(n).is_some_and(|e| e.ns != Ns::Html));
        }
    }

    /// XML (an `.xht` file): elements nest as written, in their namespace (`xmlns`, a prefix, or the parent's),
    /// without HTML's repairs (implied `tbody`, dropped stray table parts, implied ends).
    fn xml_token(&mut self, t: Token) {
        let parent = self.current().unwrap_or(Document::ROOT);
        match t {
            Token::Chars(s) => {
                if parent != Document::ROOT {
                    self.doc.insert_text(parent, &s, None);
                }
            }
            Token::StartTag(mut tag) => {
                let ns_of = |uri: &str| match uri {
                    "http://www.w3.org/2000/svg" => Some(Ns::Svg),
                    "http://www.w3.org/1998/Math/MathML" => Some(Ns::MathMl),
                    "http://www.w3.org/1999/xhtml" => Some(Ns::Html),
                    _ => None,
                };
                for a in &tag.attrs {
                    if let Some(p) = a.name.strip_prefix("xmlns:") {
                        self.xml_prefixes.push((String::from(p), a.value.clone()));
                    }
                }
                let prefixed = tag.name.split_once(':').and_then(|(p, _)| self.xml_prefixes.iter().rev().find(|(q, _)| q == p)).and_then(|(_, u)| ns_of(u));
                let own = tag.attrs.iter().find(|a| a.name == "xmlns").and_then(|a| ns_of(&a.value));
                tag.name = self.unprefixed(&tag.name);
                let inherited = self.doc.element(parent).map_or(Ns::Html, |e| e.ns);
                // (an `svg` or `math` element without a namespace is still read as one)
                let named = match tag.name.as_str() {
                    "svg" => Some(Ns::Svg),
                    "math" => Some(Ns::MathMl),
                    _ => None,
                };
                let ns = prefixed.or(own).or(named.filter(|_| inherited == Ns::Html)).unwrap_or(inherited);
                if ns == Ns::Svg
                    && let Some((_, fixed)) = SVG_TAGS.iter().find(|(l, _)| *l == tag.name)
                {
                    tag.name = String::from(*fixed);
                }
                let attrs = if ns == Ns::Html {
                    Self::html_attrs(&tag)
                } else {
                    adjust_attrs(&mut tag, ns);
                    foreign_attrs(&tag)
                };
                let el = self.new_element(ns, &tag.name, attrs);
                self.insert_node_at(el, (parent, None));
                self.open.push(el);
                if tag.self_closing || (ns == Ns::Html && VOID.contains(&tag.name.as_str())) {
                    self.open.pop();
                } else if ns == Ns::Html && matches!(tag.name.as_str(), "style" | "script" | "title" | "textarea" | "xmp" | "iframe" | "noembed" | "noframes") {
                    // (character references are decoded: XML has no raw text)
                    self.tok.state = State::RcData;
                }
            }
            Token::EndTag(tag) => {
                let name = self.unprefixed(&tag.name);
                if let Some(i) = self.open.iter().rposition(|&n| self.name_of(n).eq_ignore_ascii_case(&name)) {
                    self.open.truncate(i);
                }
                self.tok.state = State::Data;
            }
            Token::Comment(c) => {
                let c = self.doc.create(NodeData::Comment(c));
                self.doc.insert(parent, c, None);
            }
            Token::Doctype(_) => {}
            Token::Eof => self.done = true,
        }
        self.tok.allow_cdata = true;
    }

    fn error(&mut self) {
        self.errors += 1;
    }

    // ----- the stack and its helpers -----

    fn current(&self) -> Option<NodeId> {
        self.open.last().copied()
    }

    fn adjusted_current(&self) -> Option<NodeId> {
        if self.open.len() == 1 && self.context.is_some() { self.context } else { self.current() }
    }

    fn cur_is(&self, names: &[&str]) -> bool {
        self.current().is_some_and(|c| self.doc.is_html(c, names))
    }

    fn name_of(&self, id: NodeId) -> &str {
        self.doc.element(id).map_or("", |e| e.name.as_str())
    }

    fn is_special(&self, id: NodeId) -> bool {
        match self.doc.element(id) {
            Some(e) => match e.ns {
                Ns::Html => SPECIAL_HTML.contains(&e.name.as_str()),
                Ns::MathMl => matches!(e.name.as_str(), "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
                Ns::Svg => matches!(e.name.as_str(), "foreignObject" | "desc" | "title"),
            },
            None => false,
        }
    }

    fn scope_boundary(&self, id: NodeId, scope: Scope) -> bool {
        let Some(e) = self.doc.element(id) else { return false };
        let n = e.name.as_str();
        match scope {
            Scope::Table => e.ns == Ns::Html && matches!(n, "html" | "table" | "template"),
            _ => {
                let base = match e.ns {
                    Ns::Html => matches!(n, "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "select" | "template"),
                    Ns::MathMl => matches!(n, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
                    Ns::Svg => matches!(n, "foreignObject" | "desc" | "title"),
                };
                base || (scope == Scope::ListItem && e.ns == Ns::Html && matches!(n, "ol" | "ul"))
                    || (scope == Scope::Button && e.ns == Ns::Html && n == "button")
            }
        }
    }

    /// "has an element in scope" for any element matching `pred`.
    fn in_scope_by(&self, pred: impl Fn(NodeId) -> bool, scope: Scope) -> bool {
        for &n in self.open.iter().rev() {
            if pred(n) {
                return true;
            }
            if self.scope_boundary(n, scope) {
                return false;
            }
        }
        false
    }

    fn in_scope(&self, name: &str, scope: Scope) -> bool {
        self.in_scope_by(|n| self.doc.is(n, Ns::Html, name), scope)
    }

    fn pop(&mut self) -> Option<NodeId> {
        self.open.pop()
    }

    /// Pops until an HTML element named one of `names` has been popped.
    fn pop_until(&mut self, names: &[&str]) {
        while let Some(n) = self.pop() {
            if self.doc.is_html(n, names) {
                break;
            }
        }
    }

    fn pop_until_node(&mut self, node: NodeId) {
        while let Some(n) = self.pop() {
            if n == node {
                break;
            }
        }
    }

    fn remove_from_stack(&mut self, node: NodeId) {
        if let Some(i) = self.open.iter().rposition(|&n| n == node) {
            self.open.remove(i);
        }
    }

    fn generate_implied_end(&mut self, except: Option<&str>) {
        while let Some(c) = self.current() {
            let n = self.name_of(c);
            if self.doc.element(c).is_some_and(|e| e.ns == Ns::Html) && IMPLIED_END.contains(&n) && Some(n) != except {
                self.pop();
            } else {
                break;
            }
        }
    }

    fn generate_implied_end_thoroughly(&mut self) {
        while self.cur_is(IMPLIED_END_THOROUGH) {
            self.pop();
        }
    }

    fn close_p(&mut self) {
        self.generate_implied_end(Some("p"));
        if !self.cur_is(&["p"]) {
            self.error();
        }
        self.pop_until(&["p"]);
    }

    fn close_p_if_in_button_scope(&mut self) {
        if self.in_scope("p", Scope::Button) {
            self.close_p();
        }
    }

    fn reset_mode(&mut self) {
        let mut i = self.open.len();
        while i > 0 {
            i -= 1;
            let last = i == 0;
            let node = if last && self.context.is_some() { self.context.unwrap() } else { self.open[i] };
            let Some(e) = self.doc.element(node) else { continue };
            if e.ns == Ns::Html {
                let m = match e.name.as_str() {
                    "td" | "th" if !last => Some(Mode::InCell),
                    "tr" => Some(Mode::InRow),
                    "tbody" | "thead" | "tfoot" => Some(Mode::InTableBody),
                    "caption" => Some(Mode::InCaption),
                    "colgroup" => Some(Mode::InColumnGroup),
                    "table" => Some(Mode::InTable),
                    "template" => Some(*self.templates.last().unwrap_or(&Mode::InTemplate)),
                    "head" if !last => Some(Mode::InHead),
                    "body" => Some(Mode::InBody),
                    "frameset" => Some(Mode::InFrameset),
                    "html" => Some(if self.head.is_none() { Mode::BeforeHead } else { Mode::AfterHead }),
                    _ => None,
                };
                if let Some(m) = m {
                    self.mode = m;
                    return;
                }
            }
            if last {
                self.mode = Mode::InBody;
                return;
            }
        }
        self.mode = Mode::InBody;
    }

    // ----- creating and inserting nodes -----

    fn new_element(&mut self, ns: Ns, name: &str, attrs: Vec<Attribute>) -> NodeId {
        let template = if ns == Ns::Html && name == "template" { Some(self.doc.create(NodeData::Fragment)) } else { None };
        self.doc.create(NodeData::Element(Element { ns, name: String::from(name), attrs, template }))
    }

    fn html_attrs(tag: &Tag) -> Vec<Attribute> {
        tag.attrs.iter().map(|a| Attribute { prefix: None, name: a.name.clone(), value: a.value.clone() }).collect()
    }

    /// The appropriate place for inserting a node: (parent, insert before).
    fn place(&self, override_target: Option<NodeId>) -> (NodeId, Option<NodeId>) {
        let mut target = override_target.or(self.current()).unwrap_or(Document::ROOT);
        let mut before = None;
        if self.foster && self.doc.is_html(target, &["table", "tbody", "tfoot", "thead", "tr"]) {
            let last_template = self.open.iter().rposition(|&n| self.doc.is(n, Ns::Html, "template"));
            let last_table = self.open.iter().rposition(|&n| self.doc.is(n, Ns::Html, "table"));
            match (last_template, last_table) {
                (Some(t), tb) if tb.is_none_or(|tb| t > tb) => target = self.open[t],
                (_, None) => return (self.open[0], None),
                (_, Some(tb)) => {
                    let table = self.open[tb];
                    if let Some(p) = self.doc.parent(table) {
                        target = p;
                        before = Some(table);
                    } else {
                        target = self.open[tb - 1];
                    }
                }
            }
        }
        if let Some(contents) = self.doc.element(target).and_then(|e| e.template) {
            return (contents, None);
        }
        (target, before)
    }

    fn insert_node_at(&mut self, node: NodeId, (parent, before): (NodeId, Option<NodeId>)) {
        // The document takes no second element and no text.
        if parent == Document::ROOT && self.doc.children(parent).iter().any(|&c| self.doc.element(c).is_some()) && self.doc.element(node).is_some() {
            return;
        }
        self.doc.insert(parent, node, before);
    }

    fn insert_element_for(&mut self, ns: Ns, name: &str, attrs: Vec<Attribute>) -> NodeId {
        let place = self.place(None);
        let el = self.new_element(ns, name, attrs);
        self.insert_node_at(el, place);
        self.open.push(el);
        el
    }

    fn insert_html(&mut self, tag: &Tag) -> NodeId {
        let attrs = Self::html_attrs(tag);
        self.insert_element_for(Ns::Html, &tag.name, attrs)
    }

    fn insert_html_named(&mut self, name: &str) -> NodeId {
        self.insert_element_for(Ns::Html, name, Vec::new())
    }

    fn insert_foreign(&mut self, tag: &Tag, ns: Ns) -> NodeId {
        let attrs = foreign_attrs(tag);
        self.insert_element_for(ns, &tag.name, attrs)
    }

    fn insert_chars(&mut self, s: &str) {
        let (parent, before) = self.place(None);
        if parent == Document::ROOT {
            return;
        }
        self.doc.insert_text(parent, s, before);
    }

    fn insert_comment(&mut self, data: String, at: Option<(NodeId, Option<NodeId>)>) {
        let place = at.unwrap_or_else(|| self.place(None));
        let c = self.doc.create(NodeData::Comment(data));
        self.doc.insert(place.0, c, place.1);
    }

    // ----- the list of active formatting elements -----

    fn push_formatting(&mut self, el: NodeId, tag: &Tag) {
        let mut same = Vec::new();
        for (i, e) in self.active.iter().enumerate().rev() {
            match e {
                Entry::Marker => break,
                Entry::Elem(_, t) => {
                    if t.name == tag.name && same_attrs(t, tag) {
                        same.push(i);
                    }
                }
            }
        }
        if same.len() >= 3 {
            self.active.remove(*same.last().unwrap());
        }
        self.active.push(Entry::Elem(el, tag.clone()));
    }

    fn reconstruct_formatting(&mut self) {
        let Some(last) = self.active.last() else { return };
        match last {
            Entry::Marker => return,
            Entry::Elem(n, _) if self.open.contains(n) => return,
            _ => {}
        }
        let mut i = self.active.len() - 1;
        while i > 0 {
            match &self.active[i - 1] {
                Entry::Marker => break,
                Entry::Elem(n, _) if self.open.contains(n) => break,
                _ => i -= 1,
            }
        }
        while i < self.active.len() {
            let Entry::Elem(_, tag) = self.active[i].clone() else { unreachable!() };
            let el = self.insert_html(&tag);
            self.active[i] = Entry::Elem(el, tag);
            i += 1;
        }
    }

    fn clear_to_marker(&mut self) {
        while let Some(e) = self.active.pop() {
            if matches!(e, Entry::Marker) {
                break;
            }
        }
    }

    fn active_index(&self, node: NodeId) -> Option<usize> {
        self.active.iter().position(|e| matches!(e, Entry::Elem(n, _) if *n == node))
    }

    // ----- the dispatcher -----

    fn dispatch(&mut self, t: Tok) {
        let Some(acn) = self.adjusted_current() else { return self.process(t) };
        let Some(e) = self.doc.element(acn) else { return self.process(t) };
        let html = e.ns == Ns::Html;
        let mathml_text = e.ns == Ns::MathMl && matches!(e.name.as_str(), "mi" | "mo" | "mn" | "ms" | "mtext");
        let html_ip = self.is_html_integration_point(acn);
        let in_html = html
            || (mathml_text && matches!(&t, Tok::Start(tag) if tag.name != "mglyph" && tag.name != "malignmark"))
            || (mathml_text && matches!(t, Tok::Ws(_) | Tok::Text(_) | Tok::Null(_)))
            || (e.ns == Ns::MathMl && e.name == "annotation-xml" && matches!(&t, Tok::Start(tag) if tag.name == "svg"))
            || (html_ip && matches!(t, Tok::Start(_) | Tok::Ws(_) | Tok::Text(_) | Tok::Null(_)))
            || matches!(t, Tok::Eof);
        if in_html { self.process(t) } else { self.foreign(t) }
    }

    fn is_html_integration_point(&self, n: NodeId) -> bool {
        let Some(e) = self.doc.element(n) else { return false };
        match e.ns {
            Ns::MathMl => {
                e.name == "annotation-xml"
                    && e.attr("encoding").is_some_and(|v| v.eq_ignore_ascii_case("text/html") || v.eq_ignore_ascii_case("application/xhtml+xml"))
            }
            Ns::Svg => matches!(e.name.as_str(), "foreignObject" | "desc" | "title"),
            Ns::Html => false,
        }
    }

    fn is_mathml_text_ip(&self, n: NodeId) -> bool {
        self.doc.element(n).is_some_and(|e| e.ns == Ns::MathMl && matches!(e.name.as_str(), "mi" | "mo" | "mn" | "ms" | "mtext"))
    }

    fn process(&mut self, t: Tok) {
        match self.mode {
            Mode::Initial => self.initial(t),
            Mode::BeforeHtml => self.before_html(t),
            Mode::BeforeHead => self.before_head(t),
            Mode::InHead => self.in_head(t),
            Mode::InHeadNoscript => self.in_head_noscript(t),
            Mode::AfterHead => self.after_head(t),
            Mode::InBody => self.in_body(t),
            Mode::Text => self.text(t),
            Mode::InTable => self.in_table(t),
            Mode::InTableText => self.in_table_text(t),
            Mode::InCaption => self.in_caption(t),
            Mode::InColumnGroup => self.in_column_group(t),
            Mode::InTableBody => self.in_table_body(t),
            Mode::InRow => self.in_row(t),
            Mode::InCell => self.in_cell(t),
            Mode::InTemplate => self.in_template(t),
            Mode::AfterBody => self.after_body(t),
            Mode::InFrameset => self.in_frameset(t),
            Mode::AfterFrameset => self.after_frameset(t),
            Mode::AfterAfterBody => self.after_after_body(t),
            Mode::AfterAfterFrameset => self.after_after_frameset(t),
        }
    }

    fn reprocess(&mut self, mode: Mode, t: Tok) {
        self.mode = mode;
        self.process(t);
    }

    // ----- the insertion modes -----

    fn initial(&mut self, t: Tok) {
        match t {
            Tok::Ws(_) => {}
            Tok::Comment(c) => self.insert_comment(c, Some((Document::ROOT, None))),
            Tok::Doctype(d) => {
                let name = d.name.clone().unwrap_or_default();
                if name != "html" || d.public_id.is_some() || d.system_id.as_deref().is_some_and(|s| s != "about:legacy-compat") {
                    self.error();
                }
                let n = self.doc.create(NodeData::Doctype {
                    name,
                    public_id: d.public_id.clone().unwrap_or_default(),
                    system_id: d.system_id.clone().unwrap_or_default(),
                });
                self.doc.append(Document::ROOT, n);
                self.doc.quirks = doctype_quirks(&d);
                self.mode = Mode::BeforeHtml;
            }
            t => {
                self.error();
                self.doc.quirks = Quirks::Full;
                self.reprocess(Mode::BeforeHtml, t);
            }
        }
    }

    fn before_html(&mut self, t: Tok) {
        match t {
            Tok::Doctype(_) => self.error(),
            Tok::Comment(c) => self.insert_comment(c, Some((Document::ROOT, None))),
            Tok::Ws(_) => {}
            Tok::Start(tag) if tag.name == "html" => {
                let el = self.new_element(Ns::Html, "html", Self::html_attrs(&tag));
                self.doc.append(Document::ROOT, el);
                self.open.push(el);
                self.mode = Mode::BeforeHead;
            }
            Tok::End(tag) if !matches!(tag.name.as_str(), "head" | "body" | "html" | "br") => self.error(),
            t => {
                let el = self.new_element(Ns::Html, "html", Vec::new());
                self.doc.append(Document::ROOT, el);
                self.open.push(el);
                self.reprocess(Mode::BeforeHead, t);
            }
        }
    }

    fn before_head(&mut self, t: Tok) {
        match t {
            Tok::Ws(_) => {}
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::Start(tag) if tag.name == "head" => {
                self.head = Some(self.insert_html(&tag));
                self.mode = Mode::InHead;
            }
            Tok::End(tag) if !matches!(tag.name.as_str(), "head" | "body" | "html" | "br") => self.error(),
            t => {
                self.head = Some(self.insert_html_named("head"));
                self.reprocess(Mode::InHead, t);
            }
        }
    }

    fn raw_text(&mut self, tag: &Tag, state: State) {
        self.insert_html(tag);
        // XML has no raw text: character references in a style sheet are decoded.
        self.tok.state = if self.xml && state == State::RawText { State::RcData } else { state };
        self.original = self.mode;
        self.mode = Mode::Text;
    }

    fn in_head(&mut self, t: Tok) {
        match t {
            Tok::Ws(s) => self.insert_chars(&s),
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::Start(tag) if matches!(tag.name.as_str(), "base" | "basefont" | "bgsound" | "link" | "meta") => {
                self.insert_html(&tag);
                self.pop();
            }
            Tok::Start(tag) if tag.name == "title" => self.raw_text(&tag, State::RcData),
            Tok::Start(tag) if (tag.name == "noscript" && self.scripting) || matches!(tag.name.as_str(), "noframes" | "style") => {
                self.raw_text(&tag, State::RawText)
            }
            Tok::Start(tag) if tag.name == "noscript" => {
                self.insert_html(&tag);
                self.mode = Mode::InHeadNoscript;
            }
            Tok::Start(tag) if tag.name == "script" => self.raw_text(&tag, State::ScriptData),
            Tok::End(tag) if tag.name == "head" => {
                self.pop();
                self.mode = Mode::AfterHead;
            }
            Tok::Start(tag) if tag.name == "template" => {
                self.active.push(Entry::Marker);
                self.frameset_ok = false;
                self.mode = Mode::InTemplate;
                self.templates.push(Mode::InTemplate);
                self.insert_html(&tag);
            }
            Tok::End(tag) if tag.name == "template" => {
                if !self.open.iter().any(|&n| self.doc.is(n, Ns::Html, "template")) {
                    self.error();
                    return;
                }
                self.generate_implied_end_thoroughly();
                if !self.cur_is(&["template"]) {
                    self.error();
                }
                self.pop_until(&["template"]);
                self.clear_to_marker();
                self.templates.pop();
                self.reset_mode();
            }
            Tok::Start(tag) if tag.name == "head" => self.error(),
            Tok::End(tag) if !matches!(tag.name.as_str(), "body" | "html" | "br") => self.error(),
            t => {
                self.pop();
                self.reprocess(Mode::AfterHead, t);
            }
        }
    }

    fn in_head_noscript(&mut self, t: Tok) {
        match t {
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::End(tag) if tag.name == "noscript" => {
                self.pop();
                self.mode = Mode::InHead;
            }
            Tok::Ws(_) | Tok::Comment(_) => self.in_head(t),
            Tok::Start(ref tag) if matches!(tag.name.as_str(), "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style") => self.in_head(t),
            Tok::Start(tag) if matches!(tag.name.as_str(), "head" | "noscript") => self.error(),
            Tok::End(tag) if tag.name != "br" => self.error(),
            t => {
                self.error();
                self.pop();
                self.reprocess(Mode::InHead, t);
            }
        }
    }

    fn after_head(&mut self, t: Tok) {
        match t {
            Tok::Ws(s) => self.insert_chars(&s),
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::Start(tag) if tag.name == "body" => {
                self.insert_html(&tag);
                self.frameset_ok = false;
                self.mode = Mode::InBody;
            }
            Tok::Start(tag) if tag.name == "frameset" => {
                self.insert_html(&tag);
                self.mode = Mode::InFrameset;
            }
            Tok::Start(ref tag)
                if matches!(tag.name.as_str(), "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title") =>
            {
                self.error();
                let head = self.head.unwrap();
                self.open.push(head);
                self.in_head(t);
                self.remove_from_stack(head);
            }
            Tok::End(ref tag) if tag.name == "template" => self.in_head(t),
            Tok::Start(tag) if tag.name == "head" => self.error(),
            Tok::End(tag) if !matches!(tag.name.as_str(), "body" | "html" | "br") => self.error(),
            t => {
                self.insert_html_named("body");
                self.frameset_ok = true;
                self.reprocess(Mode::InBody, t);
            }
        }
    }

    fn has_template(&self) -> bool {
        self.open.iter().any(|&n| self.doc.is(n, Ns::Html, "template"))
    }

    fn body_end_check(&mut self) {
        if self.open.iter().any(|&n| !self.doc.is_html(n, MAY_STAY_OPEN)) {
            self.error();
        }
    }

    fn in_body(&mut self, t: Tok) {
        match t {
            Tok::Null(_) => self.error(),
            Tok::Ws(s) => {
                self.reconstruct_formatting();
                self.insert_chars(&s);
            }
            Tok::Text(s) => {
                self.reconstruct_formatting();
                self.insert_chars(&s);
                self.frameset_ok = false;
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(tag) => self.in_body_start(tag),
            Tok::End(tag) => self.in_body_end(tag),
            Tok::Eof => {
                if !self.templates.is_empty() {
                    return self.in_template(Tok::Eof);
                }
                self.body_end_check();
            }
        }
    }

    fn add_missing_attrs(&mut self, node: NodeId, tag: &Tag) {
        if let Some(e) = self.doc.element_mut(node) {
            for a in &tag.attrs {
                if !e.attrs.iter().any(|b| b.prefix.is_none() && b.name == a.name) {
                    e.attrs.push(Attribute { prefix: None, name: a.name.clone(), value: a.value.clone() });
                }
            }
        }
    }

    fn in_body_start(&mut self, mut tag: Tag) {
        let name = tag.name.clone();
        match name.as_str() {
            "html" => {
                self.error();
                if !self.has_template() {
                    let html = self.open[0];
                    self.add_missing_attrs(html, &tag);
                }
            }
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => self.in_head(Tok::Start(tag)),
            "body" => {
                self.error();
                if self.open.len() == 1 || !self.doc.is(self.open[1], Ns::Html, "body") || self.has_template() {
                    return;
                }
                self.frameset_ok = false;
                let body = self.open[1];
                self.add_missing_attrs(body, &tag);
            }
            "frameset" => {
                self.error();
                if self.open.len() == 1 || !self.doc.is(self.open[1], Ns::Html, "body") || !self.frameset_ok {
                    return;
                }
                let body = self.open[1];
                self.doc.detach(body);
                self.open.truncate(1);
                self.insert_html(&tag);
                self.mode = Mode::InFrameset;
            }
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure"
            | "footer" | "header" | "hgroup" | "main" | "menu" | "nav" | "ol" | "p" | "search" | "section" | "summary" | "ul" => {
                self.close_p_if_in_button_scope();
                self.insert_html(&tag);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.close_p_if_in_button_scope();
                if self.cur_is(&["h1", "h2", "h3", "h4", "h5", "h6"]) {
                    self.error();
                    self.pop();
                }
                self.insert_html(&tag);
            }
            "pre" | "listing" => {
                self.close_p_if_in_button_scope();
                self.insert_html(&tag);
                self.skip_lf = true;
                self.frameset_ok = false;
            }
            "form" => {
                if self.form.is_some() && !self.has_template() {
                    self.error();
                    return;
                }
                self.close_p_if_in_button_scope();
                let f = self.insert_html(&tag);
                if !self.has_template() {
                    self.form = Some(f);
                }
            }
            "li" | "dd" | "dt" => {
                self.frameset_ok = false;
                let targets: &[&str] = if name == "li" { &["li"] } else { &["dd", "dt"] };
                for i in (0..self.open.len()).rev() {
                    let node = self.open[i];
                    if self.doc.is_html(node, targets) {
                        let n = String::from(self.name_of(node));
                        self.generate_implied_end(Some(&n));
                        if !self.cur_is(&[n.as_str()]) {
                            self.error();
                        }
                        self.pop_until(&[n.as_str()]);
                        break;
                    }
                    if self.is_special(node) && !self.doc.is_html(node, &["address", "div", "p"]) {
                        break;
                    }
                }
                self.close_p_if_in_button_scope();
                self.insert_html(&tag);
            }
            "plaintext" => {
                self.close_p_if_in_button_scope();
                self.insert_html(&tag);
                self.tok.state = State::PlainText;
            }
            "button" => {
                if self.in_scope("button", Scope::Default) {
                    self.error();
                    self.generate_implied_end(None);
                    self.pop_until(&["button"]);
                }
                self.reconstruct_formatting();
                self.insert_html(&tag);
                self.frameset_ok = false;
            }
            "a" => {
                let existing = self.active.iter().rev().take_while(|e| !matches!(e, Entry::Marker)).find_map(|e| match e {
                    Entry::Elem(n, t) if t.name == "a" => Some(*n),
                    _ => None,
                });
                if let Some(a) = existing {
                    self.error();
                    self.adoption_agency("a");
                    if let Some(i) = self.active_index(a) {
                        self.active.remove(i);
                    }
                    self.remove_from_stack(a);
                }
                self.reconstruct_formatting();
                let el = self.insert_html(&tag);
                self.push_formatting(el, &tag);
            }
            "b" | "big" | "code" | "em" | "font" | "i" | "s" | "small" | "strike" | "strong" | "tt" | "u" => {
                self.reconstruct_formatting();
                let el = self.insert_html(&tag);
                self.push_formatting(el, &tag);
            }
            "nobr" => {
                self.reconstruct_formatting();
                if self.in_scope("nobr", Scope::Default) {
                    self.error();
                    self.adoption_agency("nobr");
                    self.reconstruct_formatting();
                }
                let el = self.insert_html(&tag);
                self.push_formatting(el, &tag);
            }
            "applet" | "marquee" | "object" => {
                self.reconstruct_formatting();
                self.insert_html(&tag);
                self.active.push(Entry::Marker);
                self.frameset_ok = false;
            }
            "table" => {
                if self.doc.quirks != Quirks::Full {
                    self.close_p_if_in_button_scope();
                }
                self.insert_html(&tag);
                self.frameset_ok = false;
                self.mode = Mode::InTable;
            }
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" => {
                self.reconstruct_formatting();
                self.insert_html(&tag);
                self.pop();
                self.frameset_ok = false;
            }
            "input" => {
                if self.context.is_some_and(|c| self.doc.is(c, Ns::Html, "select")) {
                    self.error();
                    return;
                }
                if self.in_scope("select", Scope::Default) {
                    self.error();
                    self.pop_until(&["select"]);
                }
                self.reconstruct_formatting();
                self.insert_html(&tag);
                self.pop();
                if !tag.attr("type").is_some_and(|v| v.eq_ignore_ascii_case("hidden")) {
                    self.frameset_ok = false;
                }
            }
            "param" | "source" | "track" => {
                self.insert_html(&tag);
                self.pop();
            }
            "hr" => {
                self.close_p_if_in_button_scope();
                if self.in_scope("select", Scope::Default) {
                    self.generate_implied_end(None);
                    if self.in_scope("option", Scope::Default) || self.in_scope("optgroup", Scope::Default) {
                        self.error();
                    }
                }
                self.insert_html(&tag);
                self.pop();
                self.frameset_ok = false;
            }
            "image" => {
                self.error();
                tag.name = String::from("img");
                self.in_body_start(tag);
            }
            "textarea" => {
                self.insert_html(&tag);
                self.skip_lf = true;
                self.tok.state = State::RcData;
                self.original = self.mode;
                self.frameset_ok = false;
                self.mode = Mode::Text;
            }
            "xmp" => {
                self.close_p_if_in_button_scope();
                self.reconstruct_formatting();
                self.frameset_ok = false;
                self.raw_text(&tag, State::RawText);
            }
            "iframe" => {
                self.frameset_ok = false;
                self.raw_text(&tag, State::RawText);
            }
            "noembed" => self.raw_text(&tag, State::RawText),
            "noscript" if self.scripting => self.raw_text(&tag, State::RawText),
            "select" => {
                if self.context.is_some_and(|c| self.doc.is(c, Ns::Html, "select")) {
                    self.error();
                } else if self.in_scope("select", Scope::Default) {
                    self.error();
                    self.pop_until(&["select"]);
                } else {
                    self.reconstruct_formatting();
                    self.insert_html(&tag);
                    self.frameset_ok = false;
                }
            }
            "option" => {
                if self.in_scope("select", Scope::Default) {
                    self.generate_implied_end(Some("optgroup"));
                    if self.in_scope("option", Scope::Default) {
                        self.error();
                    }
                } else if self.cur_is(&["option"]) {
                    self.pop();
                }
                self.reconstruct_formatting();
                self.insert_html(&tag);
            }
            "optgroup" => {
                if self.in_scope("select", Scope::Default) {
                    self.generate_implied_end(None);
                    if self.in_scope("option", Scope::Default) || self.in_scope("optgroup", Scope::Default) {
                        self.error();
                    }
                } else if self.cur_is(&["option"]) {
                    self.pop();
                }
                self.reconstruct_formatting();
                self.insert_html(&tag);
            }
            "rb" | "rtc" => {
                if self.in_scope("ruby", Scope::Default) {
                    self.generate_implied_end(None);
                    if !self.cur_is(&["ruby"]) {
                        self.error();
                    }
                }
                self.insert_html(&tag);
            }
            "rp" | "rt" => {
                if self.in_scope("ruby", Scope::Default) {
                    self.generate_implied_end(Some("rtc"));
                    if !self.cur_is(&["rtc", "ruby"]) {
                        self.error();
                    }
                }
                self.insert_html(&tag);
            }
            "math" | "svg" => {
                self.reconstruct_formatting();
                let ns = if name == "math" { Ns::MathMl } else { Ns::Svg };
                adjust_attrs(&mut tag, ns);
                self.insert_foreign(&tag, ns);
                if tag.self_closing {
                    self.pop();
                }
            }
            "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => self.error(),
            _ => {
                self.reconstruct_formatting();
                self.insert_html(&tag);
            }
        }
    }

    fn in_body_end(&mut self, tag: Tag) {
        let name = tag.name.clone();
        match name.as_str() {
            "template" => self.in_head(Tok::End(tag)),
            "body" | "html" => {
                if !self.in_scope("body", Scope::Default) {
                    self.error();
                    return;
                }
                self.body_end_check();
                self.mode = Mode::AfterBody;
                if name == "html" {
                    self.process(Tok::End(tag));
                }
            }
            "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption"
            | "figure" | "footer" | "header" | "hgroup" | "listing" | "main" | "menu" | "nav" | "ol" | "pre" | "search" | "section" | "select" | "summary"
            | "ul" => {
                if !self.in_scope(&name, Scope::Default) {
                    self.error();
                    return;
                }
                self.generate_implied_end(None);
                if !self.cur_is(&[name.as_str()]) {
                    self.error();
                }
                self.pop_until(&[name.as_str()]);
            }
            "form" => {
                if !self.has_template() {
                    let node = self.form.take();
                    let Some(node) = node.filter(|&n| self.in_scope_by(|m| m == n, Scope::Default)) else {
                        self.error();
                        return;
                    };
                    self.generate_implied_end(None);
                    if self.current() != Some(node) {
                        self.error();
                    }
                    self.remove_from_stack(node);
                } else {
                    if !self.in_scope("form", Scope::Default) {
                        self.error();
                        return;
                    }
                    self.generate_implied_end(None);
                    if !self.cur_is(&["form"]) {
                        self.error();
                    }
                    self.pop_until(&["form"]);
                }
            }
            "p" => {
                if !self.in_scope("p", Scope::Button) {
                    self.error();
                    self.insert_html_named("p");
                }
                self.close_p();
            }
            "li" => {
                if !self.in_scope("li", Scope::ListItem) {
                    self.error();
                    return;
                }
                self.generate_implied_end(Some("li"));
                if !self.cur_is(&["li"]) {
                    self.error();
                }
                self.pop_until(&["li"]);
            }
            "dd" | "dt" => {
                if !self.in_scope(&name, Scope::Default) {
                    self.error();
                    return;
                }
                self.generate_implied_end(Some(&name));
                if !self.cur_is(&[name.as_str()]) {
                    self.error();
                }
                self.pop_until(&[name.as_str()]);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                const H: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
                if !self.in_scope_by(|n| self.doc.is_html(n, H), Scope::Default) {
                    self.error();
                    return;
                }
                self.generate_implied_end(None);
                if !self.cur_is(&[name.as_str()]) {
                    self.error();
                }
                self.pop_until(H);
            }
            "a" | "b" | "big" | "code" | "em" | "font" | "i" | "nobr" | "s" | "small" | "strike" | "strong" | "tt" | "u" => self.adoption_agency(&name),
            "applet" | "marquee" | "object" => {
                if !self.in_scope(&name, Scope::Default) {
                    self.error();
                    return;
                }
                self.generate_implied_end(None);
                if !self.cur_is(&[name.as_str()]) {
                    self.error();
                }
                self.pop_until(&[name.as_str()]);
                self.clear_to_marker();
            }
            "br" => {
                self.error();
                self.in_body_start(Tag { name: String::from("br"), attrs: Vec::new(), self_closing: false });
            }
            _ => self.any_other_end(&name),
        }
    }

    fn any_other_end(&mut self, name: &str) {
        for i in (0..self.open.len()).rev() {
            let node = self.open[i];
            if self.doc.is(node, Ns::Html, name) {
                self.generate_implied_end(Some(name));
                if self.current() != Some(node) {
                    self.error();
                }
                self.pop_until_node(node);
                return;
            }
            if self.is_special(node) {
                self.error();
                return;
            }
        }
    }

    /// The adoption agency algorithm (misnested formatting elements).
    fn adoption_agency(&mut self, subject: &str) {
        if let Some(c) = self.current() {
            if self.doc.is(c, Ns::Html, subject) && self.active_index(c).is_none() {
                self.pop();
                return;
            }
        }
        for _ in 0..8 {
            // The formatting element: the last one named `subject` after the last marker.
            let mut fe = None;
            for (i, e) in self.active.iter().enumerate().rev() {
                match e {
                    Entry::Marker => break,
                    Entry::Elem(n, t) if t.name == subject => {
                        fe = Some((i, *n));
                        break;
                    }
                    _ => {}
                }
            }
            let Some((fe_list, fe)) = fe else {
                self.any_other_end(subject);
                return;
            };
            let Some(fe_stack) = self.open.iter().position(|&n| n == fe) else {
                self.error();
                self.active.remove(fe_list);
                return;
            };
            if !self.in_scope_by(|n| n == fe, Scope::Default) {
                self.error();
                return;
            }
            if self.current() != Some(fe) {
                self.error();
            }
            let furthest = (fe_stack + 1..self.open.len()).find(|&i| self.is_special(self.open[i]));
            let Some(fb_stack) = furthest else {
                self.pop_until_node(fe);
                self.active.remove(fe_list);
                return;
            };
            let furthest_block = self.open[fb_stack];
            let common = self.open[fe_stack - 1];
            let mut bookmark = fe_list;
            let mut node_index = fb_stack;
            let mut last_node = furthest_block;
            let mut inner = 0;
            loop {
                inner += 1;
                node_index -= 1;
                let node = self.open[node_index];
                if node == fe {
                    break;
                }
                if inner > 3 {
                    if let Some(i) = self.active_index(node) {
                        self.active.remove(i);
                        if i < bookmark {
                            bookmark -= 1;
                        }
                    }
                }
                let Some(list_i) = self.active_index(node) else {
                    self.open.remove(node_index);
                    continue;
                };
                let Entry::Elem(_, tag) = self.active[list_i].clone() else { unreachable!() };
                let el = self.new_element(Ns::Html, &tag.name, Self::html_attrs(&tag));
                self.active[list_i] = Entry::Elem(el, tag);
                self.open[node_index] = el;
                if last_node == furthest_block {
                    bookmark = list_i + 1;
                }
                self.doc.append(el, last_node);
                last_node = el;
            }
            let place = self.place(Some(common));
            self.doc.insert(place.0, last_node, place.1);
            let Entry::Elem(_, fe_tag) = self.active[self.active_index(fe).unwrap()].clone() else { unreachable!() };
            let new_el = self.new_element(Ns::Html, &fe_tag.name, Self::html_attrs(&fe_tag));
            let kids: Vec<NodeId> = self.doc.children(furthest_block).to_vec();
            for k in kids {
                self.doc.append(new_el, k);
            }
            self.doc.append(furthest_block, new_el);
            let fe_list = self.active_index(fe).unwrap();
            self.active.remove(fe_list);
            if fe_list < bookmark {
                bookmark -= 1;
            }
            self.active.insert(bookmark.min(self.active.len()), Entry::Elem(new_el, fe_tag));
            self.remove_from_stack(fe);
            let fb = self.open.iter().position(|&n| n == furthest_block).unwrap();
            self.open.insert(fb + 1, new_el);
        }
    }

    fn text(&mut self, t: Tok) {
        match t {
            Tok::Ws(s) | Tok::Text(s) => self.insert_chars(&s),
            Tok::Null(_) => {}
            Tok::Eof => {
                self.error();
                self.pop();
                let m = self.original;
                self.reprocess(m, Tok::Eof);
            }
            Tok::End(_) => {
                self.pop();
                self.mode = self.original;
            }
            _ => {}
        }
    }

    fn clear_to_table_context(&mut self, names: &[&str]) {
        while let Some(c) = self.current() {
            if self.doc.is_html(c, names) {
                break;
            }
            self.pop();
        }
    }

    fn in_table(&mut self, t: Tok) {
        match t {
            Tok::Ws(_) | Tok::Text(_) | Tok::Null(_) if self.cur_is(&["table", "tbody", "template", "tfoot", "thead", "tr"]) => {
                self.table_chars.clear();
                self.original = self.mode;
                self.reprocess(Mode::InTableText, t);
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(tag) if tag.name == "caption" => {
                self.clear_to_table_context(&["table", "template", "html"]);
                self.active.push(Entry::Marker);
                self.insert_html(&tag);
                self.mode = Mode::InCaption;
            }
            Tok::Start(tag) if tag.name == "colgroup" => {
                self.clear_to_table_context(&["table", "template", "html"]);
                self.insert_html(&tag);
                self.mode = Mode::InColumnGroup;
            }
            Tok::Start(ref tag) if tag.name == "col" => {
                self.clear_to_table_context(&["table", "template", "html"]);
                self.insert_html_named("colgroup");
                self.reprocess(Mode::InColumnGroup, t);
            }
            Tok::Start(tag) if matches!(tag.name.as_str(), "tbody" | "tfoot" | "thead") => {
                self.clear_to_table_context(&["table", "template", "html"]);
                self.insert_html(&tag);
                self.mode = Mode::InTableBody;
            }
            Tok::Start(ref tag) if matches!(tag.name.as_str(), "td" | "th" | "tr") => {
                self.clear_to_table_context(&["table", "template", "html"]);
                self.insert_html_named("tbody");
                self.reprocess(Mode::InTableBody, t);
            }
            Tok::Start(ref tag) if tag.name == "table" => {
                self.error();
                if !self.in_scope("table", Scope::Table) {
                    return;
                }
                self.pop_until(&["table"]);
                self.reset_mode();
                self.process(t);
            }
            Tok::End(tag) if tag.name == "table" => {
                if !self.in_scope("table", Scope::Table) {
                    self.error();
                    return;
                }
                self.pop_until(&["table"]);
                self.reset_mode();
            }
            Tok::End(tag) if matches!(tag.name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") => {
                self.error()
            }
            Tok::Start(ref tag) if matches!(tag.name.as_str(), "style" | "script" | "template") => self.in_head(t),
            Tok::End(ref tag) if tag.name == "template" => self.in_head(t),
            Tok::Start(ref tag) if tag.name == "input" && tag.attr("type").is_some_and(|v| v.eq_ignore_ascii_case("hidden")) => {
                self.error();
                if let Tok::Start(tag) = t {
                    self.insert_html(&tag);
                }
                self.pop();
            }
            Tok::Start(tag) if tag.name == "form" => {
                self.error();
                if self.form.is_some() && !self.has_template() {
                    return;
                }
                let f = self.insert_html(&tag);
                if !self.has_template() {
                    self.form = Some(f);
                }
                self.pop();
            }
            Tok::Eof => self.in_body(t),
            t => {
                self.error();
                self.foster = true;
                self.in_body(t);
                self.foster = false;
            }
        }
    }

    fn in_table_text(&mut self, t: Tok) {
        match t {
            Tok::Null(_) => self.error(),
            Tok::Ws(_) | Tok::Text(_) => self.table_chars.push(t),
            t => {
                let pending = core::mem::take(&mut self.table_chars);
                if pending.iter().any(|p| matches!(p, Tok::Text(_))) {
                    self.error();
                    for p in pending {
                        self.foster = true;
                        self.in_body(p);
                        self.foster = false;
                    }
                } else {
                    for p in pending {
                        if let Tok::Ws(s) = p {
                            self.insert_chars(&s);
                        }
                    }
                }
                let m = self.original;
                self.reprocess(m, t);
            }
        }
    }

    fn in_caption(&mut self, t: Tok) {
        match t {
            Tok::End(ref tag) if tag.name == "caption" || tag.name == "table" => {
                if !self.in_scope("caption", Scope::Table) {
                    self.error();
                    return;
                }
                self.generate_implied_end(None);
                if !self.cur_is(&["caption"]) {
                    self.error();
                }
                self.pop_until(&["caption"]);
                self.clear_to_marker();
                self.mode = Mode::InTable;
                if tag.name == "table" {
                    self.process(t);
                }
            }
            Tok::Start(ref tag) if matches!(tag.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") => {
                if !self.in_scope("caption", Scope::Table) {
                    self.error();
                    return;
                }
                self.generate_implied_end(None);
                if !self.cur_is(&["caption"]) {
                    self.error();
                }
                self.pop_until(&["caption"]);
                self.clear_to_marker();
                self.reprocess(Mode::InTable, t);
            }
            Tok::End(tag) if matches!(tag.name.as_str(), "body" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") => self.error(),
            t => self.in_body(t),
        }
    }

    fn in_column_group(&mut self, t: Tok) {
        match t {
            Tok::Ws(s) => self.insert_chars(&s),
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::Start(tag) if tag.name == "col" => {
                self.insert_html(&tag);
                self.pop();
            }
            Tok::End(tag) if tag.name == "colgroup" => {
                if !self.cur_is(&["colgroup"]) {
                    self.error();
                    return;
                }
                self.pop();
                self.mode = Mode::InTable;
            }
            Tok::End(tag) if tag.name == "col" => self.error(),
            Tok::Start(ref tag) if tag.name == "template" => self.in_head(t),
            Tok::End(ref tag) if tag.name == "template" => self.in_head(t),
            Tok::Eof => self.in_body(t),
            t => {
                if !self.cur_is(&["colgroup"]) {
                    self.error();
                    return;
                }
                self.pop();
                self.reprocess(Mode::InTable, t);
            }
        }
    }

    fn in_table_body(&mut self, t: Tok) {
        const CTX: &[&str] = &["tbody", "tfoot", "thead", "template", "html"];
        match t {
            Tok::Start(tag) if tag.name == "tr" => {
                self.clear_to_table_context(CTX);
                self.insert_html(&tag);
                self.mode = Mode::InRow;
            }
            Tok::Start(ref tag) if tag.name == "th" || tag.name == "td" => {
                self.error();
                self.clear_to_table_context(CTX);
                self.insert_html_named("tr");
                self.reprocess(Mode::InRow, t);
            }
            Tok::End(tag) if matches!(tag.name.as_str(), "tbody" | "tfoot" | "thead") => {
                if !self.in_scope(&tag.name, Scope::Table) {
                    self.error();
                    return;
                }
                self.clear_to_table_context(CTX);
                self.pop();
                self.mode = Mode::InTable;
            }
            Tok::Start(ref tag) if matches!(tag.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead") => self.table_body_exit(t),
            Tok::End(ref tag) if tag.name == "table" => self.table_body_exit(t),
            Tok::End(tag) if matches!(tag.name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr") => self.error(),
            t => self.in_table(t),
        }
    }

    fn table_body_exit(&mut self, t: Tok) {
        if !self.in_scope_by(|n| self.doc.is_html(n, &["tbody", "thead", "tfoot"]), Scope::Table) {
            self.error();
            return;
        }
        self.clear_to_table_context(&["tbody", "tfoot", "thead", "template", "html"]);
        self.pop();
        self.reprocess(Mode::InTable, t);
    }

    fn in_row(&mut self, t: Tok) {
        const CTX: &[&str] = &["tr", "template", "html"];
        match t {
            Tok::Start(tag) if tag.name == "th" || tag.name == "td" => {
                self.clear_to_table_context(CTX);
                self.insert_html(&tag);
                self.mode = Mode::InCell;
                self.active.push(Entry::Marker);
            }
            Tok::End(tag) if tag.name == "tr" => {
                if !self.in_scope("tr", Scope::Table) {
                    self.error();
                    return;
                }
                self.clear_to_table_context(CTX);
                self.pop();
                self.mode = Mode::InTableBody;
            }
            Tok::Start(ref tag) if matches!(tag.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr") => self.row_exit(t),
            Tok::End(ref tag) if tag.name == "table" => self.row_exit(t),
            Tok::End(ref tag) if matches!(tag.name.as_str(), "tbody" | "tfoot" | "thead") => {
                if !self.in_scope(&tag.name, Scope::Table) {
                    self.error();
                    return;
                }
                if !self.in_scope("tr", Scope::Table) {
                    return;
                }
                self.clear_to_table_context(CTX);
                self.pop();
                self.reprocess(Mode::InTableBody, t);
            }
            Tok::End(tag) if matches!(tag.name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th") => self.error(),
            t => self.in_table(t),
        }
    }

    fn row_exit(&mut self, t: Tok) {
        if !self.in_scope("tr", Scope::Table) {
            self.error();
            return;
        }
        self.clear_to_table_context(&["tr", "template", "html"]);
        self.pop();
        self.reprocess(Mode::InTableBody, t);
    }

    fn close_cell(&mut self) {
        self.generate_implied_end(None);
        if !self.cur_is(&["td", "th"]) {
            self.error();
        }
        self.pop_until(&["td", "th"]);
        self.clear_to_marker();
        self.mode = Mode::InRow;
    }

    fn in_cell(&mut self, t: Tok) {
        match t {
            Tok::End(tag) if tag.name == "td" || tag.name == "th" => {
                if !self.in_scope(&tag.name, Scope::Table) {
                    self.error();
                    return;
                }
                self.generate_implied_end(None);
                if !self.cur_is(&[tag.name.as_str()]) {
                    self.error();
                }
                self.pop_until(&[tag.name.as_str()]);
                self.clear_to_marker();
                self.mode = Mode::InRow;
            }
            Tok::Start(ref tag) if matches!(tag.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") => {
                if !self.in_scope_by(|n| self.doc.is_html(n, &["td", "th"]), Scope::Table) {
                    self.error();
                    return;
                }
                self.close_cell();
                self.process(t);
            }
            Tok::End(tag) if matches!(tag.name.as_str(), "body" | "caption" | "col" | "colgroup" | "html") => self.error(),
            Tok::End(ref tag) if matches!(tag.name.as_str(), "table" | "tbody" | "tfoot" | "thead" | "tr") => {
                if !self.in_scope(&tag.name, Scope::Table) {
                    self.error();
                    return;
                }
                self.close_cell();
                self.process(t);
            }
            t => self.in_body(t),
        }
    }

    fn in_template(&mut self, t: Tok) {
        match t {
            Tok::Ws(_) | Tok::Text(_) | Tok::Null(_) | Tok::Comment(_) | Tok::Doctype(_) => self.in_body(t),
            Tok::Start(ref tag)
                if matches!(tag.name.as_str(), "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title") =>
            {
                self.in_head(t)
            }
            Tok::End(ref tag) if tag.name == "template" => self.in_head(t),
            Tok::Start(ref tag) => {
                let m = match tag.name.as_str() {
                    "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => Mode::InTable,
                    "col" => Mode::InColumnGroup,
                    "tr" => Mode::InTableBody,
                    "td" | "th" => Mode::InRow,
                    _ => Mode::InBody,
                };
                self.templates.pop();
                self.templates.push(m);
                self.reprocess(m, t);
            }
            Tok::End(_) => self.error(),
            Tok::Eof => {
                if !self.has_template() {
                    return;
                }
                self.error();
                self.pop_until(&["template"]);
                self.clear_to_marker();
                self.templates.pop();
                self.reset_mode();
                self.process(Tok::Eof);
            }
        }
    }

    fn after_body(&mut self, t: Tok) {
        match t {
            Tok::Ws(_) => self.in_body(t),
            Tok::Comment(c) => {
                let html = self.open[0];
                self.insert_comment(c, Some((html, None)));
            }
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::End(tag) if tag.name == "html" => {
                if self.context.is_some() {
                    self.error();
                    return;
                }
                self.mode = Mode::AfterAfterBody;
            }
            Tok::Eof => {}
            t => {
                self.error();
                self.reprocess(Mode::InBody, t);
            }
        }
    }

    fn in_frameset(&mut self, t: Tok) {
        match t {
            Tok::Ws(s) => self.insert_chars(&s),
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::Start(tag) if tag.name == "frameset" => {
                self.insert_html(&tag);
            }
            Tok::End(tag) if tag.name == "frameset" => {
                if self.open.len() == 1 {
                    self.error();
                    return;
                }
                self.pop();
                if self.context.is_none() && !self.cur_is(&["frameset"]) {
                    self.mode = Mode::AfterFrameset;
                }
            }
            Tok::Start(tag) if tag.name == "frame" => {
                self.insert_html(&tag);
                self.pop();
            }
            Tok::Start(ref tag) if tag.name == "noframes" => self.in_head(t),
            Tok::Eof => {
                if self.open.len() != 1 {
                    self.error();
                }
            }
            Tok::Text(s) => {
                // Whitespace inside a mixed run still counts; the rest is a parse error each.
                let ws: String = s.chars().filter(|&c| is_ws(c)).collect();
                if !ws.is_empty() {
                    self.insert_chars(&ws);
                }
                self.error();
            }
            _ => self.error(),
        }
    }

    fn after_frameset(&mut self, t: Tok) {
        match t {
            Tok::Ws(s) => self.insert_chars(&s),
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::End(tag) if tag.name == "html" => self.mode = Mode::AfterAfterFrameset,
            Tok::Start(ref tag) if tag.name == "noframes" => self.in_head(t),
            Tok::Eof => {}
            _ => self.error(),
        }
    }

    fn after_after_body(&mut self, t: Tok) {
        match t {
            Tok::Comment(c) => self.insert_comment(c, Some((Document::ROOT, None))),
            Tok::Doctype(_) | Tok::Ws(_) => self.in_body(t),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::Eof => {}
            t => {
                self.error();
                self.reprocess(Mode::InBody, t);
            }
        }
    }

    fn after_after_frameset(&mut self, t: Tok) {
        match t {
            Tok::Comment(c) => self.insert_comment(c, Some((Document::ROOT, None))),
            Tok::Doctype(_) | Tok::Ws(_) => self.in_body(t),
            Tok::Start(ref tag) if tag.name == "html" => self.in_body(t),
            Tok::Eof => {}
            Tok::Start(ref tag) if tag.name == "noframes" => self.in_head(t),
            _ => self.error(),
        }
    }

    // ----- foreign content -----

    fn foreign(&mut self, t: Tok) {
        match t {
            Tok::Null(n) => {
                self.error();
                let s: String = core::iter::repeat_n('\u{FFFD}', n).collect();
                self.insert_chars(&s);
            }
            Tok::Ws(s) => self.insert_chars(&s),
            Tok::Text(s) => {
                self.insert_chars(&s);
                self.frameset_ok = false;
            }
            Tok::Comment(c) => self.insert_comment(c, None),
            Tok::Doctype(_) => self.error(),
            Tok::Start(ref tag)
                if matches!(
                    tag.name.as_str(),
                    "b" | "big" | "blockquote" | "body" | "br" | "center" | "code" | "dd" | "div" | "dl" | "dt" | "em" | "embed" | "h1" | "h2" | "h3" | "h4"
                        | "h5" | "h6" | "head" | "hr" | "i" | "img" | "li" | "listing" | "menu" | "meta" | "nobr" | "ol" | "p" | "pre" | "ruby" | "s"
                        | "small" | "span" | "strong" | "strike" | "sub" | "sup" | "table" | "tt" | "u" | "ul" | "var"
                ) || (tag.name == "font" && tag.attrs.iter().any(|a| matches!(a.name.as_str(), "color" | "face" | "size"))) =>
            {
                self.foreign_breakout(t)
            }
            Tok::End(ref tag) if tag.name == "br" || tag.name == "p" => self.foreign_breakout(t),
            Tok::Start(mut tag) => {
                let acn = self.adjusted_current().unwrap();
                let ns = self.doc.element(acn).unwrap().ns;
                if ns == Ns::Svg {
                    if let Some((_, fixed)) = SVG_TAGS.iter().find(|(l, _)| *l == tag.name) {
                        tag.name = String::from(*fixed);
                    }
                }
                adjust_attrs(&mut tag, ns);
                self.insert_foreign(&tag, ns);
                if tag.self_closing {
                    self.pop();
                }
            }
            Tok::End(tag) => {
                let mut i = self.open.len() - 1;
                let lower = |s: &str| s.to_ascii_lowercase();
                if lower(self.name_of(self.open[i])) != tag.name {
                    self.error();
                }
                loop {
                    if i == 0 {
                        return;
                    }
                    let node = self.open[i];
                    if lower(self.name_of(node)) == tag.name {
                        self.pop_until_node(node);
                        return;
                    }
                    i -= 1;
                    if self.doc.element(self.open[i]).is_some_and(|e| e.ns == Ns::Html) {
                        self.process(Tok::End(tag));
                        return;
                    }
                }
            }
            Tok::Eof => self.process(t),
        }
    }

    fn foreign_breakout(&mut self, t: Tok) {
        self.error();
        while let Some(c) = self.current() {
            if self.is_mathml_text_ip(c) || self.is_html_integration_point(c) || self.doc.element(c).is_some_and(|e| e.ns == Ns::Html) {
                break;
            }
            self.pop();
        }
        self.process(t);
    }
}

fn same_attrs(a: &Tag, b: &Tag) -> bool {
    a.attrs.len() == b.attrs.len() && a.attrs.iter().all(|x| b.attrs.iter().any(|y| y.name == x.name && y.value == x.value))
}

/// The case fixes of MathML / SVG attribute names.
fn adjust_attrs(tag: &mut Tag, ns: Ns) {
    for a in tag.attrs.iter_mut() {
        match ns {
            Ns::MathMl if a.name == "definitionurl" => a.name = String::from("definitionURL"),
            Ns::Svg => {
                if let Some((_, fixed)) = SVG_ATTRS.iter().find(|(l, _)| *l == a.name) {
                    a.name = String::from(*fixed);
                }
            }
            _ => {}
        }
    }
}

/// The attributes of a foreign element, with the namespaced ones (xlink:, xml:, xmlns) split into prefix + name.
fn foreign_attrs(tag: &Tag) -> Vec<Attribute> {
    tag.attrs
        .iter()
        .map(|a| {
            let (prefix, name) = match a.name.as_str() {
                "xlink:actuate" | "xlink:arcrole" | "xlink:href" | "xlink:role" | "xlink:show" | "xlink:title" | "xlink:type" => (Some("xlink"), &a.name[6..]),
                "xml:lang" | "xml:space" => (Some("xml"), &a.name[4..]),
                "xmlns" => (Some("xmlns"), "xmlns"),
                "xmlns:xlink" => (Some("xmlns"), "xlink"),
                n => (None, n),
            };
            Attribute { prefix, name: String::from(name), value: a.value.clone() }
        })
        .collect()
}
