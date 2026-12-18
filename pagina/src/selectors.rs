//! Selectors for `querySelector`, `matches`, `closest`, after "Selectors Level 4" and "CSS Syntax Level 3".
//! Works on any [`Pagina`] through the trait.

use crate::tree::*;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Debug)]
pub struct List(Vec<Complex>);

/// Compounds from left to right, each with the combinator that stands before it.
#[derive(Debug)]
struct Complex(Vec<(Comb, Vec<Simple>)>);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Comb {
    Descendant,
    Child,
    Next,
    Later,
}

#[derive(Debug, Clone, PartialEq)]
enum Ns {
    Any,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum AttrOp {
    Exists,
    Equals,
    Includes,
    Dash,
    Prefix,
    Suffix,
    Contains,
}

#[derive(Debug)]
enum Simple {
    Universal(Ns),
    Type(Ns, String),
    Id(String),
    Class(String),
    Attr { ns: Ns, name: String, op: AttrOp, value: String, case: Option<bool> },
    Root,
    Empty,
    Scope,
    /// The element `:has()` is asked about.
    Anchor,
    Nth { a: i32, b: i32, of: Option<Box<List>>, last: bool, same_type: bool },
    Only { same_type: bool },
    Not(Box<List>),
    Is(Box<List>),
    Has(Box<List>),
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
    /// Valid, but never true here (`:hover`, `::before` …).
    Never,
}

/// Pseudo-classes that depend on the user or the screen: known, not matched from scripts yet.
const QUIET: &[&str] = &[
    "target-within", "visited", "default", "indeterminate",
    "autofill",
    "playing", "paused", "seeking", "buffering", "stalled", "muted", "volume-locked", "current", "past", "future", "host", "before", "after",
    "first-line", "first-letter", "blank", "local-link", "active-view-transition",
];
const PSEUDO_ELEMENTS: &[&str] = &[
    "before", "after", "first-line", "first-letter", "selection", "placeholder", "marker", "backdrop", "cue", "file-selector-button", "target-text",
    "spelling-error", "grammar-error", "details-content", "view-transition", "highlight", "part", "slotted",
];
/// HTML attributes whose values are compared without case (HTML, "Case-sensitivity of selectors").
const CASELESS: &[&str] = &[
    "accept", "accept-charset", "align", "alink", "axis", "bgcolor", "charset", "checked", "clear", "codetype", "color", "compact", "declare", "defer",
    "dir", "direction", "disabled", "enctype", "face", "frame", "hreflang", "http-equiv", "lang", "language", "link", "media", "method", "multiple",
    "nohref", "noresize", "noshade", "nowrap", "readonly", "rel", "rev", "rules", "scope", "scrolling", "selected", "shape", "target", "text", "type",
    "valign", "valuetype", "vlink",
];

type Res<T> = Result<T, ()>;
const MAX_DEPTH: u32 = 32;

struct Parser {
    s: Vec<char>,
    i: usize,
    depth: u32,
    in_has: bool,
}

/// Parses a selector list; `Err` = a "SyntaxError" DOMException.
#[allow(clippy::result_unit_err)]
pub fn parse(text: &str) -> Result<List, ()> {
    let s = text.replace("\r\n", "\n").chars().map(|c| if c == '\0' { '\u{fffd}' } else { c }).collect();
    let mut p = Parser { s, i: 0, depth: 0, in_has: false };
    let l = p.list(false, false)?;
    if p.i < p.s.len() { Err(()) } else { Ok(l) }
}

fn name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c as u32 >= 0x80
}
fn name_char(c: char) -> bool {
    name_start(c) || c.is_ascii_digit() || c == '-'
}

impl Parser {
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

