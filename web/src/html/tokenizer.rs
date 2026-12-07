//! The HTML tokenizer of the WHATWG HTML standard (section "Tokenization"), state by state. The tree builder drives it:
//! it switches the state for RCDATA / RAWTEXT / script data / PLAINTEXT elements, tells it the last start tag and
//! whether CDATA sections are allowed (foreign content).
//!
//! The input is preprocessed as the standard says (CR LF and lone CR become LF). Characters come out in runs
//! (`Token::Chars`); every other token comes out at once, so a state switch by the tree builder applies to the very
//! next character. Parse errors are only counted: the standard says how to go on after each one.

use super::entities::{ENTITIES, LONGEST};
use alloc::{string::String, vec::Vec};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Attr {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tag {
    pub name: String,
    pub attrs: Vec<Attr>,
    pub self_closing: bool,
}

impl Tag {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.name == name).map(|a| a.value.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Doctype {
    pub name: Option<String>,
    pub public_id: Option<String>,
    pub system_id: Option<String>,
    pub force_quirks: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    Doctype(Doctype),
    StartTag(Tag),
    EndTag(Tag),
    Comment(String),
    Chars(String),
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Data,
    RcData,
    RawText,
    ScriptData,
    PlainText,
    TagOpen,
    EndTagOpen,
    TagName,
    RcDataLessThan,
    RcDataEndTagOpen,
    RcDataEndTagName,
    RawTextLessThan,
    RawTextEndTagOpen,
    RawTextEndTagName,
    ScriptDataLessThan,
    ScriptDataEndTagOpen,
    ScriptDataEndTagName,
    ScriptDataEscapeStart,
    ScriptDataEscapeStartDash,
    ScriptDataEscaped,
    ScriptDataEscapedDash,
    ScriptDataEscapedDashDash,
    ScriptDataEscapedLessThan,
    ScriptDataEscapedEndTagOpen,
    ScriptDataEscapedEndTagName,
    ScriptDataDoubleEscapeStart,
    ScriptDataDoubleEscaped,
    ScriptDataDoubleEscapedDash,
    ScriptDataDoubleEscapedDashDash,
    ScriptDataDoubleEscapedLessThan,
    ScriptDataDoubleEscapeEnd,
    BeforeAttrName,
    AttrName,
    AfterAttrName,
    BeforeAttrValue,
    AttrValueDouble,
    AttrValueSingle,
    AttrValueUnquoted,
    AfterAttrValueQuoted,
    SelfClosingStartTag,
    BogusComment,
    MarkupDeclarationOpen,
    CommentStart,
    CommentStartDash,
    Comment,
    CommentLessThan,
    CommentLessThanBang,
    CommentLessThanBangDash,
    CommentLessThanBangDashDash,
    CommentEndDash,
    CommentEnd,
    CommentEndBang,
    Doctype,
    BeforeDoctypeName,
    DoctypeName,
    AfterDoctypeName,
    AfterDoctypePublicKeyword,
    BeforeDoctypePublicId,
    DoctypePublicIdDouble,
    DoctypePublicIdSingle,
    AfterDoctypePublicId,
    BetweenDoctypePublicAndSystem,
    AfterDoctypeSystemKeyword,
    BeforeDoctypeSystemId,
    DoctypeSystemIdDouble,
    DoctypeSystemIdSingle,
    AfterDoctypeSystemId,
    BogusDoctype,
    CdataSection,
    CdataSectionBracket,
    CdataSectionEnd,
    CharRef,
    NamedCharRef,
    AmbiguousAmpersand,
    NumericCharRef,
    HexCharRefStart,
    DecimalCharRefStart,
    HexCharRef,
    DecimalCharRef,
    NumericCharRefEnd,
}

pub struct Tokenizer {
    input: Vec<char>,
    pos: usize,
    pub state: State,
    return_state: State,
    /// The tree builder sets it: the adjusted current node is not an HTML element (CDATA sections are allowed).
    pub allow_cdata: bool,
    /// The name of the last start tag emitted (for "an appropriate end tag token").
    pub last_start_tag: String,
    chars: String,
    out: Option<Token>,
    tag: Tag,
    is_end: bool,
    attr: Attr,
    comment: String,
    doctype: Doctype,
    buf: String,
    code: u32,
    pub errors: usize,
    done: bool,
}

const REPLACEMENT: char = '\u{FFFD}';

fn is_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0C' | ' ')
}

/// The standard's input stream preprocessing: CR LF -> LF, lone CR -> LF.
fn preprocess(s: &str) -> Vec<char> {
    let mut v = Vec::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\r' {
            if it.peek() == Some(&'\n') {
                it.next();
            }
            v.push('\n');
        } else {
            v.push(c);
        }
    }
    v
}

