//! Selectors, written from Selectors Level 3 and the parts of Level 4 static pages use:
//! type / universal / `#id` / `.class` / `[attr op value i]`, the four combinators, the structural pseudo-classes,
//! `:not()` / `:is()` / `:where()` / `:matches()` with selector lists, `:nth-child(An+B of S)`, `:lang()`,
//! links and the user-action states (hover / focus / active come from the caller), and the pseudo-elements.
//! An unknown pseudo-class or anything else invalid makes the whole selector list invalid (Selectors 4 §3.2).

use super::parser::{Cv, parse_component_values};
use super::tokenizer::Token;
use crate::dom::{Document, NodeData, NodeId, Ns, Quirks};
use alloc::{boxed::Box, string::String, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combinator {
    Descendant,
    Child,
    NextSibling,
    SubsequentSibling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrOp {
    Exists,
    Equals,
    Includes,
    DashMatch,
    Prefix,
    Suffix,
    Substring,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PseudoElement {
    Before,
    After,
    FirstLine,
    FirstLetter,
    Marker,
    Placeholder,
    Selection,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pseudo {
    Root,
    Empty,
    FirstChild,
    LastChild,
    OnlyChild,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    /// a, b, of-type, from the end, optional `of S` list.
    Nth(i32, i32, bool, bool, Option<Box<SelectorList>>),
    Link,
    Visited,
    AnyLink,
    Hover,
    Active,
    Focus,
    FocusWithin,
    FocusVisible,
    Target,
    Checked,
    Disabled,
    Enabled,
    Required,
    Optional,
    ReadOnly,
    ReadWrite,
    PlaceholderShown,
    Defined,
    Lang(Vec<String>),
    Not(Box<SelectorList>),
    /// :is() / :matches() / :any(); the flag is :where() (no specificity).
    Is(Box<SelectorList>, bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Simple {
    /// A type selector, lower-cased (HTML elements match it case-insensitively).
    Type(String),
    Id(String),
    Class(String),
    Attr { name: String, op: AttrOp, value: String, case_i: bool },
    Pseudo(Pseudo),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Compound {
    pub simple: Vec<Simple>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    /// Compounds left to right; `combinators[i]` joins `compounds[i]` and `compounds[i + 1]`.
    pub compounds: Vec<Compound>,
    pub combinators: Vec<Combinator>,
    pub pseudo_element: Option<PseudoElement>,
    /// Specificity packed as a << 20 | b << 10 | c.
    pub specificity: u32,
    /// Hashes of the ids, classes and type names some ancestor must have (see `AncestorFilter`).
    pub ancestor_hashes: Vec<u32>,
}

// ---------------------------------------------------------------- the ancestor filter

/// FNV-1a over a kind byte and the name.
pub fn feature_hash(kind: u8, name: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in core::iter::once(kind).chain(name.bytes()) {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// A counting Bloom filter of the ids, classes and tag names of the current element's ancestors:
/// when a selector needs an ancestor feature the filter has never seen, the selector cannot match.
pub struct AncestorFilter {
    counts: Vec<u8>,
}

const FILTER_BITS: u32 = 12;

impl Default for AncestorFilter {
    fn default() -> Self {
        AncestorFilter { counts: alloc::vec![0; 1 << FILTER_BITS] }
    }
}

impl AncestorFilter {
    fn slots(h: u32) -> [usize; 2] {
        let m = (1 << FILTER_BITS) - 1;
        [(h & m) as usize, ((h >> FILTER_BITS) & m) as usize]
    }
    fn add_hash(&mut self, h: u32, up: bool) {
        for i in Self::slots(h) {
            let c = &mut self.counts[i];
            *c = if up { c.saturating_add(1) } else if *c == 255 { 255 } else { c.saturating_sub(1) };
        }
    }
    pub fn might_have(&self, h: u32) -> bool {
        Self::slots(h).iter().all(|&i| self.counts[i] > 0)
    }
    /// Adds (or with `up` false removes) an element's features.
    pub fn element(&mut self, doc: &Document, id: NodeId, up: bool) {
        let Some(e) = doc.element(id) else { return };
        self.add_hash(feature_hash(b't', &e.name.to_ascii_lowercase()), up);
        if let Some(i) = e.attr("id") {
            self.add_hash(feature_hash(b'#', i), up);
        }
        if let Some(c) = e.attr("class") {
            for k in c.split_ascii_whitespace() {
                self.add_hash(feature_hash(b'.', k), up);
            }
        }
    }
}

fn ancestor_hashes(compounds: &[Compound], combinators: &[Combinator]) -> Vec<u32> {
    let mut out = Vec::new();
    for i in (0..combinators.len()).rev() {
        if !matches!(combinators[i], Combinator::Child | Combinator::Descendant) {
            break;
        }
        for s in &compounds[i].simple {
            match s {
                Simple::Id(x) => out.push(feature_hash(b'#', x)),
                Simple::Class(x) => out.push(feature_hash(b'.', x)),
                Simple::Type(x) => out.push(feature_hash(b't', x)),
                _ => {}
            }
        }
    }
    out
}

pub type SelectorList = Vec<Selector>;

// ---------------------------------------------------------------- An+B (CSS Syntax 3 §6.2)

fn is_signless_int(c: &Cv) -> Option<i32> {
    match c {
        Cv::Token(Token::Number(n)) if n.int && !n.repr.starts_with(['+', '-']) => Some(n.value as i32),
        _ => None,
    }
}

/// Parses `An+B` from component values (whitespace around allowed); returns (A, B).
pub fn parse_anb(cvs: &[Cv]) -> Option<(i32, i32)> {
    let mut v: &[Cv] = cvs;
    while v.first().is_some_and(Cv::is_ws) {
        v = &v[1..];
    }
    while v.last().is_some_and(Cv::is_ws) {
        v = &v[..v.len() - 1];
    }
    let first = v.first()?;
    let (a, rest, tail): (i32, String, &[Cv]) = match first {
        Cv::Token(Token::Ident(s)) if v.len() == 1 && s.eq_ignore_ascii_case("odd") => return Some((2, 1)),
        Cv::Token(Token::Ident(s)) if v.len() == 1 && s.eq_ignore_ascii_case("even") => return Some((2, 0)),
        Cv::Token(Token::Number(n)) if n.int && v.len() == 1 => return Some((0, n.value as i32)),
        Cv::Token(Token::Dimension(n, u)) if n.int => (n.value as i32, u.to_ascii_lowercase(), &v[1..]),
        Cv::Token(Token::Delim('+')) => match v.get(1) {
            Some(Cv::Token(Token::Ident(s))) if !s.starts_with('-') => (1, s.to_ascii_lowercase(), &v[2..]),
            _ => return None,
        },
        Cv::Token(Token::Ident(s)) => match s.strip_prefix('-') {
            Some(r) => (-1, r.to_ascii_lowercase(), &v[1..]),
            None => (1, s.to_ascii_lowercase(), &v[1..]),
        },
        _ => return None,
    };
    let tail: Vec<&Cv> = tail.iter().filter(|c| !c.is_ws()).collect();
    match rest.as_str() {
        "n" => match tail.as_slice() {
            [] => Some((a, 0)),
            [Cv::Token(Token::Number(n))] if n.int && n.repr.starts_with(['+', '-']) => Some((a, n.value as i32)),
            [Cv::Token(Token::Delim(s @ ('+' | '-'))), b] => {
                let b = is_signless_int(b)?;
                Some((a, if *s == '-' { -b } else { b }))
            }
            _ => None,
        },
        "n-" => match tail.as_slice() {
            [b] => Some((a, -is_signless_int(b)?)),
            _ => None,
        },
        r => {
            let d = r.strip_prefix("n-")?;
            if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) || !tail.is_empty() {
                return None;
            }
            Some((a, -d.parse::<i32>().ok()?))
        }
    }
}

// ---------------------------------------------------------------- parsing

struct Sp<'a> {
    v: &'a [Cv],
    i: usize,
}

impl<'a> Sp<'a> {
    fn peek(&self) -> Option<&'a Cv> {
        self.v.get(self.i)
    }
    fn tok(&self) -> Option<&'a Token> {
        match self.peek() {
            Some(Cv::Token(t)) => Some(t),
            _ => None,
        }
    }
    fn skip_ws(&mut self) -> bool {
        let s = self.i;
        while self.peek().is_some_and(Cv::is_ws) {
            self.i += 1;
        }
        self.i > s
    }
}

/// Parses a selector list from text (a rule's prelude, or `querySelector`'s argument).
pub fn parse_list_str(s: &str) -> Option<SelectorList> {
    parse_list(&parse_component_values(s))
}

/// Parses a comma-separated selector list; None when any part is invalid.
pub fn parse_list(cvs: &[Cv]) -> Option<SelectorList> {
    parse_list_with(cvs, false)
}

fn parse_list_with(cvs: &[Cv], inner: bool) -> Option<SelectorList> {
    let mut out = Vec::new();
    for part in cvs.split(|c| matches!(c, Cv::Token(Token::Comma))) {
        out.push(parse_complex(part, inner)?);
    }
    Some(out)
}

/// Like `parse_list_with`, but drops the invalid parts (the "forgiving" list of :is() / :where()).
fn parse_forgiving(cvs: &[Cv]) -> SelectorList {
    cvs.split(|c| matches!(c, Cv::Token(Token::Comma))).filter_map(|p| parse_complex(p, true)).collect()
}

fn parse_complex(cvs: &[Cv], inner: bool) -> Option<Selector> {
    let mut p = Sp { v: cvs, i: 0 };
    p.skip_ws();
    let mut compounds = Vec::new();
    let mut combinators = Vec::new();
    let mut pseudo_element = None;
    loop {
        let (c, pe) = parse_compound(&mut p, inner)?;
        compounds.push(c);
        if pe.is_some() {
            pseudo_element = pe;
            p.skip_ws();
            if p.peek().is_some() {
                return None;
            }
            break;
        }
        let ws = p.skip_ws();
        let comb = match p.tok() {
            None => break,
            Some(Token::Delim('>')) => Combinator::Child,
            Some(Token::Delim('+')) => Combinator::NextSibling,
            Some(Token::Delim('~')) => Combinator::SubsequentSibling,
            _ if ws => Combinator::Descendant,
            _ => return None,
        };
        if comb != Combinator::Descendant {
            p.i += 1;
            p.skip_ws();
        }
        combinators.push(comb);
    }
    let hashes = ancestor_hashes(&compounds, &combinators);
    let mut sel = Selector { compounds, combinators, pseudo_element, specificity: 0, ancestor_hashes: hashes };
    sel.specificity = specificity(&sel);
    Some(sel)
}

fn ident_lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

fn parse_compound(p: &mut Sp, inner: bool) -> Option<(Compound, Option<PseudoElement>)> {
    let mut c = Compound::default();
    // Optional namespace prefix (`*|` or `|`) and type / universal selector.
    let start = p.i;
    let name = match p.tok() {
        Some(Token::Ident(n)) => {
            p.i += 1;
            Some(Some(ident_lower(n)))
        }
        Some(Token::Delim('*')) => {
            p.i += 1;
            Some(None)
        }
        _ => None,
    };
    let name = if matches!(p.tok(), Some(Token::Delim('|'))) && !matches!(p.v.get(p.i + 1), Some(Cv::Token(Token::Delim('=')))) {
        // ns|type: only `*|` (any namespace) and `|` (no namespace) are understood.
        match name {
            Some(None) | None => {}
            Some(Some(_)) => return None,
        }
        p.i += 1;
        match p.tok() {
            Some(Token::Ident(n)) => {
                p.i += 1;
                Some(Some(ident_lower(n)))
            }
            Some(Token::Delim('*')) => {
                p.i += 1;
                Some(None)
            }
            _ => return None,
        }
    } else {
        name
    };
    if let Some(Some(n)) = name {
        c.simple.push(Simple::Type(n));
    }
    let mut pe = None;
    loop {
        match p.peek() {
            Some(Cv::Token(Token::Hash(h, true))) => {
                c.simple.push(Simple::Id(h.clone()));
                p.i += 1;
            }
            Some(Cv::Token(Token::Delim('.'))) => match p.v.get(p.i + 1) {
                Some(Cv::Token(Token::Ident(n))) => {
                    c.simple.push(Simple::Class(n.clone()));
                    p.i += 2;
                }
                _ => return None,
            },
            Some(Cv::Block('[', inside)) => {
                c.simple.push(parse_attr(inside)?);
                p.i += 1;
            }
            Some(Cv::Token(Token::Colon)) => {
                p.i += 1;
                if matches!(p.tok(), Some(Token::Colon)) {
                    p.i += 1;
                    pe = Some(parse_pseudo_element(p.peek()?)?);
                    p.i += 1;
                    break;
                }
                let cv = p.peek()?;
                p.i += 1;
                // The legacy pseudo-elements also work with one colon.
                if let Cv::Token(Token::Ident(n)) = cv {
                    let n = ident_lower(n);
                    if matches!(n.as_str(), "before" | "after" | "first-line" | "first-letter") {
                        pe = parse_pseudo_element(cv);
                        break;
                    }
                }
                c.simple.push(Simple::Pseudo(parse_pseudo(cv, inner)?));
            }
            _ => break,
        }
    }
    if p.i == start {
        return None;
    }
    Some((c, pe))
}

fn parse_pseudo_element(cv: &Cv) -> Option<PseudoElement> {
    let Cv::Token(Token::Ident(n)) = cv else { return None };
    Some(match ident_lower(n).as_str() {
        "before" => PseudoElement::Before,
        "after" => PseudoElement::After,
        "first-line" => PseudoElement::FirstLine,
        "first-letter" => PseudoElement::FirstLetter,
        "marker" => PseudoElement::Marker,
        "placeholder" => PseudoElement::Placeholder,
        "selection" => PseudoElement::Selection,
        _ => return None,
    })
}

fn parse_attr(inside: &[Cv]) -> Option<Simple> {
    let v: Vec<&Cv> = inside.iter().filter(|c| !c.is_ws()).collect();
    let mut i = 0;
    // Optional namespace prefix: `*|name` or `|name`.
    if matches!(v.first(), Some(Cv::Token(Token::Delim('*')))) && matches!(v.get(1), Some(Cv::Token(Token::Delim('|')))) {
        i = 2;
    } else if matches!(v.first(), Some(Cv::Token(Token::Delim('|')))) {
        i = 1;
    }
    let name = ident_lower(v.get(i)?.ident()?);
    i += 1;
    if i == v.len() {
        return Some(Simple::Attr { name, op: AttrOp::Exists, value: String::new(), case_i: false });
    }
    let op = match v.get(i)? {
        Cv::Token(Token::Delim('=')) => AttrOp::Equals,
        Cv::Token(Token::IncludeMatch) => AttrOp::Includes,
        Cv::Token(Token::DashMatch) => AttrOp::DashMatch,
        Cv::Token(Token::PrefixMatch) => AttrOp::Prefix,
        Cv::Token(Token::SuffixMatch) => AttrOp::Suffix,
        Cv::Token(Token::SubstringMatch) => AttrOp::Substring,
        _ => return None,
    };
    i += 1;
    let value = match v.get(i)? {
        Cv::Token(Token::Ident(s) | Token::Str(s)) => s.clone(),
        _ => return None,
    };
    i += 1;
    let case_i = match v.get(i) {
        None => false,
        Some(Cv::Token(Token::Ident(f))) if f.eq_ignore_ascii_case("i") => true,
        Some(Cv::Token(Token::Ident(f))) if f.eq_ignore_ascii_case("s") => false,
        _ => return None,
    };
    if v.len() > i + 1 {
        return None;
    }
    Some(Simple::Attr { name, op, value, case_i })
}

fn parse_pseudo(cv: &Cv, inner: bool) -> Option<Pseudo> {
    let _ = inner;
    match cv {
        Cv::Token(Token::Ident(n)) => Some(match ident_lower(n).as_str() {
            "root" => Pseudo::Root,
            "empty" => Pseudo::Empty,
            "first-child" => Pseudo::FirstChild,
            "last-child" => Pseudo::LastChild,
            "only-child" => Pseudo::OnlyChild,
            "first-of-type" => Pseudo::FirstOfType,
            "last-of-type" => Pseudo::LastOfType,
            "only-of-type" => Pseudo::OnlyOfType,
            "link" => Pseudo::Link,
            "visited" => Pseudo::Visited,
            "any-link" => Pseudo::AnyLink,
            "hover" => Pseudo::Hover,
            "active" => Pseudo::Active,
            "focus" => Pseudo::Focus,
            "focus-within" => Pseudo::FocusWithin,
            "focus-visible" => Pseudo::FocusVisible,
            "target" => Pseudo::Target,
            "checked" => Pseudo::Checked,
            "disabled" => Pseudo::Disabled,
            "enabled" => Pseudo::Enabled,
            "required" => Pseudo::Required,
            "optional" => Pseudo::Optional,
            "read-only" => Pseudo::ReadOnly,
            "read-write" => Pseudo::ReadWrite,
            "placeholder-shown" => Pseudo::PlaceholderShown,
            "defined" => Pseudo::Defined,
            _ => return None,
        }),
        Cv::Function(n, args) => {
            let n = ident_lower(n);
            match n.as_str() {
                "not" => Some(Pseudo::Not(Box::new(parse_list_with(args, true)?))),
                "is" | "matches" | "any" => Some(Pseudo::Is(Box::new(parse_forgiving(args)), false)),
                "where" => Some(Pseudo::Is(Box::new(parse_forgiving(args)), true)),
                "lang" => {
                    let mut langs = Vec::new();
                    for part in args.split(|c| matches!(c, Cv::Token(Token::Comma))) {
                        let mut it = part.iter().filter(|c| !c.is_ws());
                        match (it.next()?, it.next()) {
                            (Cv::Token(Token::Ident(s) | Token::Str(s)), None) => langs.push(ident_lower(s)),
                            _ => return None,
                        }
                    }
                    Some(Pseudo::Lang(langs))
                }
                "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                    let of_type = n.ends_with("of-type");
                    let last = n.contains("last");
                    // `An+B of S` (only for the -child forms).
                    let of_at = args.iter().position(|c| c.ident().is_some_and(|s| s.eq_ignore_ascii_case("of")));
                    let (anb, list) = match of_at {
                        Some(k) if !of_type => (&args[..k], Some(Box::new(parse_list_with(&args[k + 1..], true)?))),
                        _ => (&args[..], None),
                    };
                    let (a, b) = parse_anb(anb)?;
                    Some(Pseudo::Nth(a, b, of_type, last, list))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn list_specificity(l: &SelectorList) -> u32 {
    l.iter().map(|s| s.specificity).max().unwrap_or(0)
}

fn specificity(s: &Selector) -> u32 {
    let mut sp = 0u32;
    for c in &s.compounds {
        for x in &c.simple {
            sp += match x {
                Simple::Id(_) => 1 << 20,
                Simple::Class(_) | Simple::Attr { .. } => 1 << 10,
                Simple::Type(_) => 1,
                Simple::Pseudo(Pseudo::Not(l)) | Simple::Pseudo(Pseudo::Is(l, false)) => list_specificity(l),
                Simple::Pseudo(Pseudo::Is(_, true)) => 0,
                Simple::Pseudo(Pseudo::Nth(_, _, _, _, Some(l))) => (1 << 10) + list_specificity(l),
                Simple::Pseudo(_) => 1 << 10,
            };
        }
    }
    if s.pseudo_element.is_some() {
        sp += 1;
    }
    sp
}

// ---------------------------------------------------------------- matching

/// What the matcher needs beyond the document: the dynamic states.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    pub hover: Option<NodeId>,
    pub active: Option<NodeId>,
    pub focus: Option<NodeId>,
    pub target: Option<NodeId>,
}

/// HTML attributes whose values selectors compare ASCII-case-insensitively (HTML standard, "Selectors" in Rendering).
const CASE_I_ATTRS: &[&str] = &[
    "accept", "accept-charset", "align", "alink", "axis", "bgcolor", "charset", "checked", "clear", "codetype", "color",
    "compact", "declare", "defer", "dir", "direction", "disabled", "enctype", "face", "frame", "hreflang", "http-equiv",
    "lang", "language", "link", "media", "method", "multiple", "nohref", "noresize", "noshade", "nowrap", "readonly", "rel",
    "rev", "rules", "scope", "scrolling", "selected", "shape", "target", "text", "type", "valign", "valuetype", "vlink",
];

fn element_siblings(doc: &Document, id: NodeId) -> (&[NodeId], usize) {
    match doc.parent(id) {
        Some(p) => {
            let kids = doc.children(p);
            (kids, kids.iter().position(|&k| k == id).unwrap_or(0))
        }
        None => (&[], 0),
    }
}

fn is_elem(doc: &Document, id: NodeId) -> bool {
    matches!(doc.nodes[id].data, NodeData::Element(_))
}

fn prev_element(doc: &Document, id: NodeId) -> Option<NodeId> {
    let (kids, at) = element_siblings(doc, id);
    kids[..at].iter().rev().copied().find(|&k| is_elem(doc, k))
}

fn parent_element(doc: &Document, id: NodeId) -> Option<NodeId> {
    doc.parent(id).filter(|&p| is_elem(doc, p))
}

fn eq_i(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn attr_value<'d>(doc: &'d Document, id: NodeId, name: &str) -> Option<&'d str> {
    let e = doc.element(id)?;
    // HTML attribute names are lower-cased by the parser, and so is `name`.
    if e.ns == Ns::Html {
        return e.attrs.iter().find(|a| a.prefix.is_none() && a.name == name).map(|a| a.value.as_str());
    }
    e.attrs.iter().find(|a| a.name == name || eq_i(&a.name, name)).map(|a| a.value.as_str())
}

fn is_link(doc: &Document, id: NodeId) -> bool {
    doc.is_html(id, &["a", "area", "link"]) && attr_value(doc, id, "href").is_some()
}

fn is_disableable(doc: &Document, id: NodeId) -> bool {
    doc.is_html(id, &["button", "input", "select", "textarea", "optgroup", "option", "fieldset"])
}

fn is_disabled(doc: &Document, id: NodeId) -> bool {
    if !is_disableable(doc, id) {
        return false;
    }
    if attr_value(doc, id, "disabled").is_some() {
        return true;
    }
    // Inside a disabled fieldset (but not in its first legend).
    let mut child = id;
    let mut cur = parent_element(doc, id);
    while let Some(p) = cur {
        if doc.is_html(p, &["fieldset"]) && attr_value(doc, p, "disabled").is_some() {
            let first_legend = doc.children(p).iter().copied().find(|&k| doc.is_html(k, &["legend"]));
            if first_legend != Some(child) {
                return true;
            }
        }
        child = p;
        cur = parent_element(doc, p);
    }
    false
}

fn is_text_field(doc: &Document, id: NodeId) -> bool {
    if doc.is_html(id, &["textarea"]) {
        return true;
    }
    if !doc.is_html(id, &["input"]) {
        return false;
    }
    let t = attr_value(doc, id, "type").unwrap_or("text").to_ascii_lowercase();
    matches!(t.as_str(), "text" | "search" | "url" | "tel" | "email" | "password" | "date" | "month" | "week" | "time" | "datetime-local" | "number" | "")
}

fn lang_of(doc: &Document, id: NodeId) -> Option<&str> {
    let mut cur = Some(id);
    while let Some(n) = cur {
        if let Some(l) = attr_value(doc, n, "lang") {
            return Some(l);
        }
        cur = doc.parent(n);
    }
    None
}

fn nth_matches(a: i32, b: i32, pos: i32) -> bool {
    // pos is 1-based: is there n >= 0 with a*n + b == pos?
    if a == 0 {
        return pos == b;
    }
    let d = pos - b;
    d % a == 0 && d / a >= 0
}

fn same_type(doc: &Document, x: NodeId, y: NodeId) -> bool {
    match (doc.element(x), doc.element(y)) {
        (Some(p), Some(q)) => p.ns == q.ns && p.name == q.name,
        _ => false,
    }
}

fn matches_simple(doc: &Document, id: NodeId, s: &Simple, cx: &Context) -> bool {
    let Some(e) = doc.element(id) else { return false };
    let quirks = doc.quirks == Quirks::Full;
    match s {
        Simple::Type(n) => {
            if e.ns == Ns::Html {
                // The parser lower-cases HTML element names; the selector is lower-cased too.
                e.name == *n
            } else {
                e.name == *n || eq_i(&e.name, n)
            }
        }
        Simple::Id(want) => attr_value(doc, id, "id").is_some_and(|v| if quirks { eq_i(v, want) } else { v == want }),
        Simple::Class(want) => attr_value(doc, id, "class").is_some_and(|v| {
            v.split_ascii_whitespace().any(|c| if quirks { eq_i(c, want) } else { c == want })
        }),
        Simple::Attr { name, op, value, case_i } => {
            let Some(v) = attr_value(doc, id, name) else { return false };
            let ci = *case_i || (e.ns == Ns::Html && CASE_I_ATTRS.contains(&name.as_str()));
            let eq = |a: &str, b: &str| if ci { eq_i(a, b) } else { a == b };
            let (vl, wl);
            let (v2, w2): (&str, &str) = if ci {
                vl = v.to_ascii_lowercase();
                wl = value.to_ascii_lowercase();
                (&vl, &wl)
            } else {
                (v, value)
            };
            match op {
                AttrOp::Exists => true,
                AttrOp::Equals => eq(v, value),
                AttrOp::Includes => !value.is_empty() && !value.contains([' ', '\t', '\n', '\r', '\x0C']) && v.split_ascii_whitespace().any(|w| eq(w, value)),
                AttrOp::DashMatch => eq(v, value) || (v2.len() > w2.len() && v2.starts_with(w2) && v2.as_bytes()[w2.len()] == b'-'),
                AttrOp::Prefix => !value.is_empty() && v2.starts_with(w2),
                AttrOp::Suffix => !value.is_empty() && v2.ends_with(w2),
                AttrOp::Substring => !value.is_empty() && v2.contains(w2),
            }
        }
        Simple::Pseudo(p) => matches_pseudo(doc, id, p, cx),
    }
}

fn matches_pseudo(doc: &Document, id: NodeId, p: &Pseudo, cx: &Context) -> bool {
    match p {
        Pseudo::Root => doc.parent(id).is_some_and(|p| matches!(doc.nodes[p].data, NodeData::Document)),
        Pseudo::Empty => doc.children(id).iter().all(|&k| match &doc.nodes[k].data {
            NodeData::Element(_) => false,
            NodeData::Text(t) => t.is_empty(),
            _ => true,
        }),
        Pseudo::FirstChild => matches_pseudo(doc, id, &Pseudo::Nth(0, 1, false, false, None), cx),
        Pseudo::LastChild => matches_pseudo(doc, id, &Pseudo::Nth(0, 1, false, true, None), cx),
        Pseudo::OnlyChild => matches_pseudo(doc, id, &Pseudo::FirstChild, cx) && matches_pseudo(doc, id, &Pseudo::LastChild, cx),
        Pseudo::FirstOfType => matches_pseudo(doc, id, &Pseudo::Nth(0, 1, true, false, None), cx),
        Pseudo::LastOfType => matches_pseudo(doc, id, &Pseudo::Nth(0, 1, true, true, None), cx),
        Pseudo::OnlyOfType => matches_pseudo(doc, id, &Pseudo::FirstOfType, cx) && matches_pseudo(doc, id, &Pseudo::LastOfType, cx),
        Pseudo::Nth(a, b, of_type, last, of) => {
            if parent_element(doc, id).is_none() && doc.parent(id).is_none() {
                return false;
            }
            if let Some(l) = of
                && !matches_list(doc, id, l, cx)
            {
                return false;
            }
            let (kids, at) = element_siblings(doc, id);
            let counts = |k: &NodeId| {
                is_elem(doc, *k)
                    && (!*of_type || same_type(doc, *k, id))
                    && of.as_ref().is_none_or(|l| matches_list(doc, *k, l, cx))
            };
            let pos = if *last { kids[at + 1..].iter().filter(|k| counts(k)).count() } else { kids[..at].iter().filter(|k| counts(k)).count() };
            nth_matches(*a, *b, pos as i32 + 1)
        }
        Pseudo::Link | Pseudo::AnyLink => is_link(doc, id),
        Pseudo::Visited => false,
        Pseudo::Hover => is_self_or_ancestor(doc, id, cx.hover),
        Pseudo::Active => is_self_or_ancestor(doc, id, cx.active),
        Pseudo::Focus | Pseudo::FocusVisible => cx.focus == Some(id),
        Pseudo::FocusWithin => is_self_or_ancestor(doc, id, cx.focus),
        Pseudo::Target => cx.target == Some(id),
        Pseudo::Checked => {
            (doc.is_html(id, &["input"])
                && attr_value(doc, id, "type").is_some_and(|t| eq_i(t, "checkbox") || eq_i(t, "radio"))
                && attr_value(doc, id, "checked").is_some())
                || (doc.is_html(id, &["option"]) && attr_value(doc, id, "selected").is_some())
        }
        Pseudo::Disabled => is_disabled(doc, id),
        Pseudo::Enabled => is_disableable(doc, id) && !is_disabled(doc, id),
        Pseudo::Required => doc.is_html(id, &["input", "select", "textarea"]) && attr_value(doc, id, "required").is_some(),
        Pseudo::Optional => doc.is_html(id, &["input", "select", "textarea"]) && attr_value(doc, id, "required").is_none(),
        Pseudo::ReadWrite => is_text_field(doc, id) && attr_value(doc, id, "readonly").is_none() && !is_disabled(doc, id),
        Pseudo::ReadOnly => !matches_pseudo(doc, id, &Pseudo::ReadWrite, cx),
        Pseudo::PlaceholderShown => {
            is_text_field(doc, id)
                && attr_value(doc, id, "placeholder").is_some()
                && if doc.is_html(id, &["textarea"]) { doc.text_content(id).is_empty() } else { attr_value(doc, id, "value").is_none_or(str::is_empty) }
        }
        Pseudo::Defined => true,
        Pseudo::Lang(langs) => lang_of(doc, id).is_some_and(|l| {
            let l = l.to_ascii_lowercase();
            langs.iter().any(|w| l == *w || (l.starts_with(w.as_str()) && l.as_bytes().get(w.len()) == Some(&b'-')))
        }),
        Pseudo::Not(l) => !matches_list(doc, id, l, cx),
        Pseudo::Is(l, _) => matches_list(doc, id, l, cx),
    }
}

fn is_self_or_ancestor(doc: &Document, id: NodeId, of: Option<NodeId>) -> bool {
    let mut cur = of;
    while let Some(n) = cur {
        if n == id {
            return true;
        }
        cur = doc.parent(n);
    }
    false
}

fn matches_compound(doc: &Document, id: NodeId, c: &Compound, cx: &Context) -> bool {
    c.simple.iter().all(|s| matches_simple(doc, id, s, cx))
}

/// Matches compounds[..=k] ending at `id`, walking the combinators right to left.
fn matches_from(doc: &Document, id: NodeId, sel: &Selector, k: usize, cx: &Context) -> bool {
    if !matches_compound(doc, id, &sel.compounds[k], cx) {
        return false;
    }
    if k == 0 {
        return true;
    }
    match sel.combinators[k - 1] {
        Combinator::Child => parent_element(doc, id).is_some_and(|p| matches_from(doc, p, sel, k - 1, cx)),
        Combinator::Descendant => {
            let mut cur = parent_element(doc, id);
            while let Some(p) = cur {
                if matches_from(doc, p, sel, k - 1, cx) {
                    return true;
                }
                cur = parent_element(doc, p);
            }
            false
        }
        Combinator::NextSibling => prev_element(doc, id).is_some_and(|p| matches_from(doc, p, sel, k - 1, cx)),
        Combinator::SubsequentSibling => {
            let mut cur = prev_element(doc, id);
            while let Some(p) = cur {
                if matches_from(doc, p, sel, k - 1, cx) {
                    return true;
                }
                cur = prev_element(doc, p);
            }
            false
        }
    }
}

/// True when the element matches the selector (its pseudo-element ignored: the caller handles those).
pub fn matches(doc: &Document, id: NodeId, sel: &Selector, cx: &Context) -> bool {
    is_elem(doc, id) && matches_from(doc, id, sel, sel.compounds.len() - 1, cx)
}

/// The same, first asking the ancestor filter (which must hold exactly the element's ancestors).
pub fn matches_filtered(doc: &Document, id: NodeId, sel: &Selector, cx: &Context, f: &AncestorFilter) -> bool {
    if sel.ancestor_hashes.iter().any(|&h| !f.might_have(h)) {
        return false;
    }
    matches(doc, id, sel, cx)
}

pub fn matches_list(doc: &Document, id: NodeId, list: &SelectorList, cx: &Context) -> bool {
    list.iter().any(|s| s.pseudo_element.is_none() && matches(doc, id, s, cx))
}

/// All elements matching the list, in document order (`querySelectorAll` below `root`).
pub fn select_all(doc: &Document, root: NodeId, list: &SelectorList) -> Vec<NodeId> {
    let cx = Context::default();
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = doc.children(root).iter().rev().copied().collect();
    while let Some(n) = stack.pop() {
        if matches_list(doc, n, list, &cx) {
            out.push(n);
        }
        stack.extend(doc.children(n).iter().rev());
    }
    out
}
