//! Selectors for `querySelector`, `matches`, `closest` and the rules of sheets, after "Selectors Level 4", "CSS Syntax
//! Level 3", "CSS Scoping" and "CSS Shadow Parts"; how they are written back is in "CSSOM", 6.7.2 ("serialize a selector").
//! Works on any [`Pagina`] through the trait.

use crate::tree::*;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// A selector list: those that can match, and the whole as it is written back.
#[derive(Debug)]
pub struct List(Vec<Complex>, String);

/// Compounds from left to right, each with the combinator that stands before it; then the pseudo-element, if any.
#[derive(Debug)]
pub(crate) struct Complex {
    parts: Vec<(Comb, Vec<Simple>)>,
    tail: Vec<Pseudo>,
}

/// A pseudo-element and what is asked about it.
#[derive(Debug)]
pub(crate) struct Pseudo {
    /// Canonical, with its arguments: `::before`, `::picker(select)`.
    pub text: String,
    /// `::slotted(…)`: the element itself.
    pub slotted: Option<List>,
    /// `::part(…)`
    pub parts: Option<Vec<String>>,
    pub after: Vec<Simple>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Comb {
    Descendant,
    Child,
    Next,
    Later,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ns {
    Any,
    None,
    Uri(String),
}

/// What `@namespace` has declared: the default one, and the names.
#[derive(Debug, Default, Clone)]
pub struct Namespaces {
    pub default: Option<String>,
    pub named: Vec<(String, String)>,
    /// Of a page in HTML: names of elements and attributes are written back in small letters.
    pub small: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum AttrOp {
    Exists,
    Equals,
    Includes,
    Dash,
    Prefix,
    Suffix,
    Contains,
}

/// Names with a dash that belong to SVG and MathML: never custom elements.
const RESERVED: [&str; 8] = ["annotation-xml", "color-profile", "font-face", "font-face-src", "font-face-uri", "font-face-format", "font-face-name", "missing-glyph"];

#[derive(Debug)]
pub(crate) enum Simple {
    Universal(Ns),
    Type(Ns, String),
    Id(String),
    Class(String),
    /// `.card-*`: the part that stands before the star (Selectors 5, "class prefix").
    ClassPrefix(String),
    Attr { ns: Ns, name: String, op: AttrOp, value: String, case: Option<bool> },
    Root,
    Empty,
    Scope,
    /// The element `:has()` is asked about.
    Anchor,
    Nth { a: i32, b: i32, of: Option<Box<List>>, last: bool, same_type: bool },
    Only { same_type: bool },
    Not(Box<List>),
    /// `true`: it weighs nothing (`:where()`).
    Is(Box<List>, bool),
    Has(Box<List>),
    Host(Option<Box<List>>),
    HostContext(Box<List>),
    Lang(Vec<String>),
    /// `:dir(rtl)` (`true`), `:dir(ltr)`.
    Dir(bool),
    Target,
    Link,
    Checked,
    Enabled,
    Disabled,
    ReadWrite(bool),
    Required(bool),
    PlaceholderShown,
    Defined,
    Focus,
    FocusVisible,
    FocusWithin,
    Hover,
    Active,
    /// One of the words of `Pagina::marks`.
    Mark(String),
    /// `:open`
    Open,
    /// `:heading`, `:heading(1, 2)`
    Heading(Vec<i32>),
    Indeterminate,
    Default,
    HasSlotted,
    /// Valid, but never true here.
    Never,
}

/// Pseudo-classes that are known and never true here: they depend on what this engine does not have.
const QUIET: &[&str] = &[
    "visited", "autofill", "-webkit-autofill", "-webkit-drag", "buffering", "stalled", "current", "past", "future", "window-inactive", "active-view-transition", "xr-overlay",
    "target-current", "target-before", "target-after", "interest-source", "interest-target",
];
/// After a scrollbar's parts.
const OF_SCROLLBARS: &[&str] = &["horizontal", "vertical", "decrement", "increment", "start", "end", "double-button", "single-button", "no-button", "corner-present", "window-inactive", "enabled", "disabled"];
const PSEUDO_ELEMENTS: &[&str] = &[
    "before", "after", "first-line", "first-letter", "selection", "placeholder", "marker", "backdrop", "cue", "file-selector-button", "target-text", "spelling-error", "grammar-error", "search-text",
    "details-content", "view-transition", "picker-icon", "checkmark", "scroll-marker", "scroll-marker-group", "column",
];
/// Boxes that hold others, or pieces that are elements in truth: other pseudo-elements may follow.
const HOLDERS: &[&str] = &["before", "after", "details-content", "file-selector-button", "picker", "column", "part", "slotted", "checkmark", "picker-icon"];
/// Not asked about what is not a place in the tree that the page sees.
const STRUCTURAL: &[&str] = &[
    "root", "empty", "scope", "first-child", "last-child", "only-child", "first-of-type", "last-of-type", "only-of-type", "nth-child", "nth-last-child", "nth-of-type", "nth-last-of-type", "has", "host",
    "host-context", "has-slotted", "heading",
];
/// What the user does with it.
const BY_USER: &[&str] = &["hover", "active", "focus", "focus-visible", "focus-within"];
/// HTML attributes whose values are compared without case (HTML, "Case-sensitivity of selectors").
const CASELESS: &[&str] = &[
    "accept", "accept-charset", "align", "alink", "axis", "bgcolor", "charset", "checked", "clear", "codetype", "color", "compact", "declare", "defer",
    "dir", "direction", "disabled", "enctype", "face", "frame", "hreflang", "http-equiv", "lang", "language", "link", "media", "method", "multiple",
    "nohref", "noresize", "noshade", "nowrap", "readonly", "rel", "rev", "rules", "scope", "scrolling", "selected", "shape", "target", "text", "type",
    "valign", "valuetype", "vlink",
];

type Res<T> = Result<T, ()>;
const MAX_DEPTH: u32 = 32;

/// After which kind of pseudo-element we are: what may be asked depends on it.
#[derive(Clone, Copy, PartialEq)]
enum After {
    Element,
    /// `::part()` and the like: an element in truth, only its place in the tree is hidden.
    Part,
    Slotted,
    Scrollbar,
    Transition,
    /// `::view-transition` itself.
    TransitionRoot,
    /// What is made up by the style.
    Made,
}

struct Parser<'a> {
    s: Vec<char>,
    i: usize,
    depth: u32,
    in_has: bool,
    /// One compound only, also inside `:is()` (`:host()`, `::slotted()`).
    single: bool,
    /// Pseudo-elements may stand here.
    ends: bool,
    after: After,
    /// Nothing wrong is forgiven (`CSS.supports("selector(…)")`).
    strict: bool,
    spaces: &'a Namespaces,
}

/// Parses a selector list; `Err` = a "SyntaxError" DOMException.
#[allow(clippy::result_unit_err)]
pub fn parse(text: &str) -> Result<List, ()> {
    read(text, &Namespaces::default(), false, false)
}

/// As [`parse`], with the namespaces of a sheet; `nested` = in another style rule (it may begin with a combinator); `strict` =
/// also what `:is()` forgives is wrong.
#[allow(clippy::result_unit_err)]
pub fn read(text: &str, spaces: &Namespaces, nested: bool, strict: bool) -> Result<List, ()> {
    let s = text.replace("\r\n", "\n").chars().map(|c| if c == '\0' { '\u{fffd}' } else { c }).collect();
    let mut p = Parser { s, i: 0, depth: 0, in_has: false, single: false, ends: true, after: After::Element, strict, spaces };
    let l = p.list(if nested { Lead::Nested } else { Lead::No }, false, false)?;
    // (`CSS.supports` asks about one selector, whole.)
    if p.i < p.s.len() || (strict && l.0.len() != 1) { Err(()) } else { Ok(l) }
}

/// May a selector begin with a combinator?
#[derive(Clone, Copy, PartialEq)]
enum Lead {
    No,
    /// In `:has()`.
    Has,
    /// In a nested rule.
    Nested,
}

fn name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c as u32 >= 0x80
}
fn name_char(c: char) -> bool {
    name_start(c) || c.is_ascii_digit() || c == '-'
}

/// CSSOM 2.1, "serialize an identifier".
pub(crate) fn ident_text(t: &str) -> String {
    let mut out = String::new();
    let only = t == "-";
    let dash = t.starts_with('-');
    for (i, c) in t.chars().enumerate() {
        match c {
            '\0' => out.push('\u{fffd}'),
            '\u{1}'..='\u{1f}' | '\u{7f}' => out.push_str(&format!("\\{:x} ", c as u32)),
            '0'..='9' if i == 0 || (i == 1 && dash) => out.push_str(&format!("\\{:x} ", c as u32)),
            '-' if only => out.push_str("\\-"),
            c if name_char(c) => out.push(c),
            c => {
                out.push('\\');
                out.push(c);
            }
        }
    }
    out
}
/// "serialize a string"
pub(crate) fn string_text(t: &str) -> String {
    let mut out = String::from("\"");
    for c in t.chars() {
        match c {
            '\0' => out.push('\u{fffd}'),
            '\u{1}'..='\u{1f}' | '\u{7f}' => out.push_str(&format!("\\{:x} ", c as u32)),
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn place_text(a: i32, b: i32) -> String {
    let n = match a {
        0 => return format!("{b}"),
        1 => "n".to_string(),
        -1 => "-n".to_string(),
        a => format!("{a}n"),
    };
    if b == 0 { n } else { format!("{n}{b:+}") }
}

impl Parser<'_> {
    fn peek(&self, k: usize) -> Option<char> {
        self.s.get(self.i + k).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek(0) == Some(c);
        self.i += ok as usize;
        ok
    }
    fn comments(&mut self) {
        while self.peek(0) == Some('/') && self.peek(1) == Some('*') {
            self.i += 2;
            while self.i < self.s.len() && !(self.peek(0) == Some('*') && self.peek(1) == Some('/')) {
                self.i += 1;
            }
            self.i = (self.i + 2).min(self.s.len());
        }
    }
    fn ws(&mut self) -> bool {
        let start = self.i;
        loop {
            let at = self.i;
            self.comments();
            while self.peek(0).is_some_and(is_ascii_ws) {
                self.i += 1;
            }
            if self.i == at {
                return self.i > start && self.s[start..self.i].iter().any(|c| is_ascii_ws(*c));
            }
        }
    }
    fn escape_at(&self, k: usize) -> bool {
        self.peek(k) == Some('\\') && self.peek(k + 1) != Some('\n') && self.i + k < self.s.len()
    }
    fn ident_ahead(&self) -> bool {
        match self.peek(0) {
            Some('-') => matches!(self.peek(1), Some('-')) || self.peek(1).is_some_and(name_start) || self.escape_at(1),
            Some(c) if name_start(c) => true,
            Some('\\') => self.escape_at(0),
            _ => false,
        }
    }
    fn escape(&mut self) -> char {
        // After the backslash.
        self.i += 1;
        let Some(c) = self.peek(0) else { return '\u{fffd}' };
        if !c.is_ascii_hexdigit() {
            self.i += 1;
            return c;
        }
        let mut n = 0u32;
        let mut k = 0;
        while k < 6 {
            match self.peek(0).and_then(|c| c.to_digit(16)) {
                Some(d) => n = n * 16 + d,
                None => break,
            }
            self.i += 1;
            k += 1;
        }
        if self.peek(0).is_some_and(is_ascii_ws) {
            self.i += 1;
        }
        if n == 0 { '\u{fffd}' } else { char::from_u32(n).unwrap_or('\u{fffd}') }
    }
    fn name(&mut self) -> String {
        let mut out = String::new();
        loop {
            match self.peek(0) {
                Some(c) if name_char(c) => {
                    out.push(c);
                    self.i += 1;
                }
                Some('\\') if self.escape_at(0) => out.push(self.escape()),
                _ => return out,
            }
        }
    }
    fn ident(&mut self) -> Res<String> {
        if self.ident_ahead() { Ok(self.name()) } else { Err(()) }
    }
    fn string(&mut self) -> Res<String> {
        let q = self.peek(0).ok_or(())?;
        self.i += 1;
        let mut out = String::new();
        loop {
            match self.peek(0) {
                // A string may end with the text.
                None => return Ok(out),
                Some(c) if c == q => {
                    self.i += 1;
                    return Ok(out);
                }
                Some('\n') => return Err(()),
                Some('\\') => match self.peek(1) {
                    Some('\n') => self.i += 2,
                    None => self.i += 1,
                    _ => out.push(self.escape()),
                },
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }
    /// End of a function's arguments: ')' or the end of the text.
    fn close(&mut self) -> Res<()> {
        self.ws();
        if self.eat(')') || self.i >= self.s.len() { Ok(()) } else { Err(()) }
    }

    /// `inner` = an argument of `:is()` and the like: the default namespace says nothing about what it is about.
    fn list(&mut self, lead: Lead, forgiving: bool, inner: bool) -> Res<List> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(());
        }
        let (mut out, mut text) = (Vec::new(), String::new());
        loop {
            self.ws();
            let (start, state) = (self.i, (self.depth, self.in_has, self.single, self.ends, self.after));
            match self.complex(lead, inner) {
                Ok((c, t)) if self.i >= self.s.len() || matches!(self.peek(0), Some(',' | ')')) => {
                    out.push(c);
                    text.push_str(&t);
                }
                _ if forgiving && !self.strict => {
                    self.i = start;
                    (self.depth, self.in_has, self.single, self.ends, self.after) = state;
                    self.skip_argument()?;
                    let bad: String = self.s[start..self.i].iter().collect();
                    text.push_str(bad.trim());
                }
                _ => return Err(()),
            }
            self.ws();
            if !self.eat(',') {
                break;
            }
            text.push_str(", ");
        }
        self.depth -= 1;
        Ok(List(out, text))
    }

    /// Jumps over one invalid argument of `:is()` / `:where()`; what cannot be an argument at all is an error.
    fn skip_argument(&mut self) -> Res<()> {
        let mut open = Vec::new();
        while let Some(c) = self.peek(0) {
            match c {
                ')' | ',' if open.is_empty() => return Ok(()),
                '(' => open.push(')'),
                '[' => open.push(']'),
                '{' => open.push('}'),
                ')' | ']' | '}' => {
                    if open.pop() != Some(c) {
                        return Err(());
                    }
                }
                '\\' => self.i += 1,
                '"' | '\'' => {
                    self.string()?;
                    continue;
                }
                _ => {}
            }
            self.i += 1;
        }
        self.i = self.i.min(self.s.len());
        Ok(())
    }

    fn combinator(&mut self) -> Option<Comb> {
        let c = match self.peek(0)? {
            '>' => Comb::Child,
            '+' => Comb::Next,
            '~' => Comb::Later,
            _ => return None,
        };
        self.i += 1;
        self.ws();
        Some(c)
    }

    fn complex(&mut self, lead: Lead, inner: bool) -> Res<(Complex, String)> {
        let mut parts: Vec<(Comb, Vec<Simple>)> = Vec::new();
        let mut text = String::new();
        let mut comb = Comb::Descendant;
        let joined = |c: Comb| match c {
            Comb::Descendant => " ",
            Comb::Child => " > ",
            Comb::Next => " + ",
            Comb::Later => " ~ ",
        };
        if lead != Lead::No {
            let c = self.combinator();
            if let Some(c) = c {
                text.push_str(joined(c).trim_start());
            }
            if lead == Lead::Has || c.is_some() {
                parts.push((Comb::Descendant, alloc::vec![if lead == Lead::Has { Simple::Anchor } else { Simple::Scope }]));
                comb = c.unwrap_or(Comb::Descendant);
            }
        }
        // (A compound that has no type but stands in a sheet with a default namespace.)
        let mut implied = None;
        loop {
            let (simples, tail, t, typed) = self.compound()?;
            if let Some(at) = implied.take() {
                self.in_default(&mut parts, at);
            }
            if !typed {
                implied = Some(parts.len());
            }
            let ended = !tail.is_empty();
            parts.push((comb, simples));
            text.push_str(&t);
            let space = self.ws();
            comb = match self.combinator() {
                Some(c) => c,
                None if space && !matches!(self.peek(0), None | Some(',' | ')')) => Comb::Descendant,
                None => {
                    if let Some(at) = implied.filter(|_| !inner) {
                        self.in_default(&mut parts, at);
                    }
                    return Ok((Complex { parts, tail }, text));
                }
            };
            if ended || self.single {
                return Err(());
            }
            text.push_str(joined(comb));
        }
    }
    fn in_default(&self, parts: &mut [(Comb, Vec<Simple>)], at: usize) {
        if let (Some(d), Some(p)) = (&self.spaces.default, parts.get_mut(at))
            && !p.1.iter().all(|s| matches!(s, Simple::Host(_) | Simple::HostContext(_)))
        {
            p.1.insert(0, Simple::Universal(Ns::Uri(d.clone())));
        }
    }

    /// (what it asks, its pseudo-elements, as text, does it say a type)
    #[allow(clippy::type_complexity)]
    fn compound(&mut self) -> Res<(Vec<Simple>, Vec<Pseudo>, String, bool)> {
        let (mut out, mut tail, mut text) = (Vec::new(), Vec::<Pseudo>::new(), String::new());
        let (before, ends) = (self.after, self.ends);
        let mut typed = false;
        // (`*|*` is said only where it stands alone.)
        let mut every = None;
        if before == After::Element && let Some((t, w)) = self.type_selector()? {
            typed = true;
            if matches!(&t, Simple::Universal(_)) && matches!(w.as_str(), "*" | "*|*") && (w == "*" || self.spaces.default.is_none()) { every = Some(w) } else { text = w }
            out.push(t);
        }
        loop {
            self.comments();
            let plain = self.after == After::Element;
            let (s, t) = match self.peek(0) {
                Some('#') if plain => {
                    self.i += 1;
                    let n = self.ident()?;
                    let t = format!("#{}", ident_text(&n));
                    (Simple::Id(n), t)
                }
                Some('.') if plain => {
                    self.i += 1;
                    let n = self.ident()?;
                    let t = format!(".{}", ident_text(&n));
                    if n.ends_with('-') && self.eat('*') {
                        (Simple::ClassPrefix(n), t + "*")
                    } else {
                        (Simple::Class(n), t)
                    }
                }
                Some('[') if plain => self.attribute()?,
                Some('&') if plain => {
                    self.i += 1;
                    (Simple::Scope, "&".to_string())
                }
                Some(':') => {
                    self.i += 1;
                    let old = ["before", "after", "first-line", "first-letter"].into_iter().find(|w| {
                        let k = w.len();
                        self.s.len() >= self.i + k && self.s[self.i..self.i + k].iter().zip(w.chars()).all(|(a, b)| a.to_ascii_lowercase() == b) && !self.peek(k).is_some_and(|c| name_char(c) || c == '(' || c == '\\')
                    });
                    if old.is_some() || self.eat(':') {
                        if !self.ends || self.in_has {
                            return Err(());
                        }
                        let p = self.pseudo_element()?;
                        text.push_str(&p.text);
                        tail.push(p);
                        continue;
                    }
                    self.pseudo_class()?
                }
                _ => break,
            };
            text.push_str(&t);
            match tail.last_mut() {
                Some(p) => p.after.push(s),
                None => out.push(s),
            }
        }
        if let Some(w) = every
            && text.is_empty()
        {
            text = if w == "*|*" || w == "*" { "*".into() } else { w };
        }
        (self.after, self.ends) = (before, ends);
        if text.is_empty() { Err(()) } else { Ok((out, tail, text, typed)) }
    }

    fn name_text(&self, name: &str) -> String {
        if self.spaces.small { ident_text(&name.to_ascii_lowercase()) } else { ident_text(name) }
    }
    fn space(&self, name: &str) -> Res<Ns> {
        self.spaces.named.iter().rev().find(|x| x.0 == name).map(|x| if x.1.is_empty() { Ns::None } else { Ns::Uri(x.1.clone()) }).ok_or(())
    }
    /// `*`, `name`, `*|name`, `|name`, `ns|name`, and how it is written back.
    fn type_selector(&mut self) -> Res<Option<(Simple, String)>> {
        let bar = |p: &Self| p.peek(0) == Some('|') && p.peek(1) != Some('=') && p.peek(1) != Some('|');
        let plain = |p: &Self| match &p.spaces.default {
            Some(d) if d.is_empty() => Ns::None,
            Some(d) => Ns::Uri(d.clone()),
            None => Ns::Any,
        };
        let (ns, text) = if bar(self) {
            self.i += 1;
            (Ns::None, "|".to_string())
        } else if self.peek(0) == Some('*') {
            self.i += 1;
            if !bar(self) {
                return Ok(Some((Simple::Universal(plain(self)), "*".into())));
            }
            self.i += 1;
            if self.peek(0) != Some('*') && self.spaces.default.is_none() { (Ns::Any, String::new()) } else { (Ns::Any, "*|".into()) }
        } else if self.ident_ahead() {
            let n = self.name();
            if !bar(self) {
                let t = self.name_text(&n);
                return Ok(Some((Simple::Type(plain(self), n), t)));
            }
            self.i += 1;
            (self.space(&n)?, format!("{}|", ident_text(&n)))
        } else {
            return Ok(None);
        };
        if self.eat('*') {
            return Ok(Some((Simple::Universal(ns), format!("{text}*"))));
        }
        let n = self.ident()?;
        let t = format!("{text}{}", self.name_text(&n));
        Ok(Some((Simple::Type(ns, n), t)))
    }

    fn attribute(&mut self) -> Res<(Simple, String)> {
        self.i += 1;
        self.ws();
        let (mut ns, mut text) = (Ns::None, String::from("["));
        if self.peek(0) == Some('*') {
            self.i += 1;
            if !self.eat('|') {
                return Err(());
            }
            ns = Ns::Any;
            text.push_str("*|");
        } else if self.peek(0) == Some('|') {
            self.i += 1;
        }
        let mut name = self.ident()?;
        if self.peek(0) == Some('|') && self.peek(1) != Some('=') {
            if text.len() > 1 {
                return Err(());
            }
            self.i += 1;
            ns = self.space(&name)?;
            text.push_str(&format!("{}|", ident_text(&name)));
            name = self.ident()?;
        }
        text.push_str(&self.name_text(&name));
        self.ws();
        if self.eat(']') || (self.i >= self.s.len() && !self.strict) {
            return Ok((Simple::Attr { ns, name, op: AttrOp::Exists, value: String::new(), case: None }, text + "]"));
        }
        let op = match self.peek(0) {
            Some('=') => AttrOp::Equals,
            Some('~') => AttrOp::Includes,
            Some('|') => AttrOp::Dash,
            Some('^') => AttrOp::Prefix,
            Some('$') => AttrOp::Suffix,
            Some('*') => AttrOp::Contains,
            _ => return Err(()),
        };
        if op != AttrOp::Equals {
            text.extend(self.peek(0));
            self.i += 1;
        }
        if !self.eat('=') {
            return Err(());
        }
        self.ws();
        let value = if matches!(self.peek(0), Some('"' | '\'')) { self.string()? } else { self.ident()? };
        text.push('=');
        text.push_str(&string_text(&value));
        self.ws();
        let mut case = None;
        if self.ident_ahead() {
            case = match self.name().as_str() {
                "i" | "I" => Some(false),
                "s" | "S" => Some(true),
                _ => return Err(()),
            };
            text.push_str(if case == Some(true) { " s" } else { " i" });
            self.ws();
        }
        if self.eat(']') || (self.i >= self.s.len() && !self.strict) { Ok((Simple::Attr { ns, name, op, value, case }, text + "]")) } else { Err(()) }
    }

    /// After `::` (or the `:` of one of the four old ones).
    fn pseudo_element(&mut self) -> Res<Pseudo> {
        let n = self.ident()?.to_ascii_lowercase();
        let first = self.after == After::Element;
        let call = self.eat('(');
        let mut p = Pseudo { text: format!("::{}", ident_text(&n)), slotted: None, parts: None, after: Vec::new() };
        let mut arg = None;
        if call {
            self.ws();
            match n.as_str() {
                "part" if first => {
                    let mut names = Vec::new();
                    while self.ident_ahead() {
                        names.push(self.name());
                        self.ws();
                    }
                    if names.is_empty() {
                        return Err(());
                    }
                    arg = Some(names.iter().map(|x| ident_text(x)).collect::<Vec<_>>().join(" "));
                    p.parts = Some(names);
                }
                "slotted" if first => {
                    let l = self.one()?;
                    arg = Some(l.1.clone());
                    p.slotted = Some(l);
                }
                "cue" if first => arg = Some(self.one()?.1),
                "highlight" => arg = Some(ident_text(&self.ident()?)),
                "picker" => {
                    let w = self.ident()?.to_ascii_lowercase();
                    if w != "select" {
                        return Err(());
                    }
                    arg = Some(w);
                }
                "scroll-button" => {
                    let w = if self.eat('*') { "*".to_string() } else { self.ident()?.to_ascii_lowercase() };
                    if !["*", "left", "right", "up", "down", "block-start", "block-end", "inline-start", "inline-end", "prev", "next"].contains(&w.as_str()) {
                        return Err(());
                    }
                    arg = Some(w);
                }
                "view-transition-group" | "view-transition-image-pair" | "view-transition-old" | "view-transition-new" | "view-transition-group-children" if first => {
                    // `*` or a name, then classes.
                    let mut t = if self.eat('*') { "*".to_string() } else if self.ident_ahead() { ident_text(&self.name()) } else { String::new() };
                    if matches!(t.to_ascii_lowercase().as_str(), "default" | "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule") {
                        return Err(());
                    }
                    while self.eat('.') {
                        t.push_str(&format!(".{}", ident_text(&self.ident()?)));
                    }
                    if t.is_empty() {
                        return Err(());
                    }
                    arg = Some(t);
                }
                _ => return Err(()),
            }
            self.close()?;
        } else if !PSEUDO_ELEMENTS.contains(&n.as_str()) && !n.strip_prefix("-webkit-").is_some_and(|r| !r.is_empty()) {
            return Err(());
        } else if self.strict && n.starts_with("-webkit-") && !KNOWN_WEBKIT.contains(&n.as_str()) {
            return Err(());
        }
        if let Some(a) = arg {
            p.text.push_str(&format!("({a})"));
        }
        // Which ones may stand after another one.
        let held = matches!(n.as_str(), "before" | "after" | "marker" | "placeholder" | "file-selector-button" | "first-line" | "first-letter" | "selection" | "target-text" | "highlight" | "spelling-error" | "grammar-error" | "search-text" | "backdrop" | "details-content" | "scroll-marker" | "scroll-marker-group" | "scroll-button" | "checkmark" | "picker" | "picker-icon" | "view-transition") || (n.starts_with("-webkit-") && matches!(self.after, After::Part | After::Slotted));
        if !first && !(held && self.ends) {
            return Err(());
        }
        self.after = match n.as_str() {
            "part" | "details-content" => After::Part,
            "slotted" => After::Slotted,
            _ if n.starts_with("-webkit-scrollbar") || n == "-webkit-resizer" => After::Scrollbar,
            "view-transition" => After::TransitionRoot,
            _ if n.starts_with("view-transition") => After::Transition,
            _ => After::Made,
        };
        self.ends = HOLDERS.contains(&n.as_str());
        Ok(p)
    }
    /// The argument of `:host()` and the like: one compound.
    fn one(&mut self) -> Res<List> {
        let kept = (self.single, self.ends, self.after);
        (self.single, self.ends, self.after) = (true, false, After::Element);
        self.ws();
        let (c, t) = self.complex(Lead::No, false)?;
        (self.single, self.ends, self.after) = kept;
        Ok(List(alloc::vec![c], t))
    }

    /// After the `:`.
    fn pseudo_class(&mut self) -> Res<(Simple, String)> {
        let name = self.ident()?.to_ascii_lowercase();
        let n = name.as_str();
        let call = self.eat('(');
        // What may be asked about a pseudo-element.
        let logical = call && matches!(n, "is" | "where" | "not");
        let fine = logical || match self.after {
            After::Element => true,
            After::Part => !STRUCTURAL.contains(&n),
            After::Slotted => false,
            After::Scrollbar => BY_USER.contains(&n) || OF_SCROLLBARS.contains(&n),
            // (Only `:only-child`, and only on those that have a name: CSS View Transitions 1, 3.1.)
            After::Transition => n == "only-child",
            After::TransitionRoot => false,
            After::Made => BY_USER.contains(&n) || matches!(n, "target-current" | "target-before" | "target-after" | "current" | "enabled" | "disabled" | "window-inactive"),
        };
        if !fine || (logical && self.after == After::Slotted) {
            return Err(());
        }
        if self.after == After::Scrollbar && OF_SCROLLBARS.contains(&n) && !call {
            return Ok((Simple::Never, format!(":{n}")));
        }
        if call {
            self.ws();
            let wrap = |t: &str| format!(":{n}({t})");
            let ends = core::mem::replace(&mut self.ends, false);
            let r = match n {
                "not" | "-webkit-any" => {
                    let l = self.list(Lead::No, false, true)?;
                    let t = wrap(&l.1);
                    (if n == "not" { Simple::Not(Box::new(l)) } else { Simple::Is(Box::new(l), false) }, t)
                }
                "is" | "where" => {
                    let l = if !self.strict && matches!(self.peek(0), None | Some(')')) { List(Vec::new(), String::new()) } else { self.list(Lead::No, true, true)? };
                    let t = wrap(&l.1);
                    (Simple::Is(Box::new(l), n == "where"), t)
                }
                "has" if !self.in_has => {
                    self.in_has = true;
                    let l = self.list(Lead::Has, false, false)?;
                    self.in_has = false;
                    let t = wrap(&l.1);
                    (Simple::Has(Box::new(l)), t)
                }
                "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                    let (a, b) = self.nth()?;
                    let (mut of, mut t) = (None, place_text(a, b));
                    if n.ends_with("child") && self.ws() && self.ident_ahead() {
                        if !self.name().eq_ignore_ascii_case("of") {
                            return Err(());
                        }
                        let l = self.list(Lead::No, false, true)?;
                        t = format!("{t} of {}", l.1);
                        of = Some(Box::new(l));
                    }
                    (Simple::Nth { a, b, of, last: n.contains("last"), same_type: n.ends_with("type") }, wrap(&t))
                }
                "lang" => {
                    let (mut langs, mut texts) = (Vec::new(), Vec::new());
                    loop {
                        self.ws();
                        if matches!(self.peek(0), Some('"' | '\'')) {
                            langs.push(self.string()?);
                            texts.push(langs.last().map_or(String::new(), |l| string_text(l)));
                        } else {
                            langs.push(self.ident()?);
                            texts.push(langs.last().map_or(String::new(), |l| ident_text(l)));
                        }
                        self.ws();
                        if !self.eat(',') {
                            break;
                        }
                    }
                    (Simple::Lang(langs), wrap(&texts.join(", ")))
                }
                "state" => {
                    let name = self.ident()?;
                    (Simple::Mark(format!("state:{}", encoded(&name))), wrap(&ident_text(&name)))
                }
                "dir" => {
                    let w = self.ident()?;
                    let s = match w.to_ascii_lowercase().as_str() {
                        "rtl" => Simple::Dir(true),
                        "ltr" => Simple::Dir(false),
                        _ => Simple::Never,
                    };
                    (s, wrap(&ident_text(&w)))
                }
                "host" | "host-context" => {
                    let l = self.one()?;
                    let t = wrap(&l.1);
                    (if n == "host" { Simple::Host(Some(Box::new(l))) } else { Simple::HostContext(Box::new(l)) }, t)
                }
                "heading" => {
                    let mut levels = Vec::new();
                    loop {
                        self.ws();
                        let sign = if self.eat('-') { -1 } else { self.eat('+'); 1 };
                        levels.push(self.digits().ok_or(())?.saturating_mul(sign));
                        if self.peek(0).is_some_and(|c| name_char(c) || matches!(c, '.' | '%' | '\\')) {
                            return Err(());
                        }
                        self.ws();
                        if !self.eat(',') {
                            break;
                        }
                    }
                    let t = wrap(&levels.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "));
                    (Simple::Heading(levels), t)
                }
                "active-view-transition-type" => {
                    let mut names = Vec::new();
                    loop {
                        self.ws();
                        names.push(ident_text(&self.ident()?));
                        self.ws();
                        if !self.eat(',') {
                            break;
                        }
                    }
                    (Simple::Never, wrap(&names.join(", ")))
                }
                _ => return Err(()),
            };
            self.ends = ends;
            self.close()?;
            return Ok(r);
        }
        let nth = |a, b, last, same_type| Simple::Nth { a, b, of: None, last, same_type };
        let s = match n {
            "root" => Simple::Root,
            "empty" => Simple::Empty,
            "scope" => Simple::Scope,
            "host" => Simple::Host(None),
            "first-child" => nth(0, 1, false, false),
            "last-child" => nth(0, 1, true, false),
            "first-of-type" => nth(0, 1, false, true),
            "last-of-type" => nth(0, 1, true, true),
            "only-child" => Simple::Only { same_type: false },
            "only-of-type" => Simple::Only { same_type: true },
            "link" | "any-link" | "-webkit-any-link" => Simple::Link,
            "target" => Simple::Target,
            "checked" => Simple::Checked,
            "indeterminate" => Simple::Indeterminate,
            "default" => Simple::Default,
            "enabled" => Simple::Enabled,
            "disabled" => Simple::Disabled,
            "read-write" => Simple::ReadWrite(true),
            "read-only" => Simple::ReadWrite(false),
            "required" => Simple::Required(true),
            "optional" => Simple::Required(false),
            "placeholder-shown" => Simple::PlaceholderShown,
            "defined" => Simple::Defined,
            "heading" => Simple::Heading(Vec::new()),
            "has-slotted" => Simple::HasSlotted,
            "focus" => Simple::Focus,
            "focus-visible" => Simple::FocusVisible,
            "focus-within" => Simple::FocusWithin,
            "hover" => Simple::Hover,
            "active" => Simple::Active,
            "-webkit-full-screen" => Simple::Mark("fullscreen".into()),
            "open" => Simple::Open,
            "popover-open" | "modal" | "fullscreen" | "picture-in-picture" | "valid" | "invalid" | "in-range" | "out-of-range" | "user-valid" | "user-invalid" | "playing" | "paused" | "seeking" | "muted" | "volume-locked" => Simple::Mark(n.into()),
            n if QUIET.contains(&n) => Simple::Never,
            _ => return Err(()),
        };
        Ok((s, format!(":{n}")))
    }

    fn digits(&mut self) -> Option<i32> {
        let mut n: Option<i32> = None;
        while let Some(d) = self.peek(0).and_then(|c| c.to_digit(10)) {
            n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add(d as i32));
            self.i += 1;
        }
        n
    }
    /// `an+b`, `odd`, `even` (CSS Syntax 3, 6).
    fn nth(&mut self) -> Res<(i32, i32)> {
        self.ws();
        let rest: String = self.s[self.i..].iter().take(4).collect::<String>().to_ascii_lowercase();
        for (w, v) in [("odd", (2, 1)), ("even", (2, 0))] {
            if rest.starts_with(w) && !self.peek(w.len()).is_some_and(name_char) {
                self.i += w.len();
                return Ok(v);
            }
        }
        let s = if self.eat('-') { -1 } else { self.eat('+'); 1 };
        let n = self.digits();
        // (A number ends where no name begins.)
        let over = |p: &Self| if p.peek(0).is_some_and(|c| name_char(c) || matches!(c, '.' | '%' | '\\')) { Err(()) } else { Ok(()) };
        if !matches!(self.peek(0), Some('n' | 'N')) {
            over(self)?;
            return n.map(|n| (0, s * n)).ok_or(());
        }
        self.i += 1;
        let a = s * n.unwrap_or(1);
        // "n-3" is one token, "n- 3" two, "n - 3" three, "n -3" two.
        if self.eat('-') {
            self.ws();
            let b = self.digits().ok_or(())?;
            over(self)?;
            return Ok((a, -b));
        }
        over(self)?;
        let save = self.i;
        self.ws();
        let s = match self.peek(0) {
            Some('-') => -1,
            Some('+') => 1,
            _ => {
                self.i = save;
                return Ok((a, 0));
            }
        };
        self.i += 1;
        self.ws();
        let b = self.digits().ok_or(())?;
        over(self)?;
        Ok((a, s * b))
    }
}

/// Those of `::-webkit-…` that exist.
const KNOWN_WEBKIT: &[&str] = &[
    "-webkit-scrollbar", "-webkit-scrollbar-thumb", "-webkit-scrollbar-track", "-webkit-scrollbar-track-piece", "-webkit-scrollbar-button", "-webkit-scrollbar-corner", "-webkit-resizer",
    "-webkit-search-cancel-button", "-webkit-search-decoration", "-webkit-search-results-button", "-webkit-inner-spin-button", "-webkit-outer-spin-button", "-webkit-slider-thumb",
    "-webkit-slider-runnable-track", "-webkit-slider-container", "-webkit-progress-bar", "-webkit-progress-value", "-webkit-progress-inner-element", "-webkit-meter-bar", "-webkit-meter-optimum-value",
    "-webkit-meter-suboptimum-value", "-webkit-meter-even-less-good-value", "-webkit-meter-inner-element", "-webkit-file-upload-button", "-webkit-input-placeholder", "-webkit-color-swatch",
    "-webkit-color-swatch-wrapper", "-webkit-calendar-picker-indicator", "-webkit-date-and-time-value", "-webkit-datetime-edit", "-webkit-datetime-edit-fields-wrapper", "-webkit-datetime-edit-text",
    "-webkit-datetime-edit-day-field", "-webkit-datetime-edit-month-field", "-webkit-datetime-edit-year-field", "-webkit-datetime-edit-hour-field", "-webkit-datetime-edit-minute-field",
    "-webkit-datetime-edit-second-field", "-webkit-datetime-edit-millisecond-field", "-webkit-datetime-edit-ampm-field", "-webkit-clear-button", "-webkit-details-marker", "-webkit-textfield-decoration-container",
    "-webkit-media-controls", "-webkit-media-controls-panel", "-webkit-media-controls-play-button", "-webkit-media-controls-timeline", "-webkit-media-controls-overlay-play-button",
    "-webkit-media-controls-start-playback-button", "-webkit-media-controls-current-time-display", "-webkit-media-controls-time-remaining-display", "-webkit-media-controls-mute-button",
    "-webkit-media-controls-volume-slider", "-webkit-media-controls-fullscreen-button", "-webkit-media-controls-enclosure", "-webkit-media-controls-overlay-enclosure", "-webkit-credentials-auto-fill-button",
    "-webkit-autofill-button", "-webkit-validation-bubble", "-webkit-search-cancel-button",
];

// ------------------------------------------------------------------ matching

/// Where the focus and the mouse are.
#[derive(Default, Clone)]
pub struct Focused {
    pub at: Option<Node>,
    /// It came by the keyboard, or it is written in: `:focus-visible`.
    pub visible: bool,
    /// The elements whose shadow trees it is in, and whether they hand the focus on (`delegatesFocus`): then they are
    /// `:focus` too.
    pub hosts: Vec<(Node, bool)>,
    /// The elements under the mouse, and those that were when its button went down.
    pub over: Vec<Node>,
    pub pressed: Vec<Node>,
    /// What is shown over the page (dialogs, popovers): what the user does in it does not touch what is around it.
    pub top: Vec<Node>,
    /// For each document, the element that its address names: `:target` (as long as it is in that document).
    pub targets: Vec<(Node, Node)>,
}

impl Focused {
    /// Is `el` one of these, before the first one that is shown over the page?
    fn reaches(&self, l: &[Node], el: Node) -> bool {
        match l.iter().position(|x| *x == el) {
            Some(i) => self.top.is_empty() || !l[..i].iter().any(|x| self.top.contains(x)),
            None => false,
        }
    }
}

pub struct Ctx {
    /// What `:scope` means.
    pub scope: Option<Node>,
    /// What `:target` means.
    pub target: Option<Node>,
    pub focus: Rc<Focused>,
    anchor: Option<Node>,
    /// The selectors stand in this shadow tree: (its root, its host).
    pub host: Option<(Node, Node)>,
}

impl Ctx {
    pub fn new(scope: Option<Node>, target: Option<Node>, focus: &Rc<Focused>) -> Self {
        Ctx { scope, target, focus: focus.clone(), anchor: None, host: None }
    }
    /// The same, with another meaning of `:scope`.
    pub fn with_scope(&self, scope: Option<Node>) -> Self {
        Ctx { scope, target: self.target, focus: self.focus.clone(), anchor: None, host: self.host }
    }
}

fn is_element<P: Pagina + ?Sized>(p: &P, n: Node) -> bool {
    p.kind(n) == Some(NodeKind::Element)
}

fn parent_el<P: Pagina + ?Sized>(p: &P, n: Node) -> Option<Node> {
    p.parent(n).filter(|n| is_element(p, *n))
}

fn prev_el<P: Pagina + ?Sized>(p: &P, n: Node) -> Option<Node> {
    let mut m = p.prev_sibling(n);
    while let Some(x) = m {
        if is_element(p, x) {
            return m;
        }
        m = p.prev_sibling(x);
    }
    None
}

fn next_el<P: Pagina + ?Sized>(p: &P, n: Node) -> Option<Node> {
    let mut m = p.next_sibling(n);
    while let Some(x) = m {
        if is_element(p, x) {
            return m;
        }
        m = p.next_sibling(x);
    }
    None
}

impl List {
    pub fn matches<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> bool {
        self.0.iter().any(|c| c.tail.is_empty() && c.matches(p, el, cx))
    }
    /// As it is written back.
    pub fn text(&self) -> &str {
        &self.1
    }
    pub(crate) fn each(self) -> Vec<Complex> {
        self.0
    }
    fn heaviest(&self) -> (u32, u32, u32) {
        self.0.iter().map(Complex::weight).max().unwrap_or_default()
    }
    /// What the list says about a host, seen from inside (`None` = it is not about hosts).
    fn about_host<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> Option<bool> {
        self.0.iter().filter_map(|c| c.about_host(p, el, cx)).max()
    }

    /// Elements under `root` (without it), in tree order.
    pub fn select<P: Pagina + ?Sized>(&self, p: &P, root: Node, cx: &Ctx, first: bool) -> Vec<Node> {
        let mut out = Vec::new();
        let mut n = next_in_tree(p, root, root);
        while let Some(x) = n {
            if is_element(p, x) && self.matches(p, x, cx) {
                out.push(x);
                if first {
                    break;
                }
            }
            n = next_in_tree(p, x, root);
        }
        out
    }
}

impl Complex {
    /// The specificity (Selectors 4, 17).
    pub fn weight(&self) -> (u32, u32, u32) {
        let mut w = (0, 0, 0);
        let plus = |w: &mut (u32, u32, u32), a: (u32, u32, u32)| *w = (w.0 + a.0, w.1 + a.1, w.2 + a.2);
        for s in self.parts.iter().flat_map(|c| &c.1).chain(self.tail.iter().flat_map(|t| &t.after)) {
            plus(&mut w, match s {
                Simple::Universal(_) | Simple::Anchor | Simple::Is(_, true) => (0, 0, 0),
                Simple::Type(..) => (0, 0, 1),
                Simple::Id(_) => (1, 0, 0),
                Simple::Not(l) | Simple::Is(l, _) | Simple::Has(l) => l.heaviest(),
                Simple::Host(Some(l)) | Simple::HostContext(l) | Simple::Nth { of: Some(l), .. } => {
                    let a = l.heaviest();
                    (a.0, a.1 + 1, a.2)
                }
                _ => (0, 1, 0),
            });
        }
        for t in &self.tail {
            plus(&mut w, (0, 0, 1));
            if let Some(l) = &t.slotted {
                plus(&mut w, l.heaviest());
            }
        }
        w
    }
    pub fn tail(&self) -> &[Pseudo] {
        &self.tail
    }

    /// (Without its pseudo-elements.)
    pub fn matches<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> bool {
        self.at(p, el, self.parts.len() - 1, cx)
    }

    /// A host has no features for its own tree: only what speaks of hosts can match it (Selectors 4, 3.2, "featureless").
    fn about_host<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> Option<bool> {
        let [(_, simples)] = &self.parts[..] else { return None };
        if !self.tail.is_empty() {
            return None;
        }
        host_compound(p, el, simples, cx)
    }

    /// Does `el` match compound `i`, and everything to its left match around it?
    fn at<P: Pagina + ?Sized>(&self, p: &P, el: Node, i: usize, cx: &Ctx) -> bool {
        let Some((comb, simples)) = self.parts.get(i) else { return false };
        if cx.host.is_some_and(|h| h.1 == el) {
            // (Nothing is above a host, seen from inside.)
            return i == 0 && (simples.iter().any(|s| matches!(s, Simple::Anchor) && cx.anchor == Some(el)) || host_compound(p, el, simples, cx) == Some(true));
        }
        if !simples.iter().all(|s| s.matches(p, el, cx)) {
            return false;
        }
        if i == 0 {
            return true;
        }
        match comb {
            Comb::Child => up(p, el, cx).is_some_and(|x| self.at(p, x, i - 1, cx)),
            Comb::Next => prev_el(p, el).is_some_and(|x| self.at(p, x, i - 1, cx)),
            Comb::Descendant => {
                let mut m = up(p, el, cx);
                while let Some(x) = m {
                    if self.at(p, x, i - 1, cx) {
                        return true;
                    }
                    m = up(p, x, cx);
                }
                false
            }
            Comb::Later => {
                let mut m = prev_el(p, el);
                while let Some(x) = m {
                    if self.at(p, x, i - 1, cx) {
                        return true;
                    }
                    m = prev_el(p, x);
                }
                false
            }
        }
    }
}

/// The parent; from the top of a shadow tree to its host. A fragment or document counts only as what `:has()` is asked about.
fn up<P: Pagina + ?Sized>(p: &P, el: Node, cx: &Ctx) -> Option<Node> {
    if cx.host.is_some_and(|h| h.1 == el) {
        return None;
    }
    let u = p.parent(el)?;
    Some(cx.host.filter(|h| h.0 == u).map_or(u, |h| h.1))
}

/// One compound, asked about a host from inside its tree; `None` = it is not about hosts.
fn host_compound<P: Pagina + ?Sized>(p: &P, el: Node, simples: &[Simple], cx: &Ctx) -> Option<bool> {
    let (mut said, mut all) = (false, true);
    for s in simples {
        all &= match s {
            Simple::Has(l) => {
                let inner = Ctx { scope: cx.scope, target: cx.target, focus: cx.focus.clone(), anchor: Some(el), host: cx.host };
                l.0.iter().any(|c| has(p, el, c, &inner))
            }
            s => {
                said = true;
                match s {
                    Simple::Host(None) => true,
                    // (A host that is the root of an `@scope` is `:scope`: CSS Cascade 6, 2.5, and CSSWG issue 9025.)
                    Simple::Scope => cx.scope == Some(el),
                    Simple::Host(Some(l)) => l.matches(p, el, &outside(cx)),
                    Simple::HostContext(l) => {
                        let (cx, mut n) = (outside(cx), Some(el));
                        loop {
                            let Some(x) = n else { break false };
                            if l.matches(p, x, &cx) {
                                break true;
                            }
                            n = p.parent(x);
                        }
                    }
                    Simple::Is(l, _) => l.about_host(p, el, cx)?,
                    Simple::Not(l) => !l.about_host(p, el, cx)?,
                    _ => return None,
                }
            }
        };
    }
    said.then_some(all)
}
fn outside(cx: &Ctx) -> Ctx {
    Ctx { scope: None, target: cx.target, focus: cx.focus.clone(), anchor: None, host: None }
}

fn same_name<P: Pagina + ?Sized>(p: &P, a: Node, b: Node) -> bool {
    p.local_name(a) == p.local_name(b) && p.namespace(a) == p.namespace(b)
}

/// An HTML element in an HTML document: names are compared without case.
fn is_html_el<P: Pagina + ?Sized>(p: &P, el: Node) -> bool {
    p.namespace(el) == HTML_NS && p.is_html_document(p.owner_document(el))
}

const FORM: &[&str] = &["button", "input", "select", "textarea", "optgroup", "option", "fieldset"];

/// As `encodeURIComponent` writes it.
fn encoded(t: &str) -> String {
    let mut out = String::new();
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
    }
    out
}

fn marked<P: Pagina + ?Sized>(p: &P, el: Node, word: &str) -> bool {
    p.marks(el).split(' ').any(|w| w == word)
}

/// Where the way from an option up to its list or group ends.
const NOT_AROUND: &[&str] = &["select", "hr", "datalist", "option", "selectedcontent"];
/// Is this option the one its `select` shows?
fn option_on<P: Pagina + ?Sized>(p: &P, el: Node) -> bool {
    let on = |o: Node| p.field_checked(o).unwrap_or_else(|| attr(p, o, "selected").is_some());
    let mut select = parent_el(p, el);
    while let Some(x) = select.filter(|&x| !NOT_AROUND.contains(&p.local_name(x))) {
        select = parent_el(p, x);
    }
    let Some(select) = select.filter(|&x| p.local_name(x) == "select" && attr(p, x, "multiple").is_none()) else { return on(el) };
    let (mut last, mut first, mut known, mut n) = (None, None, false, next_in_tree(p, select, select));
    while let Some(x) = n {
        if is_element(p, x) && p.local_name(x) == "option" {
            known |= p.field_checked(x).is_some();
            if on(x) {
                last = Some(x);
            }
            if first.is_none() && disabled(p, x) == Some(false) {
                first = Some(x);
            }
        }
        n = next_in_tree(p, x, select);
    }
    // Without a choice, a list of one line shows its first option.
    let line = attr(p, select, "size").and_then(|t| t.trim().parse::<u32>().ok()).unwrap_or(1) <= 1;
    last.or(if line && !known { first } else { None }) == Some(el)
}

fn disabled<P: Pagina + ?Sized>(p: &P, el: Node) -> Option<bool> {
    if p.namespace(el) != HTML_NS || !FORM.contains(&p.local_name(el)) {
        // A form-associated custom element says it itself.
        return if marked(p, el, "disabled") { Some(true) } else if marked(p, el, "enabled") { Some(false) } else { None };
    }
    if attr(p, el, "disabled").is_some() {
        return Some(true);
    }
    let name = p.local_name(el);
    if name == "option" {
        let mut grouped = false;
        let mut up = parent_el(p, el);
        while let Some(x) = up {
            let n = p.local_name(x);
            // (Only the group in which it stands counts, not one around that.)
            if n == "optgroup" {
                if !grouped && attr(p, x, "disabled").is_some() {
                    return Some(true);
                }
                grouped = true;
            }
            if n == "select" {
                return disabled(p, x);
            }
            if NOT_AROUND.contains(&n) {
                break;
            }
            up = parent_el(p, x);
        }
        return Some(false);
    }
    if name == "optgroup" {
        let mut up = parent_el(p, el);
        while let Some(x) = up.filter(|x| p.local_name(*x) != "select") {
            up = parent_el(p, x);
        }
        return Some(up.and_then(|x| disabled(p, x)) == Some(true));
    }
    // Inside a disabled fieldset, but not inside its first legend.
    let mut child = el;
    while let Some(x) = parent_el(p, child) {
        if p.local_name(x) == "fieldset" && p.namespace(x) == HTML_NS && attr(p, x, "disabled").is_some() {
            let mut first = p.first_child(x);
            while let Some(f) = first {
                if is_element(p, f) && p.local_name(f) == "legend" {
                    break;
                }
                first = p.next_sibling(f);
            }
            if first != Some(child) {
                return Some(true);
            }
        }
        child = x;
    }
    Some(false)
}

impl Simple {
    pub(crate) fn matches<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> bool {
        if !is_element(p, el) {
            // A document or fragment can only be the anchor.
            return match self {
                Simple::Anchor => cx.anchor == Some(el),
                _ => false,
            };
        }
        match self {
            Simple::Universal(ns) => ns.holds(p.namespace(el)),
            Simple::Type(ns, name) => {
                if !ns.holds(p.namespace(el)) {
                    return false;
                }
                let l = p.local_name(el);
                l == name || (is_html_el(p, el) && l.len() == name.len() && l.bytes().zip(name.bytes()).all(|(a, b)| a == b.to_ascii_lowercase()))
            }
            Simple::Id(id) => attr(p, el, "id").is_some_and(|v| v == id || (p.is_quirks(p.owner_document(el)) && v.eq_ignore_ascii_case(id))),
            Simple::Class(c) => attr(p, el, "class").is_some_and(|v| {
                let quirks = p.is_quirks(p.owner_document(el));
                v.split(is_ascii_ws).any(|t| t == c || (quirks && t.eq_ignore_ascii_case(c)))
            }),
            Simple::ClassPrefix(c) => attr(p, el, "class").is_some_and(|v| {
                let quirks = p.is_quirks(p.owner_document(el));
                v.split(is_ascii_ws).any(|t| t.get(..c.len()).is_some_and(|h| h == c || (quirks && h.eq_ignore_ascii_case(c))) && !matches!(t.as_bytes().get(c.len()), None | Some(b'-')))
            }),
            Simple::Attr { ns, name, op, value, case } => {
                let html = is_html_el(p, el);
                for i in 0..p.attr_count(el) {
                    let Some(a) = p.attr_at(el, i) else { break };
                    if !ns.holds(a.ns) {
                        continue;
                    }
                    if a.local != name && !(html && a.local.len() == name.len() && a.local.bytes().zip(name.bytes()).all(|(a, b)| a == b.to_ascii_lowercase())) {
                        continue;
                    }
                    let caseless = match case {
                        Some(sensitive) => !sensitive,
                        None => html && a.ns.is_empty() && CASELESS.contains(&a.local),
                    };
                    let ok = if caseless { compare(*op, &a.value.to_ascii_lowercase(), &value.to_ascii_lowercase()) } else { compare(*op, a.value, value) };
                    if ok {
                        return true;
                    }
                }
                false
            }
            Simple::Root => p.parent(el).is_some_and(|x| p.kind(x) == Some(NodeKind::Document)),
            Simple::Empty => {
                let mut c = p.first_child(el);
                while let Some(x) = c {
                    match p.kind(x) {
                        Some(NodeKind::Element) => return false,
                        Some(NodeKind::Text | NodeKind::CData) if !p.data(x).is_empty() => return false,
                        _ => {}
                    }
                    c = p.next_sibling(x);
                }
                true
            }
            Simple::Scope => match cx.scope {
                Some(s) if is_element(p, s) => s == el,
                // (From a fragment or a shadow tree it is nothing.)
                Some(s) if p.kind(s) != Some(NodeKind::Document) => false,
                _ => Simple::Root.matches(p, el, cx),
            },
            Simple::Anchor => cx.anchor == Some(el),
            Simple::Nth { a, b, of, last, same_type } => {
                if of.as_ref().is_some_and(|l| !l.matches(p, el, cx)) {
                    return false;
                }
                let mut pos = 1i32;
                let mut m = if *last { next_el(p, el) } else { prev_el(p, el) };
                while let Some(x) = m {
                    let counts = match of {
                        Some(l) => l.matches(p, x, cx),
                        None => !same_type || same_name(p, x, el),
                    };
                    pos = pos.saturating_add(counts as i32);
                    m = if *last { next_el(p, x) } else { prev_el(p, x) };
                }
                let d = pos as i64 - *b as i64;
                if *a == 0 { d == 0 } else { d % *a as i64 == 0 && d / *a as i64 >= 0 }
            }
            Simple::Only { same_type } => {
                for step in [prev_el::<P>, next_el::<P>] {
                    let mut m = step(p, el);
                    while let Some(x) = m {
                        if !same_type || same_name(p, x, el) {
                            return false;
                        }
                        m = step(p, x);
                    }
                }
                true
            }
            Simple::Not(l) => !l.matches(p, el, cx),
            Simple::Is(l, _) => l.matches(p, el, cx),
            // (Only a host is one: `host_compound`.)
            Simple::Host(_) | Simple::HostContext(_) => false,
            Simple::Has(l) => {
                let inner = Ctx { scope: cx.scope, target: cx.target, focus: cx.focus.clone(), anchor: Some(el), host: cx.host };
                l.0.iter().any(|c| has(p, el, c, &inner))
            }
            Simple::Lang(ranges) => {
                let mut m = Some(el);
                let mut lang = None;
                while let Some(x) = m {
                    let xml = (0..p.attr_count(x)).filter_map(|i| p.attr_at(x, i)).find(|a| a.ns == XML_NS && a.local == "lang").map(|a| a.value);
                    let here = xml.or_else(|| if p.namespace(x) == HTML_NS { attr(p, x, "lang") } else { None });
                    if here.is_some() {
                        lang = here;
                        break;
                    }
                    m = shown_parent(p, x);
                }
                // The page itself may say it: `<meta http-equiv=content-language>`.
                let page = if lang.is_none() { page_language(p, el) } else { None };
                let lang = lang.or(page.as_deref()).unwrap_or("");
                ranges.iter().any(|r| in_range(lang, r))
            }
            Simple::Dir(rtl) => right_to_left(p, el) == *rtl,
            Simple::Target => cx.target == Some(el) || cx.focus.targets.iter().any(|t| t.1 == el && p.owner_document(el) == t.0),
            Simple::Link => match p.namespace(el) {
                HTML_NS => matches!(p.local_name(el), "a" | "area") && attr(p, el, "href").is_some(),
                SVG_NS => p.local_name(el) == "a" && (0..p.attr_count(el)).filter_map(|i| p.attr_at(el, i)).any(|a| a.local == "href" && (a.ns.is_empty() || a.ns == "http://www.w3.org/1999/xlink")),
                _ => false,
            },
            Simple::Checked => {
                p.namespace(el) == HTML_NS
                    && match p.local_name(el) {
                        "input" => {
                            attr(p, el, "type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox") || t.eq_ignore_ascii_case("radio"))
                                && p.field_checked(el).unwrap_or_else(|| attr(p, el, "checked").is_some())
                        }
                        "option" => option_on(p, el),
                        _ => false,
                    }
            }
            Simple::Enabled => disabled(p, el) == Some(false),
            Simple::Disabled => disabled(p, el) == Some(true),
            Simple::ReadWrite(want) => {
                let editable = attr(p, el, "contenteditable").is_some_and(|v| !v.eq_ignore_ascii_case("false"));
                let field = p.namespace(el) == HTML_NS
                    && matches!(p.local_name(el), "input" | "textarea")
                    && attr(p, el, "readonly").is_none()
                    && disabled(p, el) != Some(true)
                    && !(p.local_name(el) == "input"
                        && attr(p, el, "type").is_some_and(|t| {
                            matches!(t.to_ascii_lowercase().as_str(), "button" | "checkbox" | "color" | "file" | "hidden" | "image" | "radio" | "range" | "reset" | "submit")
                        }));
                p.namespace(el) == HTML_NS && (editable || field) == *want
            }
            Simple::Required(want) => {
                p.namespace(el) == HTML_NS && matches!(p.local_name(el), "input" | "select" | "textarea") && attr(p, el, "required").is_some() == *want
            }
            Simple::PlaceholderShown => {
                matches!(p.local_name(el), "input" | "textarea") && attr(p, el, "placeholder").is_some() && p.field_text(el).or_else(|| attr(p, el, "value")).is_none_or(str::is_empty)
            }
            Simple::Open => p.namespace(el) == HTML_NS && (matches!(p.local_name(el), "details" | "dialog") && attr(p, el, "open").is_some() || matches!(p.local_name(el), "select" | "input") && marked(p, el, "open")),
            Simple::Defined => !(p.namespace(el) == HTML_NS && ((p.local_name(el).contains('-') && !RESERVED.contains(&p.local_name(el))) || attr(p, el, "is").is_some() || marked(p, el, "waits"))) || marked(p, el, "defined"),
            Simple::Hover => cx.focus.reaches(&cx.focus.over, el),
            Simple::Active => cx.focus.reaches(&cx.focus.pressed, el),
            Simple::Focus => cx.focus.at == Some(el) || cx.focus.hosts.contains(&(el, true)),
            Simple::FocusVisible => cx.focus.visible && cx.focus.at == Some(el),
            Simple::FocusWithin => {
                for x in cx.focus.at.into_iter().chain(cx.focus.hosts.iter().map(|h| h.0)) {
                    let mut n = Some(x);
                    while let Some(x) = n {
                        if x == el {
                            return true;
                        }
                        // (What is shown over the page is not in what is around it.)
                        if cx.focus.top.contains(&x) {
                            return false;
                        }
                        n = p.parent(x);
                    }
                }
                false
            }
            Simple::Heading(levels) => heading(p, el).is_some_and(|n| levels.is_empty() || levels.contains(&n)),
            Simple::HasSlotted => marked(p, el, "has-slotted"),
            Simple::Indeterminate => indeterminate(p, el),
            Simple::Default => is_default(p, el),
            Simple::Mark(w) => marked(p, el, w),
            Simple::Never => false,
        }
    }
}