    fn list(&mut self, relative: bool, forgiving: bool) -> Res<List> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(());
        }
        let mut out = Vec::new();
        loop {
            self.ws();
            let start = self.i;
            match self.complex(relative) {
                Ok(c) if self.i >= self.s.len() || matches!(self.peek(0), Some(',' | ')')) => out.push(c),
                _ if forgiving => {
                    self.i = start;
                    self.skip_argument();
                }
                _ => return Err(()),
            }
            self.ws();
            if !self.eat(',') {
                break;
            }
        }
        self.depth -= 1;
        Ok(List(out))
    }

    /// Jumps over one invalid argument of `:is()` / `:where()`.
    fn skip_argument(&mut self) {
        let mut level = 0;
        while let Some(c) = self.peek(0) {
            match c {
                '(' | '[' => level += 1,
                ')' | ',' if level == 0 => return,
                ')' | ']' => level -= 1,
                '"' | '\'' => {
                    if self.string().is_err() {
                        self.i += 1;
                    }
                    continue;
                }
                _ => {}
            }
            self.i += 1;
        }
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

    fn complex(&mut self, relative: bool) -> Res<Complex> {
        let mut parts = Vec::new();
        let mut comb = Comb::Descendant;
        if relative {
            parts.push((Comb::Descendant, alloc::vec![Simple::Anchor]));
            comb = self.combinator().unwrap_or(Comb::Descendant);
        }
        loop {
            let c = self.compound()?;
            parts.push((comb, c));
            let space = self.ws();
            comb = match self.combinator() {
                Some(c) => c,
                None if space && !matches!(self.peek(0), None | Some(',' | ')')) => Comb::Descendant,
                None => return Ok(Complex(parts)),
            };
        }
    }

    fn compound(&mut self) -> Res<Vec<Simple>> {
        let mut out = Vec::new();
        if let Some(t) = self.type_selector()? {
            out.push(t);
        }
        let mut pseudo_element = false;
        loop {
            self.comments();
            match self.peek(0) {
                Some('#') if !pseudo_element => {
                    self.i += 1;
                    out.push(Simple::Id(self.ident()?));
                }
                Some('.') if !pseudo_element => {
                    self.i += 1;
                    out.push(Simple::Class(self.ident()?));
                }
                Some('[') if !pseudo_element => out.push(self.attribute()?),
                Some(':') => {
                    let (s, pe) = self.pseudo()?;
                    pseudo_element |= pe;
                    out.push(s);
                }
                _ => break,
            }
        }
        if out.is_empty() { Err(()) } else { Ok(out) }
    }

    /// `*`, `name`, `*|name`, `|name`; a named prefix is an error (nothing declares namespaces here).
    fn type_selector(&mut self) -> Res<Option<Simple>> {
        let bar = |p: &Self| p.peek(0) == Some('|') && p.peek(1) != Some('=') && p.peek(1) != Some('|');
        if bar(self) {
            self.i += 1;
            return Ok(Some(self.local(Ns::None)?));
        }
        if self.peek(0) == Some('*') {
            self.i += 1;
            if bar(self) {
                self.i += 1;
                return Ok(Some(self.local(Ns::Any)?));
            }
            return Ok(Some(Simple::Universal(Ns::Any)));
        }
        if !self.ident_ahead() {
            return Ok(None);
        }
        let n = self.name();
        if bar(self) { Err(()) } else { Ok(Some(Simple::Type(Ns::Any, n))) }
    }

    fn local(&mut self, ns: Ns) -> Res<Simple> {
        if self.eat('*') { Ok(Simple::Universal(ns)) } else { Ok(Simple::Type(ns, self.ident()?)) }
    }

    fn attribute(&mut self) -> Res<Simple> {
        self.i += 1;
        self.ws();
        let mut ns = Ns::None;
        if self.peek(0) == Some('*') {
            self.i += 1;
            if !self.eat('|') {
                return Err(());
            }
            ns = Ns::Any;
        } else if self.peek(0) == Some('|') {
            self.i += 1;
        }
        let name = self.ident()?;
        if self.peek(0) == Some('|') && self.peek(1) != Some('=') {
            return Err(());
        }
        self.ws();
        if self.eat(']') || self.i >= self.s.len() {
            return Ok(Simple::Attr { ns, name, op: AttrOp::Exists, value: String::new(), case: None });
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
            self.i += 1;
        }
        if !self.eat('=') {
            return Err(());
        }
        self.ws();
        let value = if matches!(self.peek(0), Some('"' | '\'')) { self.string()? } else { self.ident()? };
        self.ws();
        let mut case = None;
        if self.ident_ahead() {
            case = match self.name().as_str() {
                "i" | "I" => Some(false),
                "s" | "S" => Some(true),
                _ => return Err(()),
            };
            self.ws();
        }
        if self.eat(']') || self.i >= self.s.len() { Ok(Simple::Attr { ns, name, op, value, case }) } else { Err(()) }
    }

    /// The bool: this was a pseudo-element.
    fn pseudo(&mut self) -> Res<(Simple, bool)> {
        self.i += 1;
        if self.eat(':') {
            let n = self.ident()?.to_ascii_lowercase();
            if !PSEUDO_ELEMENTS.contains(&n.as_str()) && !n.starts_with("-webkit-") {
                return Err(());
            }
            if self.in_has {
                return Err(());
            }
            if self.eat('(') {
                self.skip_argument();
                self.close()?;
            }
            return Ok((Simple::Never, true));
        }
        let n = self.ident()?.to_ascii_lowercase();
        if self.eat('(') {
            self.ws();
            let s = match n.as_str() {
                "not" => Simple::Not(Box::new(self.list(false, false)?)),
                "is" | "where" | "-webkit-any" | "matches" if n != "matches" => Simple::Is(Box::new(self.forgiving()?)),
                "has" if !self.in_has => {
                    self.in_has = true;
                    let l = self.list(true, false);
                    self.in_has = false;
                    Simple::Has(Box::new(l?))
                }
                "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                    let (a, b) = self.nth()?;
                    let mut of = None;
                    if n.ends_with("child") && self.ws() && self.ident_ahead() {
                        if !self.name().eq_ignore_ascii_case("of") {
                            return Err(());
                        }
                        of = Some(Box::new(self.list(false, false)?));
                    }
                    Simple::Nth { a, b, of, last: n.contains("last"), same_type: n.ends_with("type") }
                }
                "lang" => {
                    let mut langs = Vec::new();
                    loop {
                        self.ws();
                        langs.push(if matches!(self.peek(0), Some('"' | '\'')) { self.string()? } else { self.ident()? });
                        self.ws();
                        if !self.eat(',') {
                            break;
                        }
                    }
                    Simple::Lang(langs)
                }
                "state" => {
                    let name = self.ident()?;
                    Simple::Mark(format!("state:{}", encoded(&name)))
                }
                "dir" => {
                    match self.ident()?.to_ascii_lowercase().as_str() {
                        "rtl" => Simple::Dir(true),
                        "ltr" => Simple::Dir(false),
                        _ => Simple::Never,
                    }
                }
                "host" | "host-context" => {
                    self.ws();
                    self.compound()?;
                    Simple::Never
                }
                _ => return Err(()),
            };
            self.close()?;
            return Ok((s, false));
        }
        let nth = |a, b, last, same_type| Simple::Nth { a, b, of: None, last, same_type };
        let s = match n.as_str() {
            "root" => Simple::Root,
            "empty" => Simple::Empty,
            "scope" => Simple::Scope,
            "first-child" => nth(0, 1, false, false),
            "last-child" => nth(0, 1, true, false),
            "first-of-type" => nth(0, 1, false, true),
            "last-of-type" => nth(0, 1, true, true),
            "only-child" => Simple::Only { same_type: false },
            "only-of-type" => Simple::Only { same_type: true },
            "link" | "any-link" => Simple::Link,
            "target" => Simple::Target,
            "checked" => Simple::Checked,
            "enabled" => Simple::Enabled,
            "disabled" => Simple::Disabled,
            "read-write" => Simple::ReadWrite(true),
            "read-only" => Simple::ReadWrite(false),
            "required" => Simple::Required(true),
            "optional" => Simple::Required(false),
            "placeholder-shown" => Simple::PlaceholderShown,
            "defined" => Simple::Defined,
            "focus" => Simple::Focus,
            "focus-visible" => Simple::FocusVisible,
            "focus-within" => Simple::FocusWithin,
            "hover" => Simple::Hover,
            "active" => Simple::Active,
            "popover-open" => Simple::Mark("popover-open".into()),
            "modal" => Simple::Mark("modal".into()),
            "fullscreen" => Simple::Mark("fullscreen".into()),
            "picture-in-picture" => Simple::Mark("picture-in-picture".into()),
            "open" => Simple::Open,
            "valid" | "invalid" | "in-range" | "out-of-range" | "user-valid" | "user-invalid" => Simple::Mark(n.as_str().into()),
            n if QUIET.contains(&n) || n.starts_with("-webkit-autofill") => Simple::Never,
            _ => return Err(()),
        };
        Ok((s, matches!(n.as_str(), "before" | "after" | "first-line" | "first-letter")))
    }

    fn forgiving(&mut self) -> Res<List> {
        self.ws();
        if matches!(self.peek(0), None | Some(')')) {
            return Ok(List(Vec::new()));
        }
        self.list(false, true)
    }

    /// `an+b`, `odd`, `even`.
    fn nth(&mut self) -> Res<(i32, i32)> {
        self.ws();
        let rest: String = self.s[self.i..].iter().take(4).collect::<String>().to_ascii_lowercase();
        for (w, v) in [("odd", (2, 1)), ("even", (2, 0))] {
            if rest.starts_with(w) && !self.peek(w.len()).is_some_and(name_char) {
                self.i += w.len();
                return Ok(v);
            }
        }
        let sign = |p: &mut Self| {
            if p.eat('-') {
                Some(-1)
            } else if p.eat('+') {
                Some(1)
            } else {
                None
            }
        };
        fn digits(p: &mut Parser) -> Option<i32> {
            let mut n: Option<i32> = None;
            while let Some(d) = p.peek(0).and_then(|c| c.to_digit(10)) {
                n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add(d as i32));
                p.i += 1;
            }
            n
        }
        let s = sign(self).unwrap_or(1);
        let n = digits(self);
        if !matches!(self.peek(0), Some('n' | 'N')) {
            return n.map(|n| (0, s * n)).ok_or(());
        }
        self.i += 1;
        let a = s * n.unwrap_or(1);
        // "n-3" is one token, "n - 3" three.
        let save = self.i;
        self.ws();
        let Some(s) = sign(self) else {
            self.i = save;
            if self.peek(0).is_some_and(name_char) {
                return Err(());
            }
            return Ok((a, 0));
        };
        self.ws();
        let b = digits(self).ok_or(())?;
        Ok((a, s * b))
    }
}

