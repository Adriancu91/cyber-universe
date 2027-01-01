//! The lexer (ECMA-262 clause 12, "ECMAScript Language: Lexical Grammar").
//!
//! The parser drives it: `/` always comes out as a punctuator, and the parser asks for a rescan as a regular
//! expression literal (`rescan_regex`) where the grammar allows one; after `}` closing a template substitution
//! the parser asks for `rescan_template`.

use core::cell::{Cell, OnceCell};
use crate::unicode_tables::{ID_CONTINUE, ID_START, SPACE_SEPARATOR};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Eof,
    /// IdentifierName (keywords included); `escaped` = written with `\u` escapes.
    Ident { name: String, escaped: bool },
    /// `#name`
    Private(String),
    /// Punctuator.
    P(&'static str),
    /// NumericLiteral; `legacy` = legacy octal (`010`) or non-octal decimal (`08`) literal, forbidden in strict code.
    Num { value: f64, legacy: bool },
    /// BigInt literal, as its decimal digits.
    BigInt(String),
    /// StringLiteral; `legacy_escape` = contains `\0`-`\7` octal or `\8` / `\9`, forbidden in strict code.
    Str { value: Vec<u16>, legacy_escape: bool },
    /// Template piece: `cooked` is `None` when it has an invalid escape (allowed only in tagged templates).
    Template { cooked: Option<Vec<u16>>, raw: Vec<u16>, tail: bool },
    Regex { body: Vec<u16>, flags: String },
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub start: usize,
    pub end: usize,
    /// A line terminator came between the previous token and this one.
    pub nl_before: bool,
}

#[derive(Clone, Debug)]
pub struct LexError {
    pub msg: &'static str,
    pub pos: usize,
}

/// Source text as code points. A surrogate without its pair (possible only in text made by a program: `eval`,
/// `Function`) is kept as U+FFFD in `chars` and as itself in `lone`.
#[derive(Default)]
pub struct Source {
    pub chars: Vec<char>,
    lone: BTreeMap<usize, u16>,
    /// The address it came from; none = our own code, which errors do not show.
    pub name: OnceCell<Rc<str>>,
    /// The line of its own file on which it begins (an inline script), counted from 0.
    pub first_line: Cell<u32>,
    /// What the host wants to find again about the script it came from (`Engine::set_script_tag`); code made from text
    /// has that of the code that made it.
    pub tag: Cell<u32>,
    /// The functions in it are the browser's own (a prelude): a script that asks for their text gets what it gets for native ones.
    pub native: Cell<bool>,
    /// Made from a text by a script (`eval`, `new Function`): it has the address of that script, but its places are its own.
    pub evaluated: Cell<bool>,
    /// The address the text gives itself (`//# sourceURL=…`), shown in stacks and reports instead of `name`.
    pub shown: OnceCell<Rc<str>>,
    /// Where each line begins; made when the first error asks.
    lines: OnceCell<Vec<u32>>,
}

impl Source {
    /// Line and column, from 1.
    pub fn line_col(&self, pos: u32) -> (u32, u32) {
        let lines = self.lines.get_or_init(|| {
            let mut l = alloc::vec![0];
            for (i, c) in self.chars.iter().enumerate() {
                if is_line_terminator(*c) && !(*c == '\r' && self.chars.get(i + 1) == Some(&'\n')) {
                    l.push(i as u32 + 1);
                }
            }
            l
        });
        let n = lines.partition_point(|s| *s <= pos).max(1);
        (self.first_line.get() + n as u32, pos - lines.get(n - 1).copied().unwrap_or(0) + 1)
    }
    /// The address to show for it: its own `//# sourceURL=`, else where it came from.
    pub fn shown_name(&self) -> Option<&str> {
        self.shown.get().or(self.name.get()).map(|n| &**n)
    }
    /// Takes the last `//# sourceURL=…` (or `//@ …`) comment of a text made by a script as its shown address.
    pub fn find_source_url(&self) {
        let c = &self.chars;
        let key: Vec<char> = "sourceURL=".chars().collect();
        let mut found: Option<String> = None;
        let mut i = 0;
        while i + 4 + key.len() <= c.len() {
            if c[i] == '/' && c[i + 1] == '/' && (c[i + 2] == '#' || c[i + 2] == '@') && (c[i + 3] == ' ' || c[i + 3] == '\t') && c[i + 4..].starts_with(&key) {
                let from = i + 4 + key.len();
                let mut to = from;
                while to < c.len() && !c[to].is_whitespace() && c[to] != '"' && c[to] != '\'' {
                    to += 1;
                }
                if to > from {
                    found = Some(c[from..to].iter().collect());
                }
                i = to;
            } else {
                i += 1;
            }
        }
        if let Some(u) = found {
            let _ = self.shown.set(u.as_str().into());
        }
    }
    /// Says where the text comes from (once).
    pub fn called(&self, name: &str) {
        if !name.is_empty() {
            let _ = self.name.set(name.into());
        }
    }
    /// The code point at `i`, lone surrogates included.
    pub fn code_at(&self, i: usize) -> u32 {
        match self.chars.get(i) {
            Some('\u{FFFD}') => self.lone.get(&i).map_or(0xFFFD, |u| *u as u32),
            Some(c) => *c as u32,
            None => 0,
        }
    }
    /// The text of a span, as UTF-16.
    pub fn units(&self, from: usize, to: usize) -> Vec<u16> {
        let mut out = Vec::new();
        for i in from..to.min(self.chars.len()) {
            push_utf16(&mut out, self.code_at(i));
        }
        out
    }
}