/// `:has()`: one relative selector, looked for below or after the anchor.
fn has<P: Pagina + ?Sized>(p: &P, anchor: Node, c: &Complex, cx: &Ctx) -> bool {
    if cx.host.is_some_and(|h| h.1 == anchor) && matches!(c.parts.get(1), Some((Comb::Next | Comb::Later, _))) {
        return false;
    }
    let sideways = matches!(c.parts.get(1), Some((Comb::Next | Comb::Later, _)));
    if !sideways {
        // (Under a host, seen from inside, stands its shadow tree.)
        let root = cx.host.filter(|h| h.1 == anchor).map_or(anchor, |h| h.0);
        let mut n = next_in_tree(p, root, root);
        while let Some(x) = n {
            if is_element(p, x) && c.matches(p, x, cx) {
                return true;
            }
            n = next_in_tree(p, x, root);
        }
        return false;
    }
    let deep = c.parts.iter().skip(2).any(|(k, _)| matches!(k, Comb::Descendant | Comb::Child));
    let mut s = next_el(p, anchor);
    while let Some(sib) = s {
        let mut n = Some(sib);
        while let Some(x) = n {
            if is_element(p, x) && c.matches(p, x, cx) {
                return true;
            }
            n = if deep { next_in_tree(p, x, sib) } else { None };
        }
        s = next_el(p, sib);
    }
    false
}

