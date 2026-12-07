//! The CSS tokenizer, written from CSS Syntax Level 3 §4 ("Tokenization").
//! Kept from the older drafts because the public tests expect them: the unicode-range token and the
//! attribute-matching tokens (`~=`, `|=`, `^=`, `$=`, `*=`, `||`).

use alloc::{string::String, vec::Vec};

#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    pub value: f64,
    /// True for the "integer" type (no fraction, no exponent in the source).
    pub int: bool,
    /// The number as written (sign, digits, fraction, exponent).
    pub repr: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Ident(String),
    Function(String),
    AtKeyword(String),
    /// `#name`; the flag is the "id" type (the name would start an identifier).
    Hash(String, bool),
    Str(String),
    BadString,
    Url(String),
    BadUrl,
    Delim(char),
    Number(Number),
    Percentage(Number),
    Dimension(Number, String),
    UnicodeRange(u32, u32),
    IncludeMatch,
    DashMatch,
    PrefixMatch,
    SuffixMatch,
    SubstringMatch,
    Column,
    Whitespace,
    Cdo,
    Cdc,
    Colon,
    Semicolon,
    Comma,
    OpenSquare,
    CloseSquare,
    OpenParen,
    CloseParen,
    OpenCurly,
    CloseCurly,
    /// Only with `Tokenizer::markers`: the input ended inside a string ("eof-in-string") or url ("eof-in-url").
    EofError(&'static str),
}

/// Tokenizes a whole style sheet (or a style attribute).
pub fn tokenize(css: &str) -> Vec<Token> {
    Tokenizer::new(css).run()
}

pub struct Tokenizer {
    s: Vec<char>,
    i: usize,
    /// Emit `Token::EofError` after a string or url cut short by the end of the input (for the tests).
    pub markers: bool,
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}
fn is_hex(c: char) -> bool {
    c.is_ascii_hexdigit()
}
fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n')
}
fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c as u32 >= 0x80
}
fn is_name(c: char) -> bool {
    is_name_start(c) || is_digit(c) || c == '-'
}
fn non_printable(c: char) -> bool {
    matches!(c as u32, 0..=8 | 0xB | 0xE..=0x1F | 0x7F)
}