/// Only its length: syntax trees print it once per function.
impl core::fmt::Debug for Source {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "Source({})", self.chars.len())
    }
}

impl core::ops::Deref for Source {
    type Target = Vec<char>;
    fn deref(&self) -> &Vec<char> {
        &self.chars
    }
}

impl From<&str> for Source {
    fn from(s: &str) -> Source {
        // One place for all of it (never fewer bytes than characters); each run of ASCII found eight bytes at a time
        // and copied in one loop (part 325).
        let mut chars = Vec::with_capacity(s.len());
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let mut end = i;
            while let Some(&w) = b.get(end..end + 8).and_then(|c| <&[u8; 8]>::try_from(c).ok()) {
                if u64::from_le_bytes(w) & 0x8080_8080_8080_8080 != 0 {
                    break;
                }
                end += 8;
            }
            while b.get(end).is_some_and(|&x| x < 0x80) {
                end += 1;
            }
            let run = b.get(i..end).unwrap_or(&[]);
            chars.extend(run.iter().map(|&x| char::from(x)));
            i = end;
            if let Some(c) = s.get(i..).and_then(|t| t.chars().next()) {
                chars.push(c);
                i += c.len_utf8();
            }
        }
        Source { chars, ..Source::default() }
    }
}

impl From<&[u16]> for Source {
    fn from(u: &[u16]) -> Source {
        let mut s = Source::default();
        for c in char::decode_utf16(u.iter().copied()) {
            s.chars.push(match c {
                Ok(c) => c,
                Err(e) => {
                    s.lone.insert(s.chars.len(), e.unpaired_surrogate());
                    '\u{FFFD}'
                }
            });
        }
        s
    }
}

pub struct Lexer {
    pub src: Rc<Source>,
    pub pos: usize,
    pub module: bool,
}

/// After this word, can an operand start (so that a `/` begins a regular expression)? Keywords that take an
/// operand after them; any other name ends one.
fn word_wants_operand(w: &[char]) -> bool {
    // ("return", "typeof", "instanceof", "in", "of", "new", "delete", "void", "throw", "case", "do", "else", "yield",
    // "await", "extends", by their first letter.)
    let words: &[&str] = match w.first() {
        Some('r') => &["return"],
        Some('t') => &["typeof", "throw"],
        Some('i') => &["in", "instanceof"],
        Some('o') => &["of"],
        Some('n') => &["new"],
        Some('d') => &["do", "delete"],
        Some('v') => &["void"],
        Some('c') => &["case"],
        Some('e') => &["else", "extends"],
        Some('y') => &["yield"],
        Some('a') => &["await"],
        _ => return false,
    };
    words.iter().any(|k| k.len() == w.len() && k.chars().zip(w.iter()).all(|(a, &b)| a == b))
}

pub fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

pub fn is_whitespace(c: char) -> bool {
    // The only ASCII space separator is the space itself (no search of the table for it).
    if c.is_ascii() {
        return matches!(c, ' ' | '\t' | '\u{000B}' | '\u{000C}');
    }
    c == '\u{FEFF}' || in_table(SPACE_SEPARATOR, c)
}

fn in_table(t: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    t.binary_search_by(|&(a, b)| {
        if b < c {
            core::cmp::Ordering::Less
        } else if a > c {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    })
    .is_ok()
}

pub fn is_id_start(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphabetic() || c == '$' || c == '_';
    }
    in_table(ID_START, c)
}

pub fn is_id_part(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '$' || c == '_';
    }
    c == '\u{200C}' || c == '\u{200D}' || in_table(ID_CONTINUE, c)
}

/// Appends a code point as UTF-16.
pub fn push_utf16(out: &mut Vec<u16>, cp: u32) {
    if cp >= 0x10000 {
        let v = cp - 0x10000;
        out.push(0xD800 | (v >> 10) as u16);
        out.push(0xDC00 | (v & 0x3FF) as u16);
    } else {
        out.push(cp as u16);
    }
}