fn compare(op: AttrOp, have: &str, want: &str) -> bool {
    match op {
        AttrOp::Exists => true,
        AttrOp::Equals => have == want,
        AttrOp::Includes => !want.is_empty() && !want.contains(is_ascii_ws) && have.split(is_ascii_ws).any(|t| t == want),
        AttrOp::Dash => have.strip_prefix(want).is_some_and(|r| r.is_empty() || r.starts_with('-')),
        AttrOp::Prefix => !want.is_empty() && have.starts_with(want),
        AttrOp::Suffix => !want.is_empty() && have.ends_with(want),
        AttrOp::Contains => !want.is_empty() && have.contains(want),
    }
}

impl Ns {
    fn holds(&self, ns: &str) -> bool {
        match self {
            Ns::Any => true,
            Ns::None => ns.is_empty(),
            Ns::Uri(u) => u == ns,
        }
    }
}

/// The level of a heading (HTML 4.3.11, "heading levels and offsets").
fn heading<P: Pagina + ?Sized>(p: &P, el: Node) -> Option<i32> {
    let own = p.local_name(el).strip_prefix('h').filter(|n| n.len() == 1 && p.namespace(el) == HTML_NS)?.parse::<i32>().ok().filter(|n| (1..=6).contains(n))?;
    let (mut add, mut n) = (0i32, Some(el));
    while let Some(x) = n {
        if p.namespace(x) == HTML_NS {
            add = add.saturating_add(attr(p, x, "headingoffset").and_then(whole).unwrap_or(0).min(8));
            if attr(p, x, "headingreset").is_some() || marked(p, x, "modal") {
                break;
            }
        }
        n = parent_el(p, x);
    }
    Some(own.saturating_add(add).min(9))
}
/// A whole number, not below zero, at the beginning of a text.
fn whole(t: &str) -> Option<i32> {
    let t = t.trim_start_matches(is_ascii_ws);
    let t = t.strip_prefix('+').unwrap_or(t);
    let n: String = t.chars().take_while(char::is_ascii_digit).collect();
    if n.is_empty() { None } else { Some(n.parse().unwrap_or(i32::MAX)) }
}
fn indeterminate<P: Pagina + ?Sized>(p: &P, el: Node) -> bool {
    if p.namespace(el) != HTML_NS {
        return false;
    }
    match p.local_name(el) {
        "progress" => attr(p, el, "value").is_none(),
        "input" => {
            let kind = attr(p, el, "type").unwrap_or("").to_ascii_lowercase();
            if kind == "checkbox" {
                return marked(p, el, "indeterminate");
            }
            // A group of radio buttons of which none is chosen.
            kind == "radio" && {
                let (name, home) = (attr(p, el, "name").unwrap_or(""), form_of(p, el));
                let on = |x: Node| p.field_checked(x).unwrap_or_else(|| attr(p, x, "checked").is_some());
                let root = top_of(p, el);
                let mut n = Some(root);
                let mut any = on(el);
                while let Some(x) = n.filter(|_| !any && !name.is_empty()) {
                    any = is_element(p, x) && p.local_name(x) == "input" && attr(p, x, "type").is_some_and(|t| t.eq_ignore_ascii_case("radio")) && attr(p, x, "name") == Some(name) && on(x) && form_of(p, x) == home;
                    n = next_in_tree(p, x, root);
                }
                !any
            }
        }
        _ => false,
    }
}
fn top_of<P: Pagina + ?Sized>(p: &P, mut n: Node) -> Node {
    while let Some(u) = p.parent(n) {
        n = u;
    }
    n
}
/// The form of a field: the one that `form=` names, or the one around it.
fn form_of<P: Pagina + ?Sized>(p: &P, el: Node) -> Option<Node> {
    if let Some(id) = attr(p, el, "form") {
        let root = top_of(p, el);
        let mut n = Some(root);
        while let Some(x) = n {
            if is_element(p, x) && attr(p, x, "id") == Some(id) {
                return Some(x).filter(|x| p.local_name(*x) == "form");
            }
            n = next_in_tree(p, x, root);
        }
        return None;
    }
    let mut n = parent_el(p, el);
    while let Some(x) = n.filter(|x| !(p.local_name(*x) == "form" && p.namespace(*x) == HTML_NS)) {
        n = parent_el(p, x);
    }
    n
}
/// `:default`: what is chosen from the beginning, the first button that sends a form.
fn is_default<P: Pagina + ?Sized>(p: &P, el: Node) -> bool {
    if p.namespace(el) != HTML_NS {
        return false;
    }
    let kind = |x: Node| attr(p, x, "type").unwrap_or("").to_ascii_lowercase();
    let sends = |x: Node| match p.local_name(x) {
        "button" => !matches!(kind(x).as_str(), "button" | "reset"),
        "input" => matches!(kind(x).as_str(), "submit" | "image"),
        _ => false,
    };
    match p.local_name(el) {
        "option" => attr(p, el, "selected").is_some(),
        "input" if matches!(kind(el).as_str(), "checkbox" | "radio") => attr(p, el, "checked").is_some(),
        "input" | "button" if sends(el) => {
            let Some(form) = form_of(p, el) else { return false };
            let root = top_of(p, el);
            let mut n = Some(root);
            while let Some(x) = n {
                if is_element(p, x) && p.namespace(x) == HTML_NS && sends(x) && form_of(p, x) == Some(form) {
                    return x == el;
                }
                n = next_in_tree(p, x, root);
            }
            false
        }
        _ => false,
    }
}

