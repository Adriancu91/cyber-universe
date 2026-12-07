//! The CSS parser, written from CSS Syntax Level 3 §5 ("Parsing"): component values, rules, declarations.
//! Entry points follow the standard's "parse a ..." algorithms; lists keep an `Item::Error` where something
//! was invalid, so callers (and the tests) can see what was dropped.

use super::tokenizer::{Token, Tokenizer};
use alloc::{string::String, vec::Vec};

#[derive(Clone, Debug, PartialEq)]
pub enum Cv {
    Token(Token),
    Function(String, Vec<Cv>),
    /// A simple block; the char is the opening bracket: '{', '[' or '('.
    Block(char, Vec<Cv>),
}

impl Cv {
    pub fn is_ws(&self) -> bool {
        matches!(self, Cv::Token(Token::Whitespace))
    }
    pub fn ident(&self) -> Option<&str> {
        match self {
            Cv::Token(Token::Ident(s)) => Some(s),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AtRule {
    pub name: String,
    pub prelude: Vec<Cv>,
    pub block: Option<Vec<Cv>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QualifiedRule {
    pub prelude: Vec<Cv>,
    pub block: Vec<Cv>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub value: Vec<Cv>,
    pub important: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    At(AtRule),
    Qualified(QualifiedRule),
    Decl(Declaration),
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    Invalid,
    ExtraInput,
}

/// A cursor over tokens.
struct P {
    t: Vec<Token>,
    i: usize,
}

fn closing(open: &Token) -> Option<(char, Token)> {
    match open {
        Token::OpenCurly => Some(('{', Token::CloseCurly)),
        Token::OpenSquare => Some(('[', Token::CloseSquare)),
        Token::OpenParen => Some(('(', Token::CloseParen)),
        _ => None,
    }
}

impl P {
    fn new(css: &str, markers: bool) -> P {
        let mut tk = Tokenizer::new(css);
        tk.markers = markers;
        P { t: tk.run(), i: 0 }
    }
    fn peek(&self) -> Option<&Token> {
        self.t.get(self.i)
    }
    fn skip_ws(&mut self) {
        while self.peek() == Some(&Token::Whitespace) {
            self.i += 1;
        }
    }

    fn component_value(&mut self) -> Option<Cv> {
        let t = self.t.get(self.i)?.clone();
        self.i += 1;
        if let Some((c, close)) = closing(&t) {
            return Some(Cv::Block(c, self.until(&close)));
        }
        if let Token::Function(name) = t {
            return Some(Cv::Function(name, self.until(&Token::CloseParen)));
        }
        Some(Cv::Token(t))
    }

    /// Component values up to (and consuming) `close`, or to the end of the input.
    fn until(&mut self, close: &Token) -> Vec<Cv> {
        let mut v = Vec::new();
        loop {
            match self.peek() {
                None => return v,
                Some(t) if t == close => {
                    self.i += 1;
                    return v;
                }
                _ => v.extend(self.component_value()),
            }
        }
    }

    /// Component values up to a top-level `;` (not consumed) or the end.
    fn until_semicolon(&mut self) -> Vec<Cv> {
        let mut v = Vec::new();
        while let Some(t) = self.peek() {
            if *t == Token::Semicolon {
                break;
            }
            v.extend(self.component_value());
        }
        v
    }

    fn at_rule(&mut self) -> AtRule {
        let Some(Token::AtKeyword(name)) = self.t.get(self.i).cloned() else { unreachable!() };
        self.i += 1;
        let mut prelude = Vec::new();
        loop {
            match self.peek() {
                None => return AtRule { name, prelude, block: None },
                Some(Token::Semicolon) => {
                    self.i += 1;
                    return AtRule { name, prelude, block: None };
                }
                Some(Token::OpenCurly) => {
                    self.i += 1;
                    let block = self.until(&Token::CloseCurly);
                    return AtRule { name, prelude, block: Some(block) };
                }
                _ => prelude.extend(self.component_value()),
            }
        }
    }

    /// A qualified rule; None (a parse error) when the input ends before its block, or, when `nested`, at a `;`.
    fn qualified_rule(&mut self, nested: bool) -> Option<QualifiedRule> {
        let mut prelude = Vec::new();
        loop {
            match self.peek() {
                None => return None,
                Some(Token::Semicolon) if nested => {
                    self.i += 1;
                    return None;
                }
                Some(Token::OpenCurly) => {
                    self.i += 1;
                    let block = self.until(&Token::CloseCurly);
                    return Some(QualifiedRule { prelude, block });
                }
                _ => prelude.extend(self.component_value()),
            }
        }
    }

    fn rule_list(&mut self, top_level: bool) -> Vec<Item> {
        let mut out = Vec::new();
        loop {
            match self.peek() {
                None => return out,
                Some(Token::Whitespace) => self.i += 1,
                Some(Token::Cdo | Token::Cdc) if top_level => self.i += 1,
                Some(Token::AtKeyword(_)) => out.push(Item::At(self.at_rule())),
                _ => out.push(self.qualified_rule(false).map_or(Item::Error, Item::Qualified)),
            }
        }
    }
}

/// "Consume a declaration" over a list of component values starting with an ident.
fn declaration(cvs: Vec<Cv>) -> Option<Declaration> {
    let mut it = cvs.into_iter();
    let name = match it.next() {
        Some(Cv::Token(Token::Ident(n))) => n,
        _ => return None,
    };
    let mut rest: Vec<Cv> = it.collect();
    let colon = rest.iter().position(|c| !c.is_ws())?;
    if rest[colon] != Cv::Token(Token::Colon) {
        return None;
    }
    let mut value = rest.split_off(colon + 1);
    let mut important = false;
    let mut nonws = value.iter().enumerate().rev().filter(|(_, c)| !c.is_ws());
    if let (Some((_, last)), Some((bang, prev))) = (nonws.next(), nonws.next())
        && last.ident().is_some_and(|s| s.eq_ignore_ascii_case("important"))
        && *prev == Cv::Token(Token::Delim('!'))
    {
        value.truncate(bang);
        important = true;
    }
    Some(Declaration { name, value, important })
}

/// Parse a stylesheet: the top-level rules (CDO / CDC ignored between them).
pub fn parse_stylesheet(css: &str) -> Vec<Item> {
    P::new(css, false).rule_list(true)
}

/// Parse a list of rules (as inside `@media { ... }`).
pub fn parse_rule_list(css: &str) -> Vec<Item> {
    P::new(css, false).rule_list(false)
}

/// Parse a rule: exactly one at-rule or qualified rule.
pub fn parse_rule(css: &str) -> Result<Item, ParseError> {
    let mut p = P::new(css, false);
    p.skip_ws();
    let r = match p.peek() {
        None => return Err(ParseError::Empty),
        Some(Token::AtKeyword(_)) => Item::At(p.at_rule()),
        _ => Item::Qualified(p.qualified_rule(false).ok_or(ParseError::Invalid)?),
    };
    p.skip_ws();
    if p.peek().is_some() {
        return Err(ParseError::ExtraInput);
    }
    Ok(r)
}

fn decl_list(p: &mut P) -> Vec<Item> {
    let mut out = Vec::new();
    loop {
        match p.peek() {
            None => return out,
            Some(Token::Whitespace | Token::Semicolon) => p.i += 1,
            Some(Token::AtKeyword(_)) => out.push(Item::At(p.at_rule())),
            Some(Token::Ident(_)) => {
                let cvs = p.until_semicolon();
                out.push(declaration(cvs).map_or(Item::Error, Item::Decl));
            }
            _ => {
                p.until_semicolon();
                out.push(Item::Error);
            }
        }
    }
}

/// Parse a list of declarations (a `style` attribute, or a rule's block contents without nesting).
pub fn parse_declaration_list(css: &str) -> Vec<Item> {
    decl_list(&mut P::new(css, false))
}

/// The same over component values already parsed (a qualified rule's block).
pub fn declarations_of(block: &[Cv]) -> Vec<Declaration> {
    let mut p = P { t: Vec::new(), i: 0 };
    flatten(block, &mut p.t);
    decl_list(&mut p).into_iter().filter_map(|i| if let Item::Decl(d) = i { Some(d) } else { None }).collect()
}

/// The rules inside an at-rule's block (`@media { ... }`).
pub fn rules_of(block: &[Cv]) -> Vec<Item> {
    let mut p = P { t: Vec::new(), i: 0 };
    flatten(block, &mut p.t);
    p.rule_list(false)
}

/// Turns component values back into tokens (used to re-parse a block's contents).
fn flatten(cvs: &[Cv], out: &mut Vec<Token>) {
    for c in cvs {
        match c {
            Cv::Token(t) => out.push(t.clone()),
            Cv::Function(n, inner) => {
                out.push(Token::Function(n.clone()));
                flatten(inner, out);
                out.push(Token::CloseParen);
            }
            Cv::Block(b, inner) => {
                let (o, c) = match b {
                    '{' => (Token::OpenCurly, Token::CloseCurly),
                    '[' => (Token::OpenSquare, Token::CloseSquare),
                    _ => (Token::OpenParen, Token::CloseParen),
                };
                out.push(o);
                flatten(inner, out);
                out.push(c);
            }
        }
    }
}

/// Parse a block's contents (CSS Nesting): declarations, at-rules and nested qualified rules.
pub fn parse_block_contents(css: &str) -> Vec<Item> {
    let mut p = P::new(css, false);
    let mut out = Vec::new();
    loop {
        match p.peek() {
            None => return out,
            Some(Token::Whitespace | Token::Semicolon) => p.i += 1,
            Some(Token::AtKeyword(_)) => out.push(Item::At(p.at_rule())),
            Some(t) => {
                if matches!(t, Token::Ident(_)) {
                    let start = p.i;
                    let cvs = p.until_semicolon();
                    if let Some(d) = declaration(cvs)
                        && !d.value.iter().any(|c| matches!(c, Cv::Block('{', _)))
                    {
                        out.push(Item::Decl(d));
                        continue;
                    }
                    p.i = start;
                }
                out.push(p.qualified_rule(true).map_or(Item::Error, Item::Qualified));
            }
        }
    }
}

/// Parse a declaration: the whole input is one `name: value`.
pub fn parse_declaration(css: &str) -> Result<Declaration, ParseError> {
    let mut p = P::new(css, false);
    p.skip_ws();
    match p.peek() {
        None => return Err(ParseError::Empty),
        Some(Token::Ident(_)) => {}
        _ => return Err(ParseError::Invalid),
    }
    let mut cvs = Vec::new();
    while let Some(c) = p.component_value() {
        cvs.push(c);
    }
    declaration(cvs).ok_or(ParseError::Invalid)
}

/// Parse a component value: exactly one, whitespace around it allowed.
pub fn parse_component_value(css: &str) -> Result<Cv, ParseError> {
    parse_component_value_with(css, false)
}

pub fn parse_component_value_with(css: &str, markers: bool) -> Result<Cv, ParseError> {
    let mut p = P::new(css, markers);
    p.skip_ws();
    let c = p.component_value().ok_or(ParseError::Empty)?;
    p.skip_ws();
    if p.peek().is_some() {
        return Err(ParseError::ExtraInput);
    }
    Ok(c)
}

/// Parse a list of component values (the whole input).
pub fn parse_component_values(css: &str) -> Vec<Cv> {
    parse_component_values_with(css, false)
}

/// The same; `markers` adds `Token::EofError` where a string or url was cut by the end (for the tests).
pub fn parse_component_values_with(css: &str, markers: bool) -> Vec<Cv> {
    let mut p = P::new(css, markers);
    let mut v = Vec::new();
    while let Some(c) = p.component_value() {
        v.push(c);
    }
    v
}