/// The Windows-1252 meanings of the C1 controls, as numeric character references must map them.
fn c1_replacement(code: u32) -> Option<u32> {
    Some(match code {
        0x80 => 0x20AC,
        0x82 => 0x201A,
        0x83 => 0x0192,
        0x84 => 0x201E,
        0x85 => 0x2026,
        0x86 => 0x2020,
        0x87 => 0x2021,
        0x88 => 0x02C6,
        0x89 => 0x2030,
        0x8A => 0x0160,
        0x8B => 0x2039,
        0x8C => 0x0152,
        0x8E => 0x017D,
        0x91 => 0x2018,
        0x92 => 0x2019,
        0x93 => 0x201C,
        0x94 => 0x201D,
        0x95 => 0x2022,
        0x96 => 0x2013,
        0x97 => 0x2014,
        0x98 => 0x02DC,
        0x99 => 0x2122,
        0x9A => 0x0161,
        0x9B => 0x203A,
        0x9C => 0x0153,
        0x9E => 0x017E,
        0x9F => 0x0178,
        _ => return None,
    })
}

/// The value of the named character reference `name` (with its `;` if it has one).
pub fn entity(name: &str) -> Option<&'static str> {
    ENTITIES.binary_search_by(|(k, _)| k.as_bytes().cmp(name.as_bytes())).ok().map(|i| ENTITIES[i].1)
}

impl Tokenizer {
    pub fn new(html: &str) -> Tokenizer {
        Tokenizer {
            input: preprocess(html),
            pos: 0,
            state: State::Data,
            return_state: State::Data,
            allow_cdata: false,
            last_start_tag: String::new(),
            chars: String::new(),
            out: None,
            tag: Tag::default(),
            is_end: false,
            attr: Attr::default(),
            comment: String::new(),
            doctype: Doctype::default(),
            buf: String::new(),
            code: 0,
            errors: 0,
            done: false,
        }
    }

    /// The next token; `Token::Eof` once the input is over (and again after that).
    pub fn next_token(&mut self) -> Token {
        loop {
            if !self.chars.is_empty() && (self.out.is_some() || self.done) {
                return Token::Chars(core::mem::take(&mut self.chars));
            }
            if let Some(t) = self.out.take() {
                return t;
            }
            if self.done {
                return Token::Eof;
            }
            self.step();
        }
    }

    fn next(&mut self) -> Option<char> {
        let c = self.input.get(self.pos).copied();
        self.pos += 1;
        c
    }

    fn reconsume(&mut self, state: State) {
        self.pos -= 1;
        self.state = state;
    }

    fn peek_is(&self, s: &str, ignore_case: bool) -> bool {
        let mut i = self.pos;
        for c in s.chars() {
            match self.input.get(i) {
                Some(&d) if d == c || (ignore_case && d.to_ascii_lowercase() == c) => i += 1,
                _ => return false,
            }
        }
        true
    }

    fn error(&mut self) {
        self.errors += 1;
    }

    fn emit_char(&mut self, c: char) {
        self.chars.push(c);
    }

    fn emit_str(&mut self, s: &str) {
        self.chars.push_str(s);
    }

    fn emit(&mut self, t: Token) {
        debug_assert!(self.out.is_none());
        self.out = Some(t);
    }

    fn eof(&mut self) {
        self.done = true;
    }

    fn new_tag(&mut self, end: bool) {
        self.tag = Tag::default();
        self.attr = Attr::default();
        self.is_end = end;
    }

    fn start_attr(&mut self) {
        self.finish_attr();
        self.attr = Attr::default();
    }

    /// Adds the attribute being read to the tag, unless the tag already has one with that name (a parse error: the
    /// later one is dropped).
    fn finish_attr(&mut self) {
        if self.attr.name.is_empty() && self.attr.value.is_empty() {
            return;
        }
        let a = core::mem::take(&mut self.attr);
        if self.tag.attrs.iter().any(|b| b.name == a.name) {
            self.error();
        } else {
            self.tag.attrs.push(a);
        }
    }

    fn emit_tag(&mut self) {
        self.finish_attr();
        let tag = core::mem::take(&mut self.tag);
        if self.is_end {
            if !tag.attrs.is_empty() || tag.self_closing {
                self.error();
            }
            self.emit(Token::EndTag(tag));
        } else {
            self.last_start_tag = tag.name.clone();
            self.emit(Token::StartTag(tag));
        }
    }

    fn emit_comment(&mut self) {
        let c = core::mem::take(&mut self.comment);
        self.emit(Token::Comment(c));
    }

    fn emit_doctype(&mut self) {
        let d = core::mem::take(&mut self.doctype);
        self.emit(Token::Doctype(d));
    }

    fn appropriate_end(&self) -> bool {
        self.is_end && !self.last_start_tag.is_empty() && self.tag.name == self.last_start_tag
    }