/// The parent, or the host of a shadow tree.
fn shown_parent<P: Pagina + ?Sized>(p: &P, el: Node) -> Option<Node> {
    let u = p.parent(el)?;
    if is_element(p, u) { Some(u) } else { p.host_of(u) }
}
/// "Extended filtering" of languages (RFC 4647, 3.3.2).
fn in_range(lang: &str, range: &str) -> bool {
    if range.is_empty() || lang.is_empty() {
        return range.is_empty() && lang.is_empty();
    }
    // (What is no language tag is in no range.)
    if lang.split('-').any(|t| t.len() > 8) {
        return lang.eq_ignore_ascii_case(range);
    }
    let (mut tags, mut wanted) = (lang.split('-'), range.split('-'));
    let (first, want) = (tags.next().unwrap_or(""), wanted.next().unwrap_or(""));
    if want != "*" && !want.eq_ignore_ascii_case(first) {
        return false;
    }
    let mut rest = tags;
    for want in wanted.filter(|w| *w != "*") {
        loop {
            match rest.next() {
                None => return false,
                Some(t) if t.eq_ignore_ascii_case(want) => break,
                // (One letter begins something else: nothing is passed over it.)
                Some(t) if t.len() == 1 => return false,
                Some(_) => {}
            }
        }
    }
    true
}