/// The punctuators that begin with `c`, the longest first (all of them are ASCII).
fn puncts(c: char) -> &'static [&'static str] {
    match c {
        '{' => &["{"],
        '}' => &["}"],
        '(' => &["("],
        ')' => &[")"],
        '[' => &["["],
        ']' => &["]"],
        ';' => &[";"],
        ',' => &[","],
        ':' => &[":"],
        '~' => &["~"],
        '.' => &["...", "."],
        '=' => &["===", "=>", "==", "="],
        '!' => &["!==", "!=", "!"],
        '+' => &["++", "+=", "+"],
        '-' => &["--", "-=", "-"],
        '*' => &["**=", "*=", "**", "*"],
        '/' => &["/=", "/"],
        '%' => &["%=", "%"],
        '&' => &["&&=", "&&", "&=", "&"],
        '|' => &["||=", "||", "|=", "|"],
        '^' => &["^=", "^"],
        '<' => &["<<=", "<=", "<<", "<"],
        '>' => &[">>>=", ">>=", ">>>", ">=", ">>", ">"],
        '?' => &["??=", "??", "?.", "?"],
        _ => &[],
    }
}

impl Lexer {
    pub fn new(source: impl Into<Source>, module: bool) -> Self {
        Lexer { src: Rc::new(source.into()), pos: 0, module }
    }

    fn peek(&self, off: usize) -> Option<char> {
        self.src.get(self.pos + off).copied()
    }

    fn err<T>(&self, msg: &'static str) -> Result<T, LexError> {
        Err(LexError { msg, pos: self.pos })
    }

    /// Skips whitespace and comments; returns whether a line terminator was crossed.
    fn skip_trivia(&mut self) -> Result<bool, LexError> {
        let mut nl = false;
        // Hashbang comment, only at the very start of the source.
        if self.pos == 0 && self.peek(0) == Some('#') && self.peek(1) == Some('!') {
            self.skip_line();
        }
        let mut line_start = self.pos == 0;
        loop {
            let Some(c) = self.peek(0) else { break };
            if is_line_terminator(c) {
                nl = true;
                line_start = true;
                self.pos += 1;
            } else if is_whitespace(c) {
                self.pos += 1;
            } else if c == '/' && self.peek(1) == Some('/') {
                self.skip_line();
            } else if c == '/' && self.peek(1) == Some('*') {
                self.pos += 2;
                loop {
                    match self.peek(0) {
                        None => return self.err("unterminated comment"),
                        Some('*') if self.peek(1) == Some('/') => {
                            self.pos += 2;
                            break;
                        }
                        Some(c) => {
                            if is_line_terminator(c) {
                                nl = true;
                                line_start = true;
                            }
                            self.pos += 1;
                        }
                    }
                }
            } else if !self.module && c == '<' && self.peek(1) == Some('!') && self.peek(2) == Some('-') && self.peek(3) == Some('-') {
                // Annex B: HTML-like opening comment.
                self.skip_line();
            } else if !self.module && (line_start || nl) && c == '-' && self.peek(1) == Some('-') && self.peek(2) == Some('>') {
                // Annex B: HTML-like closing comment at the start of a line.
                self.skip_line();
            } else {
                break;
            }
        }
        Ok(nl)
    }

    /// `skip_trivia` for the skipping of a body (its answer is not needed): the usual spaces and comments looked at
    /// here; anything else (letters past ASCII, `<` and `-`, which may begin HTML-like comments) by `skip_trivia`,
    /// from where this began (part 363).
    fn skip_trivia_plain(&mut self) -> Option<()> {
        let from = self.pos;
        let s: &[char] = &self.src.chars;
        let mut i = from;
        loop {
            match s.get(i) {
                Some(' ' | '\t' | '\n' | '\r') => i += 1,
                Some('/') if s.get(i + 1) == Some(&'/') => {
                    i += 2;
                    loop {
                        match s.get(i) {
                            None | Some('\n' | '\r') => break,
                            Some(c) if !c.is_ascii() => return self.trivia_from(from),
                            Some(_) => i += 1,
                        }
                    }
                }
                Some('/') if s.get(i + 1) == Some(&'*') => {
                    i += 2;
                    loop {
                        match s.get(i) {
                            None => return None,
                            Some('*') if s.get(i + 1) == Some(&'/') => {
                                i += 2;
                                break;
                            }
                            Some(c) if !c.is_ascii() => return self.trivia_from(from),
                            Some(_) => i += 1,
                        }
                    }
                }
                Some(c) if c.is_ascii() && !matches!(c, '<' | '-' | '\u{000B}' | '\u{000C}' | '#') => break,
                None => break,
                Some(_) => return self.trivia_from(from),
            }
        }
        self.pos = i;
        Some(())
    }