    fn in_attr(&self) -> bool {
        matches!(self.return_state, State::AttrValueDouble | State::AttrValueSingle | State::AttrValueUnquoted)
    }

    fn flush_buf(&mut self) {
        let b = core::mem::take(&mut self.buf);
        if self.in_attr() {
            self.attr.value.push_str(&b);
        } else {
            self.emit_str(&b);
        }
    }

    /// The end-tag-name states of RCDATA, RAWTEXT, script data and escaped script data share this.
    fn end_tag_name(&mut self, back: State) {
        let c = self.next();
        match c {
            Some(c) if is_ws(c) && self.appropriate_end() => self.state = State::BeforeAttrName,
            Some('/') if self.appropriate_end() => self.state = State::SelfClosingStartTag,
            Some('>') if self.appropriate_end() => {
                self.state = State::Data;
                self.emit_tag();
            }
            Some(c) if c.is_ascii_alphabetic() => {
                self.tag.name.push(c.to_ascii_lowercase());
                self.buf.push(c);
            }
            _ => {
                self.emit_str("</");
                let b = core::mem::take(&mut self.buf);
                self.emit_str(&b);
                self.reconsume(back);
            }
        }
    }

    fn step(&mut self) {
        use State::*;
        match self.state {
            Data => match self.next() {
                Some('&') => {
                    self.return_state = Data;
                    self.state = CharRef;
                }
                Some('<') => self.state = TagOpen,
                Some('\0') => {
                    self.error();
                    self.emit_char('\0');
                }
                Some(c) => self.emit_char(c),
                None => self.eof(),
            },
            RcData => match self.next() {
                Some('&') => {
                    self.return_state = RcData;
                    self.state = CharRef;
                }
                Some('<') => self.state = RcDataLessThan,
                Some('\0') => {
                    self.error();
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => self.emit_char(c),
                None => self.eof(),
            },
            RawText => match self.next() {
                Some('<') => self.state = RawTextLessThan,
                Some('\0') => {
                    self.error();
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => self.emit_char(c),
                None => self.eof(),
            },
            ScriptData => match self.next() {
                Some('<') => self.state = ScriptDataLessThan,
                Some('\0') => {
                    self.error();
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => self.emit_char(c),
                None => self.eof(),
            },
            PlainText => match self.next() {
                Some('\0') => {
                    self.error();
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => self.emit_char(c),
                None => self.eof(),
            },
            TagOpen => match self.next() {
                Some('!') => self.state = MarkupDeclarationOpen,
                Some('/') => self.state = EndTagOpen,
                Some(c) if c.is_ascii_alphabetic() => {
                    self.new_tag(false);
                    self.reconsume(TagName);
                }
                Some('?') => {
                    self.error();
                    self.comment.clear();
                    self.reconsume(BogusComment);
                }
                None => {
                    self.error();
                    self.emit_char('<');
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.emit_char('<');
                    self.reconsume(Data);
                }
            },
            EndTagOpen => match self.next() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.new_tag(true);
                    self.reconsume(TagName);
                }
                Some('>') => {
                    self.error();
                    self.state = Data;
                }
                None => {
                    self.error();
                    self.emit_str("</");
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.comment.clear();
                    self.reconsume(BogusComment);
                }
            },
            TagName => match self.next() {
                Some(c) if is_ws(c) => self.state = BeforeAttrName,
                Some('/') => self.state = SelfClosingStartTag,
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                Some('\0') => {
                    self.error();
                    self.tag.name.push(REPLACEMENT);
                }
                Some(c) => self.tag.name.push(c.to_ascii_lowercase()),
                None => {
                    self.error();
                    self.eof();
                }
            },
            RcDataLessThan => match self.next() {
                Some('/') => {
                    self.buf.clear();
                    self.state = RcDataEndTagOpen;
                }
                _ => {
                    self.emit_char('<');
                    self.reconsume(RcData);
                }
            },
            RcDataEndTagOpen => match self.next() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.new_tag(true);
                    self.reconsume(RcDataEndTagName);
                }
                _ => {
                    self.emit_str("</");
                    self.reconsume(RcData);
                }
            },
            RcDataEndTagName => self.end_tag_name(RcData),
            RawTextLessThan => match self.next() {
                Some('/') => {
                    self.buf.clear();
                    self.state = RawTextEndTagOpen;
                }
                _ => {
                    self.emit_char('<');
                    self.reconsume(RawText);
                }
            },
            RawTextEndTagOpen => match self.next() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.new_tag(true);
                    self.reconsume(RawTextEndTagName);
                }
                _ => {
                    self.emit_str("</");
                    self.reconsume(RawText);
                }
            },
            RawTextEndTagName => self.end_tag_name(RawText),
            ScriptDataLessThan => match self.next() {
                Some('/') => {
                    self.buf.clear();
                    self.state = ScriptDataEndTagOpen;
                }
                Some('!') => {
                    self.state = ScriptDataEscapeStart;
                    self.emit_str("<!");
                }
                _ => {
                    self.emit_char('<');
                    self.reconsume(ScriptData);
                }
            },
            ScriptDataEndTagOpen => match self.next() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.new_tag(true);
                    self.reconsume(ScriptDataEndTagName);
                }
                _ => {
                    self.emit_str("</");
                    self.reconsume(ScriptData);
                }
            },
            ScriptDataEndTagName => self.end_tag_name(ScriptData),
            ScriptDataEscapeStart => match self.next() {
                Some('-') => {
                    self.state = ScriptDataEscapeStartDash;
                    self.emit_char('-');
                }
                _ => self.reconsume(ScriptData),
            },
            ScriptDataEscapeStartDash => match self.next() {
                Some('-') => {
                    self.state = ScriptDataEscapedDashDash;
                    self.emit_char('-');
                }
                _ => self.reconsume(ScriptData),
            },
            ScriptDataEscaped => match self.next() {
                Some('-') => {
                    self.state = ScriptDataEscapedDash;
                    self.emit_char('-');
                }
                Some('<') => self.state = ScriptDataEscapedLessThan,
                Some('\0') => {
                    self.error();
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => self.emit_char(c),
                None => {
                    self.error();
                    self.eof();
                }
            },
            ScriptDataEscapedDash => match self.next() {
                Some('-') => {
                    self.state = ScriptDataEscapedDashDash;
                    self.emit_char('-');
                }
                Some('<') => self.state = ScriptDataEscapedLessThan,
                Some('\0') => {
                    self.error();
                    self.state = ScriptDataEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataEscaped;
                    self.emit_char(c);
                }
                None => {
                    self.error();
                    self.eof();
                }
            },
            ScriptDataEscapedDashDash => match self.next() {
                Some('-') => self.emit_char('-'),
                Some('<') => self.state = ScriptDataEscapedLessThan,
                Some('>') => {
                    self.state = ScriptData;
                    self.emit_char('>');
                }
                Some('\0') => {
                    self.error();
                    self.state = ScriptDataEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataEscaped;
                    self.emit_char(c);
                }
                None => {
                    self.error();
                    self.eof();
                }
            },
            ScriptDataEscapedLessThan => match self.next() {
                Some('/') => {
                    self.buf.clear();
                    self.state = ScriptDataEscapedEndTagOpen;
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    self.buf.clear();
                    self.emit_char('<');
                    self.reconsume(ScriptDataDoubleEscapeStart);
                }
                _ => {
                    self.emit_char('<');
                    self.reconsume(ScriptDataEscaped);
                }
            },
            ScriptDataEscapedEndTagOpen => match self.next() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.new_tag(true);
                    self.reconsume(ScriptDataEscapedEndTagName);
                }
                _ => {
                    self.emit_str("</");
                    self.reconsume(ScriptDataEscaped);
                }
            },
            ScriptDataEscapedEndTagName => self.end_tag_name(ScriptDataEscaped),
            ScriptDataDoubleEscapeStart => match self.next() {
                Some(c) if is_ws(c) || c == '/' || c == '>' => {
                    self.state = if self.buf == "script" { ScriptDataDoubleEscaped } else { ScriptDataEscaped };
                    self.emit_char(c);
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    self.buf.push(c.to_ascii_lowercase());
                    self.emit_char(c);
                }
                _ => self.reconsume(ScriptDataEscaped),
            },
            ScriptDataDoubleEscaped => match self.next() {
                Some('-') => {
                    self.state = ScriptDataDoubleEscapedDash;
                    self.emit_char('-');
                }
                Some('<') => {
                    self.state = ScriptDataDoubleEscapedLessThan;
                    self.emit_char('<');
                }
                Some('\0') => {
                    self.error();
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => self.emit_char(c),
                None => {
                    self.error();
                    self.eof();
                }
            },
            ScriptDataDoubleEscapedDash => match self.next() {
                Some('-') => {
                    self.state = ScriptDataDoubleEscapedDashDash;
                    self.emit_char('-');
                }
                Some('<') => {
                    self.state = ScriptDataDoubleEscapedLessThan;
                    self.emit_char('<');
                }
                Some('\0') => {
                    self.error();
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(c);
                }
                None => {
                    self.error();
                    self.eof();
                }
            },
            ScriptDataDoubleEscapedDashDash => match self.next() {
                Some('-') => self.emit_char('-'),
                Some('<') => {
                    self.state = ScriptDataDoubleEscapedLessThan;
                    self.emit_char('<');
                }
                Some('>') => {
                    self.state = ScriptData;
                    self.emit_char('>');
                }
                Some('\0') => {
                    self.error();
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(c);
                }
                None => {
                    self.error();
                    self.eof();
                }
            },
            ScriptDataDoubleEscapedLessThan => match self.next() {
                Some('/') => {
                    self.buf.clear();
                    self.state = ScriptDataDoubleEscapeEnd;
                    self.emit_char('/');
                }
                _ => self.reconsume(ScriptDataDoubleEscaped),
            },
            ScriptDataDoubleEscapeEnd => match self.next() {
                Some(c) if is_ws(c) || c == '/' || c == '>' => {
                    self.state = if self.buf == "script" { ScriptDataEscaped } else { ScriptDataDoubleEscaped };
                    self.emit_char(c);
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    self.buf.push(c.to_ascii_lowercase());
                    self.emit_char(c);
                }
                _ => self.reconsume(ScriptDataDoubleEscaped),
            },
            BeforeAttrName => match self.next() {
                Some(c) if is_ws(c) => {}
                Some('/') | Some('>') | None => self.reconsume(AfterAttrName),
                Some('=') => {
                    self.error();
                    self.start_attr();
                    self.attr.name.push('=');
                    self.state = AttrName;
                }
                Some(_) => {
                    self.start_attr();
                    self.reconsume(AttrName);
                }
            },
            AttrName => match self.next() {
                Some(c) if is_ws(c) || c == '/' || c == '>' => self.reconsume(AfterAttrName),
                None => self.reconsume(AfterAttrName),
                Some('=') => self.state = BeforeAttrValue,
                Some('\0') => {
                    self.error();
                    self.attr.name.push(REPLACEMENT);
                }
                Some(c) => {
                    if matches!(c, '"' | '\'' | '<') {
                        self.error();
                    }
                    self.attr.name.push(c.to_ascii_lowercase());
                }
            },
            AfterAttrName => match self.next() {
                Some(c) if is_ws(c) => {}
                Some('/') => self.state = SelfClosingStartTag,
                Some('=') => self.state = BeforeAttrValue,
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                None => {
                    self.error();
                    self.eof();
                }
                Some(_) => {
                    self.start_attr();
                    self.reconsume(AttrName);
                }
            },
            BeforeAttrValue => match self.next() {
                Some(c) if is_ws(c) => {}
                Some('"') => self.state = AttrValueDouble,
                Some('\'') => self.state = AttrValueSingle,
                Some('>') => {
                    self.error();
                    self.state = Data;
                    self.emit_tag();
                }
                _ => self.reconsume(AttrValueUnquoted),
            },
            AttrValueDouble | AttrValueSingle => {
                let q = if self.state == AttrValueDouble { '"' } else { '\'' };
                match self.next() {
                    Some(c) if c == q => self.state = AfterAttrValueQuoted,
                    Some('&') => {
                        self.return_state = self.state;
                        self.state = CharRef;
                    }
                    Some('\0') => {
                        self.error();
                        self.attr.value.push(REPLACEMENT);
                    }
                    Some(c) => self.attr.value.push(c),
                    None => {
                        self.error();
                        self.eof();
                    }
                }
            }
            AttrValueUnquoted => match self.next() {
                Some(c) if is_ws(c) => self.state = BeforeAttrName,
                Some('&') => {
                    self.return_state = AttrValueUnquoted;
                    self.state = CharRef;
                }
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                Some('\0') => {
                    self.error();
                    self.attr.value.push(REPLACEMENT);
                }
                Some(c) => {
                    if matches!(c, '"' | '\'' | '<' | '=' | '`') {
                        self.error();
                    }
                    self.attr.value.push(c);
                }
                None => {
                    self.error();
                    self.eof();
                }
            },
            AfterAttrValueQuoted => match self.next() {
                Some(c) if is_ws(c) => self.state = BeforeAttrName,
                Some('/') => self.state = SelfClosingStartTag,
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                None => {
                    self.error();
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.reconsume(BeforeAttrName);
                }
            },
            SelfClosingStartTag => match self.next() {
                Some('>') => {
                    self.tag.self_closing = true;
                    self.state = Data;
                    self.emit_tag();
                }
                None => {
                    self.error();
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.reconsume(BeforeAttrName);
                }
            },
            BogusComment => match self.next() {
                Some('>') => {
                    self.state = Data;
                    self.emit_comment();
                }
                None => {
                    self.emit_comment();
                    self.eof();
                }
                Some('\0') => {
                    self.error();
                    self.comment.push(REPLACEMENT);
                }
                Some(c) => self.comment.push(c),
            },
            MarkupDeclarationOpen => {
                if self.peek_is("--", false) {
                    self.pos += 2;
                    self.comment.clear();
                    self.state = CommentStart;
                } else if self.peek_is("doctype", true) {
                    self.pos += 7;
                    self.state = Doctype;
                } else if self.peek_is("[CDATA[", false) {
                    self.pos += 7;
                    if self.allow_cdata {
                        self.state = CdataSection;
                    } else {
                        self.error();
                        self.comment = String::from("[CDATA[");
                        self.state = BogusComment;
                    }
                } else {
                    self.error();
                    self.comment.clear();
                    self.state = BogusComment;
                }
            }
            CommentStart => match self.next() {
                Some('-') => self.state = CommentStartDash,
                Some('>') => {
                    self.error();
                    self.state = Data;
                    self.emit_comment();
                }
                _ => self.reconsume(Comment),
            },
            CommentStartDash => match self.next() {
                Some('-') => self.state = CommentEnd,
                Some('>') => {
                    self.error();
                    self.state = Data;
                    self.emit_comment();
                }
                None => {
                    self.error();
                    self.emit_comment();
                    self.eof();
                }
                Some(_) => {
                    self.comment.push('-');
                    self.reconsume(Comment);
                }
            },
            Comment => match self.next() {
                Some('<') => {
                    self.comment.push('<');
                    self.state = CommentLessThan;
                }
                Some('-') => self.state = CommentEndDash,
                Some('\0') => {
                    self.error();
                    self.comment.push(REPLACEMENT);
                }
                Some(c) => self.comment.push(c),
                None => {
                    self.error();
                    self.emit_comment();
                    self.eof();
                }
            },
            CommentLessThan => match self.next() {
                Some('!') => {
                    self.comment.push('!');
                    self.state = CommentLessThanBang;
                }
                Some('<') => self.comment.push('<'),
                _ => self.reconsume(Comment),
            },
            CommentLessThanBang => match self.next() {
                Some('-') => self.state = CommentLessThanBangDash,
                _ => self.reconsume(Comment),
            },
            CommentLessThanBangDash => match self.next() {
                Some('-') => self.state = CommentLessThanBangDashDash,
                _ => self.reconsume(CommentEndDash),
            },
            CommentLessThanBangDashDash => match self.next() {
                Some('>') | None => self.reconsume(CommentEnd),
                _ => {
                    self.error();
                    self.reconsume(CommentEnd);
                }
            },
            CommentEndDash => match self.next() {
                Some('-') => self.state = CommentEnd,
                None => {
                    self.error();
                    self.emit_comment();
                    self.eof();
                }
                Some(_) => {
                    self.comment.push('-');
                    self.reconsume(Comment);
                }
            },
            CommentEnd => match self.next() {
                Some('>') => {
                    self.state = Data;
                    self.emit_comment();
                }
                Some('!') => self.state = CommentEndBang,
                Some('-') => self.comment.push('-'),
                None => {
                    self.error();
                    self.emit_comment();
                    self.eof();
                }
                Some(_) => {
                    self.comment.push_str("--");
                    self.reconsume(Comment);
                }
            },
            CommentEndBang => match self.next() {
                Some('-') => {
                    self.comment.push_str("--!");
                    self.state = CommentEndDash;
                }
                Some('>') => {
                    self.error();
                    self.state = Data;
                    self.emit_comment();
                }
                None => {
                    self.error();
                    self.emit_comment();
                    self.eof();
                }
                Some(_) => {
                    self.comment.push_str("--!");
                    self.reconsume(Comment);
                }
            },
            Doctype => match self.next() {
                Some(c) if is_ws(c) => self.state = BeforeDoctypeName,
                Some('>') => self.reconsume(BeforeDoctypeName),
                None => {
                    self.error();
                    self.doctype = crate::html::tokenizer::Doctype { force_quirks: true, ..Default::default() };
                    self.emit_doctype();
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.reconsume(BeforeDoctypeName);
                }
            },
            BeforeDoctypeName => match self.next() {
                Some(c) if is_ws(c) => {}
                Some('\0') => {
                    self.error();
                    self.doctype = crate::html::tokenizer::Doctype { name: Some(String::from(REPLACEMENT)), ..Default::default() };
                    self.state = DoctypeName;
                }
                Some('>') => {
                    self.error();
                    self.doctype = crate::html::tokenizer::Doctype { force_quirks: true, ..Default::default() };
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.error();
                    self.doctype = crate::html::tokenizer::Doctype { force_quirks: true, ..Default::default() };
                    self.emit_doctype();
                    self.eof();
                }
                Some(c) => {
                    self.doctype = crate::html::tokenizer::Doctype { name: Some(String::from(c.to_ascii_lowercase())), ..Default::default() };
                    self.state = DoctypeName;
                }
            },
            DoctypeName => match self.next() {
                Some(c) if is_ws(c) => self.state = AfterDoctypeName,
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                Some('\0') => {
                    self.error();
                    self.doctype.name.get_or_insert_with(String::new).push(REPLACEMENT);
                }
                None => {
                    self.error();
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof();
                }
                Some(c) => self.doctype.name.get_or_insert_with(String::new).push(c.to_ascii_lowercase()),
            },
            AfterDoctypeName => match self.next() {
                Some(c) if is_ws(c) => {}
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.error();
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof();
                }
                Some(_) => {
                    self.pos -= 1;
                    if self.peek_is("public", true) {
                        self.pos += 6;
                        self.state = AfterDoctypePublicKeyword;
                    } else if self.peek_is("system", true) {
                        self.pos += 6;
                        self.state = AfterDoctypeSystemKeyword;
                    } else {
                        self.pos += 1;
                        self.error();
                        self.doctype.force_quirks = true;
                        self.reconsume(BogusDoctype);
                    }
                }
            },
            AfterDoctypePublicKeyword | AfterDoctypeSystemKeyword => {
                let public = self.state == AfterDoctypePublicKeyword;
                match self.next() {
                    Some(c) if is_ws(c) => self.state = if public { BeforeDoctypePublicId } else { BeforeDoctypeSystemId },
                    Some(q @ ('"' | '\'')) => {
                        self.error();
                        self.set_id(public, q);
                    }
                    Some('>') => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.state = Data;
                        self.emit_doctype();
                    }
                    None => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof();
                    }
                    Some(_) => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.reconsume(BogusDoctype);
                    }
                }
            }
            BeforeDoctypePublicId | BeforeDoctypeSystemId => {
                let public = self.state == BeforeDoctypePublicId;
                match self.next() {
                    Some(c) if is_ws(c) => {}
                    Some(q @ ('"' | '\'')) => self.set_id(public, q),
                    Some('>') => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.state = Data;
                        self.emit_doctype();
                    }
                    None => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof();
                    }
                    Some(_) => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.reconsume(BogusDoctype);
                    }
                }
            }
            DoctypePublicIdDouble | DoctypePublicIdSingle | DoctypeSystemIdDouble | DoctypeSystemIdSingle => {
                let public = matches!(self.state, DoctypePublicIdDouble | DoctypePublicIdSingle);
                let q = if matches!(self.state, DoctypePublicIdDouble | DoctypeSystemIdDouble) { '"' } else { '\'' };
                match self.next() {
                    Some(c) if c == q => self.state = if public { AfterDoctypePublicId } else { AfterDoctypeSystemId },
                    Some('\0') => {
                        self.error();
                        self.id_mut(public).push(REPLACEMENT);
                    }
                    Some('>') => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.state = Data;
                        self.emit_doctype();
                    }
                    None => {
                        self.error();
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof();
                    }
                    Some(c) => self.id_mut(public).push(c),
                }
            }
            AfterDoctypePublicId => match self.next() {
                Some(c) if is_ws(c) => self.state = BetweenDoctypePublicAndSystem,
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                Some(q @ ('"' | '\'')) => {
                    self.error();
                    self.set_id(false, q);
                }
                None => {
                    self.error();
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.doctype.force_quirks = true;
                    self.reconsume(BogusDoctype);
                }
            },
            BetweenDoctypePublicAndSystem => match self.next() {
                Some(c) if is_ws(c) => {}
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                Some(q @ ('"' | '\'')) => self.set_id(false, q),
                None => {
                    self.error();
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.doctype.force_quirks = true;
                    self.reconsume(BogusDoctype);
                }
            },
            AfterDoctypeSystemId => match self.next() {
                Some(c) if is_ws(c) => {}
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.error();
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof();
                }
                Some(_) => {
                    self.error();
                    self.reconsume(BogusDoctype);
                }
            },
            BogusDoctype => match self.next() {
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                Some('\0') => self.error(),
                None => {
                    self.emit_doctype();
                    self.eof();
                }
                Some(_) => {}
            },
            CdataSection => match self.next() {
                Some(']') => self.state = CdataSectionBracket,
                Some(c) => self.emit_char(c),
                None => {
                    self.error();
                    self.eof();
                }
            },
            CdataSectionBracket => match self.next() {
                Some(']') => self.state = CdataSectionEnd,
                _ => {
                    self.emit_char(']');
                    self.reconsume(CdataSection);
                }
            },
            CdataSectionEnd => match self.next() {
                Some(']') => self.emit_char(']'),
                Some('>') => self.state = Data,
                _ => {
                    self.emit_str("]]");
                    self.reconsume(CdataSection);
                }
            },
            CharRef => {
                self.buf.clear();
                self.buf.push('&');
                match self.next() {
                    Some(c) if c.is_ascii_alphanumeric() => self.reconsume(NamedCharRef),
                    Some('#') => {
                        self.buf.push('#');
                        self.state = NumericCharRef;
                    }
                    _ => {
                        self.flush_buf();
                        let r = self.return_state;
                        self.reconsume(r);
                    }
                }
            }
            NamedCharRef => self.named_char_ref(),
            AmbiguousAmpersand => match self.next() {
                Some(c) if c.is_ascii_alphanumeric() => {
                    if self.in_attr() {
                        self.attr.value.push(c);
                    } else {
                        self.emit_char(c);
                    }
                }
                Some(';') => {
                    self.error();
                    let r = self.return_state;
                    self.reconsume(r);
                }
                _ => {
                    let r = self.return_state;
                    self.reconsume(r);
                }
            },
            NumericCharRef => {
                self.code = 0;
                match self.next() {
                    Some(c @ ('x' | 'X')) => {
                        self.buf.push(c);
                        self.state = HexCharRefStart;
                    }
                    _ => self.reconsume(DecimalCharRefStart),
                }
            }
            HexCharRefStart => match self.next() {
                Some(c) if c.is_ascii_hexdigit() => self.reconsume(HexCharRef),
                _ => {
                    self.error();
                    self.flush_buf();
                    let r = self.return_state;
                    self.reconsume(r);
                }
            },
            DecimalCharRefStart => match self.next() {
                Some(c) if c.is_ascii_digit() => self.reconsume(DecimalCharRef),
                _ => {
                    self.error();
                    self.flush_buf();
                    let r = self.return_state;
                    self.reconsume(r);
                }
            },
            HexCharRef | DecimalCharRef => {
                let radix = if self.state == HexCharRef { 16 } else { 10 };
                match self.next() {
                    Some(c) if c.is_digit(radix) => {
                        self.code = (self.code * radix + c.to_digit(radix).unwrap()).min(0x110000);
                    }
                    Some(';') => self.state = NumericCharRefEnd,
                    _ => {
                        self.error();
                        self.reconsume(NumericCharRefEnd);
                    }
                }
            }
            NumericCharRefEnd => {
                let mut code = self.code;
                if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) {
                    self.error();
                    code = 0xFFFD;
                } else if (0xFDD0..=0xFDEF).contains(&code) || (code & 0xFFFE) == 0xFFFE {
                    self.error();
                } else if code == 0x0D || ((code < 0x20 || (0x7F..=0x9F).contains(&code)) && !matches!(code, 0x09 | 0x0A | 0x0C | 0x20)) {
                    self.error();
                    if let Some(r) = c1_replacement(code) {
                        code = r;
                    }
                }
                self.buf.clear();
                self.buf.push(char::from_u32(code).unwrap_or(REPLACEMENT));
                self.flush_buf();
                self.state = self.return_state;
            }
        }
    }

    fn set_id(&mut self, public: bool, q: char) {
        use State::*;
        *self.id_slot(public) = Some(String::new());
        self.state = match (public, q) {
            (true, '"') => DoctypePublicIdDouble,
            (true, _) => DoctypePublicIdSingle,
            (false, '"') => DoctypeSystemIdDouble,
            (false, _) => DoctypeSystemIdSingle,
        };
    }

    fn id_slot(&mut self, public: bool) -> &mut Option<String> {
        if public { &mut self.doctype.public_id } else { &mut self.doctype.system_id }
    }

    fn id_mut(&mut self, public: bool) -> &mut String {
        self.id_slot(public).get_or_insert_with(String::new)
    }

    /// The named character reference state: the longest name in the table that the input starts with.
    fn named_char_ref(&mut self) {
        let start = self.pos;
        let mut end = start;
        while end < self.input.len() && end - start < LONGEST && self.input[end].is_ascii_alphanumeric() {
            end += 1;
        }
        if end < self.input.len() && end - start < LONGEST && self.input[end] == ';' {
            end += 1;
        }
        let mut found = None;
        let mut name = String::new();
        for l in (1..=end - start).rev() {
            name.clear();
            name.extend(&self.input[start..start + l]);
            if let Some(v) = entity(&name) {
                found = Some((l, v));
                break;
            }
        }
        match found {
            Some((l, value)) => {
                self.pos = start + l;
                let last_semicolon = self.input[start + l - 1] == ';';
                let next = self.input.get(self.pos).copied();
                if self.in_attr() && !last_semicolon && next.is_some_and(|c| c == '=' || c.is_ascii_alphanumeric()) {
                    self.buf.push_str(&name);
                    self.flush_buf();
                } else {
                    if !last_semicolon {
                        self.error();
                    }
                    self.buf.clear();
                    self.buf.push_str(value);
                    self.flush_buf();
                }
                self.state = self.return_state;
            }
            None => {
                self.flush_buf();
                self.state = State::AmbiguousAmpersand;
            }
        }
    }
}