/// Only for messages.
pub fn describe(text: &str) -> String {
    let mut s: String = text.chars().take(80).collect();
    if s.len() < text.len() {
        s += "…";
    }
    s.to_string()
}

/// Is this character of a script written from right to left (`Some(true)`), from left to right, or neither? By the blocks of
/// Unicode: enough for the first strong character of a text.
fn strong(c: char) -> Option<bool> {
    let n = c as u32;
    if matches!(n, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF) {
        return if c.is_alphabetic() { Some(true) } else { None };
    }
    if n == 0x200F { Some(true) } else if c.is_alphabetic() || n == 0x200E { Some(false) } else { None }
}

/// The direction of an element (HTML 3.2.6.4, "the directionality"): `true` = from right to left.
pub fn right_to_left<P: Pagina + ?Sized>(p: &P, el: Node) -> bool {
    let mut m = Some(el);
    while let Some(x) = m {
        if p.namespace(x) == HTML_NS {
            let (name, dir) = (p.local_name(x), attr(p, x, "dir").map(str::to_ascii_lowercase));
            match dir.as_deref() {
                Some("rtl") => return true,
                Some("ltr") => return false,
                Some("auto") => return first_strong(p, x, name).unwrap_or(false),
                _ if name == "bdi" => return first_strong(p, x, name).unwrap_or(false),
                _ if name == "input" && attr(p, x, "type").is_some_and(|t| t.eq_ignore_ascii_case("tel")) => return false,
                _ => {}
            }
        }
        m = shown_parent(p, x);
    }
    false
}