    fn trivia_from(&mut self, from: usize) -> Option<()> {
        self.pos = from;
        self.skip_trivia().ok().map(|_| ())
    }

    fn skip_line(&mut self) {
        while let Some(c) = self.peek(0) {
            if is_line_terminator(c) {
                break;
            }
            self.pos += 1;
        }
    }

    pub fn next(&mut self) -> Result<Token, LexError> {
        let nl = self.skip_trivia()?;
        let start = self.pos;
        let tok = self.scan()?;
        Ok(Token { tok, start, end: self.pos, nl_before: nl })
    }

    fn scan(&mut self) -> Result<Tok, LexError> {
        let Some(c) = self.peek(0) else { return Ok(Tok::Eof) };
        if c.is_ascii_digit() || (c == '.' && self.peek(1).is_some_and(|d| d.is_ascii_digit())) {
            return self.number();
        }
        if c == '"' || c == '\'' {
            return self.string(c);
        }
        if c == '`' {
            self.pos += 1;
            return self.template();
        }
        if c == '#' {
            self.pos += 1;
            let first = self.peek(0);
            if first.is_some_and(|c| is_id_start(c) || c == '\\') {
                let (name, _) = self.ident_name()?;
                return Ok(Tok::Private(name));
            }
            return self.err("invalid character '#'");
        }
        if is_id_start(c) || c == '\\' {
            let (name, escaped) = self.ident_name()?;
            return Ok(Tok::Ident { name, escaped });
        }
        if let Some(p) = self.punctuator(c) {
            self.pos += p.len();
            return Ok(Tok::P(p));
        }
        if c == '@' {
            return self.err("decorators (proposal, not in ECMA-262)");
        }
        self.err("invalid character")
    }