impl Tokenizer {
    pub fn new(css: &str) -> Tokenizer {
        // Preprocessing (§3.3): CR LF, CR and FF become LF; NUL becomes U+FFFD.
        let mut s = Vec::with_capacity(css.len());
        let mut it = css.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                '\r' => {
                    if it.peek() == Some(&'\n') {
                        it.next();
                    }
                    s.push('\n');
                }
                '\x0C' => s.push('\n'),
                '\0' => s.push('\u{FFFD}'),
                c => s.push(c),
            }
        }
        Tokenizer { s, i: 0, markers: false }
    }

    fn at(&self, k: usize) -> Option<char> {
        self.s.get(self.i + k).copied()
    }
    fn c(&self, k: usize) -> char {
        self.at(k).unwrap_or('\0')
    }

    fn valid_escape(&self, k: usize) -> bool {
        self.at(k) == Some('\\') && self.at(k + 1) != Some('\n')
    }

    fn starts_ident(&self, k: usize) -> bool {
        match self.at(k) {
            Some('-') => self.at(k + 1).is_some_and(|c| is_name_start(c) || c == '-') || self.valid_escape(k + 1),
            Some(c) if is_name_start(c) => true,
            Some('\\') => self.valid_escape(k),
            _ => false,
        }
    }

    fn starts_number(&self, k: usize) -> bool {
        match self.at(k) {
            Some('+' | '-') => is_digit(self.c(k + 1)) || (self.c(k + 1) == '.' && is_digit(self.c(k + 2))),
            Some('.') => is_digit(self.c(k + 1)),
            Some(c) => is_digit(c),
            None => false,
        }
    }

    pub fn run(mut self) -> Vec<Token> {
        let mut out = Vec::new();
        while let Some(t) = self.next_token(&mut out) {
            out.push(t);
        }
        out
    }

    /// The escaped code point; the backslash is already consumed.
    fn escape(&mut self) -> char {
        let Some(c) = self.at(0) else { return '\u{FFFD}' };
        self.i += 1;
        if !is_hex(c) {
            return c;
        }
        let mut v = c.to_digit(16).unwrap_or(0);
        let mut n = 1;
        while n < 6 && self.at(0).is_some_and(is_hex) {
            v = v * 16 + self.c(0).to_digit(16).unwrap_or(0);
            self.i += 1;
            n += 1;
        }
        if self.at(0).is_some_and(is_ws) {
            self.i += 1;
        }
        if v == 0 {
            return '\u{FFFD}';
        }
        char::from_u32(v).unwrap_or('\u{FFFD}')
    }

    fn name(&mut self) -> String {
        let mut out = String::new();
        loop {
            match self.at(0) {
                Some(c) if is_name(c) => {
                    out.push(c);
                    self.i += 1;
                }
                Some('\\') if self.valid_escape(0) => {
                    self.i += 1;
                    out.push(self.escape());
                }
                _ => return out,
            }
        }
    }

    fn number(&mut self) -> Number {
        let mut repr = String::new();
        let mut int = true;
        if matches!(self.c(0), '+' | '-') {
            repr.push(self.c(0));
            self.i += 1;
        }
        let digits = |t: &mut Tokenizer, r: &mut String| {
            while t.at(0).is_some_and(is_digit) {
                r.push(t.c(0));
                t.i += 1;
            }
        };
        digits(self, &mut repr);
        if self.c(0) == '.' && is_digit(self.c(1)) {
            repr.push('.');
            self.i += 1;
            digits(self, &mut repr);
            int = false;
        }
        if matches!(self.c(0), 'e' | 'E') && (is_digit(self.c(1)) || (matches!(self.c(1), '+' | '-') && is_digit(self.c(2)))) {
            repr.push(self.c(0));
            repr.push(self.c(1));
            self.i += 2;
            digits(self, &mut repr);
            int = false;
        }
        let value = repr.parse::<f64>().unwrap_or(0.0);
        Number { value, int, repr }
    }

    fn numeric(&mut self) -> Token {
        let n = self.number();
        if self.starts_ident(0) {
            let unit = self.name();
            Token::Dimension(n, unit)
        } else if self.c(0) == '%' {
            self.i += 1;
            Token::Percentage(n)
        } else {
            Token::Number(n)
        }
    }

    fn string(&mut self, quote: char, out: &mut Vec<Token>) -> Token {
        let mut v = String::new();
        loop {
            match self.at(0) {
                None => {
                    if self.markers {
                        out.push(Token::Str(v));
                        return Token::EofError("eof-in-string");
                    }
                    return Token::Str(v);
                }
                Some(c) if c == quote => {
                    self.i += 1;
                    return Token::Str(v);
                }
                Some('\n') => return Token::BadString,
                Some('\\') => {
                    self.i += 1;
                    match self.at(0) {
                        None => {}
                        Some('\n') => self.i += 1,
                        Some(_) => v.push(self.escape()),
                    }
                }
                Some(c) => {
                    v.push(c);
                    self.i += 1;
                }
            }
        }
    }

    fn bad_url_rest(&mut self) {
        loop {
            match self.at(0) {
                None => return,
                Some(')') => {
                    self.i += 1;
                    return;
                }
                Some('\\') if self.valid_escape(0) => {
                    self.i += 1;
                    self.escape();
                }
                Some(_) => self.i += 1,
            }
        }
    }

    fn url(&mut self, out: &mut Vec<Token>) -> Token {
        let mut v = String::new();
        while self.at(0).is_some_and(is_ws) {
            self.i += 1;
        }
        loop {
            match self.at(0) {
                Some(')') => {
                    self.i += 1;
                    return Token::Url(v);
                }
                None => {
                    if self.markers {
                        out.push(Token::Url(v));
                        return Token::EofError("eof-in-url");
                    }
                    return Token::Url(v);
                }
                Some(c) if is_ws(c) => {
                    while self.at(0).is_some_and(is_ws) {
                        self.i += 1;
                    }
                    match self.at(0) {
                        Some(')') => {
                            self.i += 1;
                            return Token::Url(v);
                        }
                        None => {
                            if self.markers {
                                out.push(Token::Url(v));
                                return Token::EofError("eof-in-url");
                            }
                            return Token::Url(v);
                        }
                        _ => {
                            self.bad_url_rest();
                            return Token::BadUrl;
                        }
                    }
                }
                Some('"' | '\'' | '(') => {
                    self.bad_url_rest();
                    return Token::BadUrl;
                }
                Some(c) if non_printable(c) => {
                    self.bad_url_rest();
                    return Token::BadUrl;
                }
                Some('\\') => {
                    if self.valid_escape(0) {
                        self.i += 1;
                        v.push(self.escape());
                    } else {
                        self.bad_url_rest();
                        return Token::BadUrl;
                    }
                }
                Some(c) => {
                    v.push(c);
                    self.i += 1;
                }
            }
        }
    }

    fn ident_like(&mut self, out: &mut Vec<Token>) -> Token {
        let name = self.name();
        if self.c(0) != '(' || self.at(0).is_none() {
            return Token::Ident(name);
        }
        self.i += 1;
        if name.eq_ignore_ascii_case("url") {
            while self.at(0).is_some_and(is_ws) && self.at(1).is_some_and(is_ws) {
                self.i += 1;
            }
            let q = |c: Option<char>| matches!(c, Some('"' | '\''));
            if q(self.at(0)) || (self.at(0).is_some_and(is_ws) && q(self.at(1))) {
                return Token::Function(name);
            }
            return self.url(out);
        }
        Token::Function(name)
    }

    fn unicode_range(&mut self) -> Token {
        // "u+" already checked and consumed.
        let mut start = 0u32;
        let mut n = 0;
        while n < 6 && self.at(0).is_some_and(is_hex) {
            start = start * 16 + self.c(0).to_digit(16).unwrap_or(0);
            self.i += 1;
            n += 1;
        }
        let mut end = start;
        let mut q = false;
        while n < 6 && self.at(0) == Some('?') {
            start *= 16;
            end = end * 16 + 15;
            self.i += 1;
            n += 1;
            q = true;
        }
        if q {
            return Token::UnicodeRange(start, end);
        }
        if self.c(0) == '-' && is_hex(self.c(1)) {
            self.i += 1;
            end = 0;
            let mut m = 0;
            while m < 6 && self.at(0).is_some_and(is_hex) {
                end = end * 16 + self.c(0).to_digit(16).unwrap_or(0);
                self.i += 1;
                m += 1;
            }
        }
        Token::UnicodeRange(start, end)
    }

    fn next_token(&mut self, out: &mut Vec<Token>) -> Option<Token> {
        // Comments.
        while self.c(0) == '/' && self.c(1) == '*' {
            self.i += 2;
            loop {
                match self.at(0) {
                    None => break,
                    Some('*') if self.c(1) == '/' => {
                        self.i += 2;
                        break;
                    }
                    _ => self.i += 1,
                }
            }
        }
        let c = self.at(0)?;
        if is_ws(c) {
            while self.at(0).is_some_and(is_ws) {
                self.i += 1;
            }
            return Some(Token::Whitespace);
        }
        if is_digit(c) {
            return Some(self.numeric());
        }
        if matches!(c, 'u' | 'U') && self.c(1) == '+' && (is_hex(self.c(2)) || self.c(2) == '?') {
            self.i += 2;
            return Some(self.unicode_range());
        }
        if is_name_start(c) {
            return Some(self.ident_like(out));
        }
        let pair = |t: &mut Tokenizer, yes: Token| {
            if t.c(1) == '=' {
                t.i += 2;
                yes
            } else {
                t.i += 1;
                Token::Delim(c)
            }
        };
        let t = match c {
            '"' | '\'' => {
                self.i += 1;
                self.string(c, out)
            }
            '#' => {
                if self.at(1).is_some_and(is_name) || self.valid_escape(1) {
                    self.i += 1;
                    let id = self.starts_ident(0);
                    Token::Hash(self.name(), id)
                } else {
                    self.i += 1;
                    Token::Delim('#')
                }
            }
            '$' => pair(self, Token::SuffixMatch),
            '*' => pair(self, Token::SubstringMatch),
            '^' => pair(self, Token::PrefixMatch),
            '~' => pair(self, Token::IncludeMatch),
            '|' => {
                if self.c(1) == '|' {
                    self.i += 2;
                    Token::Column
                } else {
                    pair(self, Token::DashMatch)
                }
            }
            '(' | ')' | '[' | ']' | '{' | '}' | ',' | ':' | ';' => {
                self.i += 1;
                match c {
                    '(' => Token::OpenParen,
                    ')' => Token::CloseParen,
                    '[' => Token::OpenSquare,
                    ']' => Token::CloseSquare,
                    '{' => Token::OpenCurly,
                    '}' => Token::CloseCurly,
                    ',' => Token::Comma,
                    ':' => Token::Colon,
                    _ => Token::Semicolon,
                }
            }
            '+' | '.' if self.starts_number(0) => self.numeric(),
            '-' if self.starts_number(0) => self.numeric(),
            '-' if self.c(1) == '-' && self.c(2) == '>' => {
                self.i += 3;
                Token::Cdc
            }
            '-' if self.starts_ident(0) => self.ident_like(out),
            '<' if self.c(1) == '!' && self.c(2) == '-' && self.c(3) == '-' => {
                self.i += 4;
                Token::Cdo
            }
            '@' if self.starts_ident(1) => {
                self.i += 1;
                Token::AtKeyword(self.name())
            }
            '\\' if self.valid_escape(0) => self.ident_like(out),
            _ => {
                self.i += 1;
                Token::Delim(c)
            }
        };
        Some(t)
    }
}