/// The direction of the text of an element, after its first strong character.
fn first_strong<P: Pagina + ?Sized>(p: &P, el: Node, name: &str) -> Option<bool> {
    let of = |t: &str| t.chars().find_map(strong);
    if name == "input" {
        let kind = attr(p, el, "type").unwrap_or("text").to_ascii_lowercase();
        let no = ["checkbox", "radio", "number", "range", "color", "date", "datetime-local", "month", "week", "time", "file", "image"];
        return if no.contains(&kind.as_str()) { None } else { p.field_text(el).or_else(|| attr(p, el, "value")).and_then(of) };
    }
    if let Some(t) = p.field_text(el).filter(|_| name == "textarea") {
        return of(t);
    }
    let mut n = p.first_child(el);
    while let Some(x) = n {
        match p.kind(x) {
            Some(NodeKind::Text | NodeKind::CData) => {
                if let Some(d) = of(p.data(x)) {
                    return Some(d);
                }
            }
            // What has a direction of its own does not count.
            Some(NodeKind::Element) if p.namespace(x) == HTML_NS && (matches!(p.local_name(x), "bdi" | "script" | "style" | "textarea") || attr(p, x, "dir").is_some_and(|d| ["ltr", "rtl", "auto"].contains(&d.to_ascii_lowercase().as_str()))) => {
                n = next_skipping(p, x, el);
                continue;
            }
            _ => {}
        }
        n = next_in_tree(p, x, el);
    }
    None
}

/// The "pragma-set default language" of the page: the first good `<meta http-equiv=content-language>`.
fn page_language<P: Pagina + ?Sized>(p: &P, el: Node) -> Option<String> {
    let doc = p.owner_document(el);
    let mut n = next_in_tree(p, doc, doc);
    while let Some(x) = n {
        if p.kind(x) == Some(NodeKind::Element) && p.local_name(x) == "meta" && p.namespace(x) == HTML_NS && attr(p, x, "http-equiv").is_some_and(|v| v.eq_ignore_ascii_case("content-language")) {
            let said = attr(p, x, "content").filter(|c| !c.contains(',')).and_then(|c| c.split_ascii_whitespace().next().map(String::from));
            if said.is_some() {
                return said;
            }
        }
        n = next_in_tree(p, x, doc);
    }
    None
}