    fn punctuator(&self, c: char) -> Option<&'static str> {
        puncts(c).iter().copied().find(|p| {
            // `a?.5:b` is a conditional.
            p.bytes().enumerate().skip(1).all(|(i, b)| self.peek(i) == Some(b as char)) && !(*p == "?." && self.peek(2).is_some_and(|d| d.is_ascii_digit()))
        })
    }

    /// Reads `\uXXXX` or `\u{X...}` (the backslash already at `pos`); returns the code point.
    fn unicode_escape(&mut self) -> Result<u32, LexError> {
        if self.peek(0) != Some('\\') || self.peek(1) != Some('u') {
            return self.err("invalid escape in identifier");
        }
        self.pos += 2;
        self.unicode_escape_body().ok_or(LexError { msg: "invalid Unicode escape", pos: self.pos })
    }

    /// After `\u`: `XXXX` or `{X...}`.
    fn unicode_escape_body(&mut self) -> Option<u32> {
        if self.peek(0) == Some('{') {
            self.pos += 1;
            let mut v: u32 = 0;
            let mut n = 0;
            while let Some(d) = self.peek(0).and_then(|c| c.to_digit(16)) {
                v = v.checked_mul(16)?.checked_add(d)?;
                if v > 0x10FFFF {
                    return None;
                }
                n += 1;
                self.pos += 1;
            }
            if n == 0 || self.peek(0) != Some('}') {
                return None;
            }
            self.pos += 1;
            Some(v)
        } else {
            let mut v = 0;
            for _ in 0..4 {
                let d = self.peek(0)?.to_digit(16)?;
                v = v * 16 + d;
                self.pos += 1;
            }
            Some(v)
        }
    }

    fn ident_name(&mut self) -> Result<(String, bool), LexError> {
        let mut escaped = false;
        // Nearly every name is plain ASCII: its characters are taken at once.
        let rest = self.src.get(self.pos..).unwrap_or(&[]);
        let n = rest.iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$')).count();
        let n = if rest.first().is_some_and(|c| c.is_ascii_digit()) { 0 } else { n };
        let mut name = String::with_capacity(n);
        name.extend(&rest[..n]);
        self.pos += n;
        let mut first = n == 0;
        loop {
            let Some(c) = self.peek(0) else { break };
            let ch = if c == '\\' {
                escaped = true;
                let cp = self.unicode_escape()?;
                let Some(ch) = char::from_u32(cp) else { return self.err("invalid identifier escape") };
                let ok = if first { is_id_start(ch) } else { is_id_part(ch) };
                if !ok {
                    return self.err("invalid identifier escape");
                }
                ch
            } else {
                let ok = if first { is_id_start(c) } else { is_id_part(c) };
                if !ok {
                    break;
                }
                self.pos += 1;
                c
            };
            name.push(ch);
            first = false;
        }
        Ok((name, escaped))
    }

    fn number(&mut self) -> Result<Tok, LexError> {
        let c0 = self.peek(0).unwrap_or('0');
        let c1 = self.peek(1).map(|c| c.to_ascii_lowercase());
        let mut legacy = false;
        let tok = if c0 == '0' && matches!(c1, Some('x') | Some('o') | Some('b')) {
            let radix = match c1 {
                Some('x') => 16,
                Some('o') => 8,
                _ => 2,
            };
            self.pos += 2;
            let digits = self.digits(radix, true)?;
            if digits.is_empty() {
                return self.err("missing digits after radix prefix");
            }
            if self.peek(0) == Some('n') {
                self.pos += 1;
                Tok::BigInt(radix_to_decimal(&digits, radix))
            } else {
                Tok::Num { value: radix_to_f64(&digits, radix), legacy: false }
            }
        } else if c0 == '0' && self.peek(1).is_some_and(|c| c.is_ascii_digit()) {
            // Legacy octal (0777) or non-octal decimal (089) literal.
            legacy = true;
            self.pos += 1;
            let mut ds = String::new();
            while let Some(c) = self.peek(0).filter(|c| c.is_ascii_digit()) {
                ds.push(c);
                self.pos += 1;
            }
            if self.peek(0) == Some('_') {
                return self.err("numeric separator not allowed here");
            }
            if ds.chars().all(|c| c < '8') {
                Tok::Num { value: radix_to_f64(&ds, 8), legacy }
            } else {
                // NonOctalDecimalIntegerLiteral: may continue as a decimal with fraction / exponent.
                let mut text = String::from("0");
                text.push_str(&ds);
                if self.peek(0) == Some('.') {
                    self.pos += 1;
                    text.push('.');
                    text.push_str(&self.digits(10, true)?);
                }
                self.exponent(&mut text)?;
                Tok::Num { value: text.parse::<f64>().unwrap_or(f64::NAN), legacy }
            }
        } else {
            if c0 == '0' && self.peek(1) == Some('_') {
                return self.err("numeric separator not allowed after leading 0");
            }
            let mut text = String::new();
            let mut int_part = true;
            if c0 != '.' {
                text.push_str(&self.digits(10, true)?);
            }
            let mut is_int = true;
            if self.peek(0) == Some('.') {
                is_int = false;
                int_part = false;
                self.pos += 1;
                text.push('.');
                if self.peek(0) == Some('_') {
                    return self.err("numeric separator not allowed here");
                }
                text.push_str(&self.digits(10, true)?);
            }
            if self.exponent(&mut text)? {
                is_int = false;
            }
            let _ = int_part;
            if is_int && self.peek(0) == Some('n') {
                self.pos += 1;
                let t = text.trim_start_matches('0');
                Tok::BigInt(if t.is_empty() { "0".into() } else { t.into() })
            } else {
                if text.starts_with('.') {
                    text.insert(0, '0');
                }
                if text.ends_with('.') {
                    text.push('0');
                }
                Tok::Num { value: text.parse::<f64>().unwrap_or(f64::NAN), legacy: false }
            }
        };
        let _ = legacy;
        // The source character right after a numeric literal must not be an IdentifierStart or a digit.
        if let Some(c) = self.peek(0) {
            if is_id_start(c) || c.is_ascii_digit() || c == '\\' {
                return self.err("identifier starts immediately after numeric literal");
            }
        }
        Ok(tok)
    }

    /// Reads an exponent part if present; returns whether there was one.
    fn exponent(&mut self, text: &mut String) -> Result<bool, LexError> {
        if !matches!(self.peek(0), Some('e') | Some('E')) {
            return Ok(false);
        }
        self.pos += 1;
        text.push('e');
        if let Some(s @ ('+' | '-')) = self.peek(0) {
            text.push(s);
            self.pos += 1;
        }
        let d = self.digits(10, true)?;
        if d.is_empty() {
            return self.err("missing exponent");
        }
        text.push_str(&d);
        Ok(true)
    }

    /// Digits in `radix`, with numeric separators (`1_000`) checked; returns them without separators.
    fn digits(&mut self, radix: u32, separators: bool) -> Result<String, LexError> {
        let mut s = String::new();
        let mut last_sep = false;
        loop {
            match self.peek(0) {
                Some('_') if separators => {
                    if s.is_empty() || last_sep {
                        return self.err("numeric separator not allowed here");
                    }
                    last_sep = true;
                    self.pos += 1;
                }
                Some(c) if c.is_digit(radix) => {
                    s.push(c);
                    last_sep = false;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        if last_sep {
            return self.err("numeric separator not allowed here");
        }
        Ok(s)
    }

    fn string(&mut self, quote: char) -> Result<Tok, LexError> {
        self.pos += 1;
        let mut out = Vec::new();
        let mut legacy = false;
        loop {
            let Some(c) = self.peek(0) else { return self.err("unterminated string") };
            if c == quote {
                self.pos += 1;
                break;
            }
            if c == '\n' || c == '\r' {
                return self.err("unterminated string");
            }
            if c == '\\' {
                self.pos += 1;
                match self.escape(false)? {
                    Esc::Value(cp) => push_utf16(&mut out, cp),
                    Esc::Legacy(cp) => {
                        legacy = true;
                        push_utf16(&mut out, cp)
                    }
                    Esc::LineContinuation => {}
                    Esc::Invalid(msg) => return self.err(msg),
                }
                continue;
            }
            push_utf16(&mut out, self.src.code_at(self.pos));
            self.pos += 1;
        }
        Ok(Tok::Str { value: out, legacy_escape: legacy })
    }

    /// Reads an escape sequence after the backslash. In templates, legacy octal escapes are invalid.
    fn escape(&mut self, template: bool) -> Result<Esc, LexError> {
        let Some(c) = self.peek(0) else { return self.err("unterminated string") };
        self.pos += 1;
        Ok(match c {
            'b' => Esc::Value(8),
            't' => Esc::Value(9),
            'n' => Esc::Value(10),
            'v' => Esc::Value(11),
            'f' => Esc::Value(12),
            'r' => Esc::Value(13),
            '\r' => {
                if self.peek(0) == Some('\n') {
                    self.pos += 1;
                }
                Esc::LineContinuation
            }
            '\n' | '\u{2028}' | '\u{2029}' => Esc::LineContinuation,
            'x' => {
                let h = self.peek(0).and_then(|c| c.to_digit(16));
                let l = self.peek(1).and_then(|c| c.to_digit(16));
                match (h, l) {
                    (Some(h), Some(l)) => {
                        self.pos += 2;
                        Esc::Value(h * 16 + l)
                    }
                    _ => Esc::Invalid("invalid hexadecimal escape"),
                }
            }
            'u' => match self.unicode_escape_body() {
                Some(v) => Esc::Value(v),
                None => Esc::Invalid("invalid Unicode escape"),
            },
            '0' if !self.peek(0).is_some_and(|d| d.is_ascii_digit()) => Esc::Value(0),
            '0'..='7' => {
                if template {
                    return Ok(Esc::Invalid("octal escape in template"));
                }
                // LegacyOctalEscapeSequence: up to three octal digits, value <= 0o377.
                let mut v = c.to_digit(8).unwrap_or(0);
                let max_digits = if c <= '3' { 2 } else { 1 };
                for _ in 0..max_digits {
                    match self.peek(0).and_then(|d| d.to_digit(8)) {
                        Some(d) => {
                            v = v * 8 + d;
                            self.pos += 1;
                        }
                        None => break,
                    }
                }
                Esc::Legacy(v)
            }
            '8' | '9' => {
                if template {
                    return Ok(Esc::Invalid("\\8 or \\9 in template"));
                }
                Esc::Legacy(c as u32)
            }
            _ => Esc::Value(self.src.code_at(self.pos - 1)),
        })
    }

    /// Reads a template piece after `` ` `` or after the `}` ending a substitution.
    fn template(&mut self) -> Result<Tok, LexError> {
        let mut cooked: Option<Vec<u16>> = Some(Vec::new());
        let mut raw = Vec::new();
        loop {
            let Some(c) = self.peek(0) else { return self.err("unterminated template") };
            if c == '`' {
                self.pos += 1;
                return Ok(Tok::Template { cooked, raw, tail: true });
            }
            if c == '$' && self.peek(1) == Some('{') {
                self.pos += 2;
                return Ok(Tok::Template { cooked, raw, tail: false });
            }
            if c == '\\' {
                let start = self.pos;
                self.pos += 1;
                let e = self.escape(true)?;
                if let Esc::Invalid(_) = e {
                    cooked = None;
                    // Skip like the TemplateCharacter / NotEscapeSequence grammar does: the raw text keeps it.
                }
                // Raw: the source text of the escape, with CR / CRLF normalized to LF.
                let mut i = start;
                while i < self.pos {
                    let ch = self.src[i];
                    if ch == '\r' {
                        raw.push(b'\n' as u16);
                        if self.src.get(i + 1) == Some(&'\n') && i + 1 < self.pos {
                            i += 1;
                        }
                    } else {
                        push_utf16(&mut raw, self.src.code_at(i));
                    }
                    i += 1;
                }
                if let Some(ck) = cooked.as_mut() {
                    match e {
                        Esc::Value(cp) | Esc::Legacy(cp) => push_utf16(ck, cp),
                        _ => {}
                    }
                }
                continue;
            }
            let cp = self.src.code_at(self.pos);
            self.pos += 1;
            let cp = if c == '\r' {
                if self.peek(0) == Some('\n') {
                    self.pos += 1;
                }
                '\n' as u32
            } else {
                cp
            };
            push_utf16(&mut raw, cp);
            if let Some(ck) = cooked.as_mut() {
                push_utf16(ck, cp);
            }
        }
    }

    /// Skips a function body whose `{` is already read, without making tokens: braces are counted, strings,
    /// templates, comments and regular expressions passed over (a `/` is a regular expression where an operand
    /// may start, guessed from the token before it). Only for code known to be valid (the browser's own, checked by
    /// its tests): it is read for real at the first call (`parser::lazy_body`), which checks that it ends here.
    /// Returns the place of the closing `}` (and stops there); `None` = not skipped (something it does not pass
    /// over: private names, legacy literals in strict code, an invalid escape in a template), `pos` is then anywhere.
    /// `names` becomes true when the body holds the word `arguments` or `eval` (or a name written with escapes).
    pub fn skip_body(&mut self, strict: bool, names: &mut bool) -> Option<usize> {
        // Open braces: true = a template substitution `${`.
        let mut open: Vec<bool> = alloc::vec![false];
        let mut operand = true;
        loop {
            self.skip_trivia_plain()?;
            let start = self.pos;
            let c = self.peek(0)?;
            if c.is_ascii_alphabetic() || c == '_' || c == '$' || (!c.is_ascii() && is_id_start(c)) || c == '\\' {
                let rest = self.src.get(start..).unwrap_or(&[]);
                let n = rest.iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$')).count();
                let plain = rest.get(n).is_none_or(|&d| d.is_ascii() && d != '\\');
                if plain && n > 0 {
                    self.pos += n;
                } else {
                    self.ident_name().ok()?;
                    *names = true;
                }
                let w = self.src.get(start..self.pos).unwrap_or(&[]);
                if matches!(w.len(), 4 | 9) && (w.iter().copied().eq("eval".chars()) || w.iter().copied().eq("arguments".chars())) {
                    *names = true;
                }
                operand = word_wants_operand(w);
                continue;
            }
            if c.is_ascii_digit() || (c == '.' && self.peek(1).is_some_and(|d| d.is_ascii_digit())) {
                // (A plain decimal integer, `0` alone or without a leading `0`, nothing glued after it: skipped as it is.)
                let rest = self.src.get(start..).unwrap_or(&[]);
                let n = rest.iter().take_while(|d| d.is_ascii_digit()).count();
                let after = rest.get(n).copied();
                let plain = n > 0 && (n == 1 || c != '0') && after.is_none_or(|d| d.is_ascii() && !(d.is_ascii_alphanumeric() || matches!(d, '.' | '_' | '$' | '\\')));
                if plain {
                    self.pos += n;
                    operand = false;
                    continue;
                }
                if let Tok::Num { legacy: true, .. } = self.number().ok()? {
                    if strict {
                        return None;
                    }
                }
                operand = false;
                continue;
            }
            match c {
                '"' | '\'' => {
                    self.pos += 1;
                    loop {
                        let d = self.peek(0)?;
                        self.pos += 1;
                        if d == c {
                            break;
                        }
                        if d == '\n' || d == '\r' {
                            return None;
                        }
                        if d == '\\' {
                            let e = self.peek(0)?;
                            if strict && e.is_ascii_digit() && !(e == '0' && !self.peek(1).is_some_and(|f| f.is_ascii_digit())) {
                                return None;
                            }
                            self.pos += if e == '\r' && self.peek(1) == Some('\n') { 2 } else { 1 };
                        }
                    }
                    operand = false;
                }
                '`' => {
                    self.pos += 1;
                    let Tok::Template { cooked, tail, .. } = self.template().ok()? else { return None };
                    cooked.as_ref()?;
                    if !tail {
                        open.push(true);
                    }
                    operand = tail.then_some(false).unwrap_or(true);
                }
                '#' | '@' => return None,
                // (Always one sign alone, whatever follows.)
                '(' | '[' | ',' | ';' | ':' | '~' => {
                    self.pos += 1;
                    operand = true;
                }
                ')' | ']' => {
                    self.pos += 1;
                    operand = false;
                }
                '{' => {
                    self.pos += 1;
                    open.push(false);
                    operand = true;
                }
                '}' => {
                    if open.pop()? {
                        let Ok(Token { tok: Tok::Template { cooked, tail, .. }, .. }) = self.rescan_template(start) else { return None };
                        cooked.as_ref()?;
                        if !tail {
                            open.push(true);
                        }
                        operand = !tail;
                        continue;
                    }
                    if open.is_empty() {
                        self.pos = start;
                        return Some(start);
                    }
                    self.pos += 1;
                    operand = true;
                }
                '/' if operand => {
                    self.rescan_regex(start, false).ok()?;
                    operand = false;
                }
                _ => {
                    let p = self.punctuator(c)?;
                    self.pos += p.len();
                    operand = !matches!(p, ")" | "]" | "++" | "--");
                }
            }
        }
    }

    /// Rescans from `start` (which holds `}`) as a TemplateMiddle / TemplateTail.
    pub fn rescan_template(&mut self, start: usize) -> Result<Token, LexError> {
        self.pos = start + 1;
        let tok = self.template()?;
        Ok(Token { tok, start, end: self.pos, nl_before: false })
    }

    /// Rescans from `start` (which holds `/` or `/=`) as a RegularExpressionLiteral.
    pub fn rescan_regex(&mut self, start: usize, nl_before: bool) -> Result<Token, LexError> {
        self.pos = start + 1;
        let mut in_class = false;
        loop {
            let Some(c) = self.peek(0) else { return self.err("unterminated regular expression") };
            if is_line_terminator(c) {
                return self.err("unterminated regular expression");
            }
            self.pos += 1;
            if c == '\\' {
                let Some(n) = self.peek(0) else { return self.err("unterminated regular expression") };
                if is_line_terminator(n) {
                    return self.err("unterminated regular expression");
                }
                self.pos += 1;
                continue;
            }
            if c == '[' {
                in_class = true;
            } else if c == ']' {
                in_class = false;
            } else if c == '/' && !in_class {
                break;
            }
        }
        let body = self.src.units(start + 1, self.pos - 1);
        let mut flags = String::new();
        while let Some(c) = self.peek(0) {
            if c == '\\' {
                return self.err("escape in regular expression flags");
            }
            if !is_id_part(c) {
                break;
            }
            flags.push(c);
            self.pos += 1;
        }
        Ok(Token { tok: Tok::Regex { body, flags }, start, end: self.pos, nl_before })
    }
}

enum Esc {
    Value(u32),
    Legacy(u32),
    LineContinuation,
    Invalid(&'static str),
}

/// Exact value of an integer written in a power-of-two (or octal) radix, rounded to nearest-even like the
/// standard's MV rounding; for radix 10 strings use `str::parse`.
fn radix_to_f64(digits: &str, radix: u32) -> f64 {
    let bits_per = match radix {
        2 => 1,
        8 => 3,
        16 => 4,
        _ => 0,
    };
    if bits_per == 0 {
        return digits.parse::<f64>().unwrap_or(f64::NAN);
    }
    // Collect the binary digits, most significant first, without leading zeros.
    let mut bits: Vec<u8> = Vec::new();
    for c in digits.chars() {
        let d = c.to_digit(radix).unwrap_or(0);
        for i in (0..bits_per).rev() {
            let b = ((d >> i) & 1) as u8;
            if bits.is_empty() && b == 0 {
                continue;
            }
            bits.push(b);
        }
    }
    if bits.is_empty() {
        return 0.0;
    }
    if bits.len() > 1100 {
        return f64::INFINITY;
    }
    if bits.len() <= 53 {
        let mut v: u64 = 0;
        for b in &bits {
            v = (v << 1) | (*b as u64);
        }
        return v as f64;
    }
    let mut mant: u64 = 0;
    for b in &bits[..53] {
        mant = (mant << 1) | (*b as u64);
    }
    let rest = &bits[53..];
    let half = rest[0] == 1;
    let sticky = rest[1..].iter().any(|b| *b == 1);
    if half && (sticky || mant & 1 == 1) {
        mant += 1;
    }
    let shift = rest.len() as i32;
    // mant < 2^54 here, so `mant as f64` is exact; multiply by 2^shift exactly.
    let mut v = mant as f64;
    let mut s = shift;
    while s > 0 {
        let step = s.min(60);
        v *= (1u64 << step) as f64;
        s -= step;
    }
    v
}

/// Converts digits in a radix to a decimal digit string (for BigInt literals).
fn radix_to_decimal(digits: &str, radix: u32) -> String {
    // Little-endian base 10^9 limbs.
    let mut limbs: Vec<u32> = Vec::new();
    for c in digits.chars() {
        let d = c.to_digit(radix).unwrap_or(0) as u64;
        let mut carry = d;
        for l in limbs.iter_mut() {
            let v = (*l as u64) * (radix as u64) + carry;
            *l = (v % 1_000_000_000) as u32;
            carry = v / 1_000_000_000;
        }
        while carry > 0 {
            limbs.push((carry % 1_000_000_000) as u32);
            carry /= 1_000_000_000;
        }
    }
    if limbs.is_empty() {
        return "0".into();
    }
    let mut s = String::new();
    for (i, l) in limbs.iter().rev().enumerate() {
        let part = alloc::format!("{l}");
        if i > 0 {
            for _ in part.len()..9 {
                s.push('0');
            }
        }
        s.push_str(&part);
    }
    s
}