// ------------------------------------------------------------------ matching

/// Where the focus and the mouse are.
#[derive(Default)]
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
}

pub struct Ctx {
    /// What `:scope` means.
    pub scope: Option<Node>,
    /// What `:target` means.
    pub target: Option<Node>,
    pub focus: Rc<Focused>,
    anchor: Option<Node>,
}

impl Ctx {
    pub fn new(scope: Option<Node>, target: Option<Node>, focus: &Rc<Focused>) -> Self {
        Ctx { scope, target, focus: focus.clone(), anchor: None }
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
        self.0.iter().any(|c| c.matches(p, el, cx))
    }

    /// The specificity of the strongest selector of the list that fits `el` (Selectors 4, 17); `None` = none fits.
    pub(crate) fn weight<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> Option<(u32, u32, u32)> {
        self.0.iter().filter(|c| c.matches(p, el, cx)).map(Complex::weight).max()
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
    fn weight(&self) -> (u32, u32, u32) {
        let mut w = (0, 0, 0);
        for s in self.0.iter().flat_map(|c| &c.1) {
            let (a, b, c) = match s {
                Simple::Universal(_) | Simple::Never => (0, 0, 0),
                Simple::Type(..) => (0, 0, 1),
                Simple::Id(_) => (1, 0, 0),
                Simple::Not(l) | Simple::Is(l) | Simple::Has(l) => l.0.iter().map(Complex::weight).max().unwrap_or_default(),
                _ => (0, 1, 0),
            };
            w = (w.0 + a, w.1 + b, w.2 + c);
        }
        w
    }

    fn matches<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> bool {
        self.at(p, el, self.0.len() - 1, cx)
    }

    /// Does `el` match compound `i`, and everything to its left match around it?
    fn at<P: Pagina + ?Sized>(&self, p: &P, el: Node, i: usize, cx: &Ctx) -> bool {
        let Some((comb, simples)) = self.0.get(i) else { return false };
        if !simples.iter().all(|s| s.matches(p, el, cx)) {
            return false;
        }
        if i == 0 {
            return true;
        }
        match comb {
            Comb::Child => self.up(p, el).is_some_and(|x| self.at(p, x, i - 1, cx)),
            Comb::Next => prev_el(p, el).is_some_and(|x| self.at(p, x, i - 1, cx)),
            Comb::Descendant => {
                let mut m = self.up(p, el);
                while let Some(x) = m {
                    if self.at(p, x, i - 1, cx) {
                        return true;
                    }
                    m = self.up(p, x);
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

    /// The parent; a fragment or document counts only as `:scope` (a "virtual scoping root").
    fn up<P: Pagina + ?Sized>(&self, p: &P, el: Node) -> Option<Node> {
        p.parent(el)
    }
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

/// Is this option the one its `select` shows?
fn option_on<P: Pagina + ?Sized>(p: &P, el: Node) -> bool {
    let on = |o: Node| p.field_checked(o).unwrap_or_else(|| attr(p, o, "selected").is_some());
    let mut select = parent_el(p, el);
    if select.is_some_and(|x| p.local_name(x) == "optgroup") {
        select = select.and_then(|x| parent_el(p, x));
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
        return Some(parent_el(p, el).is_some_and(|x| p.local_name(x) == "optgroup" && attr(p, x, "disabled").is_some()));
    }
    if name == "optgroup" {
        return Some(false);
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
    fn matches<P: Pagina + ?Sized>(&self, p: &P, el: Node, cx: &Ctx) -> bool {
        if !is_element(p, el) {
            // A document or fragment can only be the scope or the anchor.
            return match self {
                Simple::Scope => cx.scope == Some(el),
                Simple::Anchor => cx.anchor == Some(el),
                _ => false,
            };
        }
        match self {
            Simple::Universal(ns) => *ns == Ns::Any || p.namespace(el).is_empty(),
            Simple::Type(ns, name) => {
                if *ns == Ns::None && !p.namespace(el).is_empty() {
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
            Simple::Attr { ns, name, op, value, case } => {
                let html = is_html_el(p, el);
                for i in 0..p.attr_count(el) {
                    let Some(a) = p.attr_at(el, i) else { break };
                    if *ns == Ns::None && !a.ns.is_empty() {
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
            Simple::Is(l) => l.matches(p, el, cx),
            Simple::Has(l) => {
                let inner = Ctx { scope: cx.scope, target: cx.target, focus: cx.focus.clone(), anchor: Some(el) };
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
                    m = parent_el(p, x);
                }
                // The page itself may say it: `<meta http-equiv=content-language>`.
                let page = if lang.is_none() { page_language(p, el) } else { None };
                let Some(lang) = lang.or(page.as_deref()).filter(|l| !l.is_empty()) else { return false };
                ranges.iter().any(|r| {
                    let r = r.strip_prefix("*-").unwrap_or(r);
                    r == "*" || (!r.is_empty() && lang.get(..r.len()).is_some_and(|h| h.eq_ignore_ascii_case(r)) && matches!(lang.as_bytes().get(r.len()), None | Some(b'-')))
                })
            }
            Simple::Dir(rtl) => right_to_left(p, el) == *rtl,
            Simple::Target => cx.target == Some(el),
            Simple::Link => p.namespace(el) == HTML_NS && matches!(p.local_name(el), "a" | "area") && attr(p, el, "href").is_some(),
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
                (editable || field) == *want
            }
            Simple::Required(want) => {
                p.namespace(el) == HTML_NS && matches!(p.local_name(el), "input" | "select" | "textarea") && attr(p, el, "required").is_some() == *want
            }
            Simple::PlaceholderShown => {
                matches!(p.local_name(el), "input" | "textarea") && attr(p, el, "placeholder").is_some() && attr(p, el, "value").is_none_or(str::is_empty)
            }
            Simple::Open => p.namespace(el) == HTML_NS && matches!(p.local_name(el), "details" | "dialog") && attr(p, el, "open").is_some(),
            Simple::Defined => !(p.namespace(el) == HTML_NS && (p.local_name(el).contains('-') || attr(p, el, "is").is_some())) || marked(p, el, "defined"),
            Simple::Hover => cx.focus.over.contains(&el),
            Simple::Active => cx.focus.pressed.contains(&el),
            Simple::Focus => cx.focus.at == Some(el) || cx.focus.hosts.contains(&(el, true)),
            Simple::FocusVisible => cx.focus.visible && (cx.focus.at == Some(el) || cx.focus.hosts.contains(&(el, true))),
            Simple::FocusWithin => {
                cx.focus.at.into_iter().chain(cx.focus.hosts.iter().map(|h| h.0)).any(|x| {
                    let mut n = Some(x);
                    while let Some(x) = n {
                        if x == el {
                            return true;
                        }
                        n = p.parent(x);
                    }
                    false
                })
            }
            Simple::Mark(w) => marked(p, el, w),
            Simple::Never => false,
        }
    }
}

/// `:has()`: one relative selector, looked for below or after the anchor.
fn has<P: Pagina + ?Sized>(p: &P, anchor: Node, c: &Complex, cx: &Ctx) -> bool {
    let sideways = matches!(c.0.get(1), Some((Comb::Next | Comb::Later, _)));
    if !sideways {
        let mut n = next_in_tree(p, anchor, anchor);
        while let Some(x) = n {
            if is_element(p, x) && c.matches(p, x, cx) {
                return true;
            }
            n = next_in_tree(p, x, anchor);
        }
        return false;
    }
    let deep = c.0.iter().skip(2).any(|(k, _)| matches!(k, Comb::Descendant | Comb::Child));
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
        m = parent_el(p, x);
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
