//! Regular expression patterns: the parser and its early errors (ECMA-262 22.2.1 and Annex B.1.2).
//! The tree it builds is what the matcher (treaptă J4) will run.

use crate::lexer::{is_id_part, is_id_start};
use crate::unicode_tables::{GC_VALUES, SCRIPT_VALUES};
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum ClassItem {
    Char(u32),
    Range(u32, u32),
    Digit(bool),
    Word(bool),
    Space(bool),
    /// `\p{name=value}` / `\p{value}`; `negated` for `\P`.
    Property { name: String, value: Option<String>, negated: bool },
    Nested(Box<Class>),
    /// `\q{abc|d}` (v mode).
    Strings(Vec<Vec<u32>>),
    /// A resolved property (made by the matcher's compiler, never by the parser): an index into
    /// `unicode_props::TABLES`.
    Table { idx: u16, negated: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetOp {
    Union,
    Intersection,
    Subtraction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub negated: bool,
    pub op: SetOp,
    pub items: Vec<ClassItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Empty,
    /// A character: a code point in u / v mode, a code unit otherwise.
    Char(u32),
    Dot,
    Class(Box<Class>),
    Start,
    End,
    WordBoundary(bool),
    Look { behind: bool, negative: bool, body: Box<Node> },
    /// Capturing group (`index` from 1) or a non-capturing / modifier group (`index` = None).
    Group { index: Option<u32>, name: Option<String>, body: Box<Node>, add: u8, remove: u8 },
    BackRef(u32),
    NamedBackRef(String),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Repeat { body: Box<Node>, min: u64, max: Option<u64>, greedy: bool },
}

/// Modifier bits for `(?ims-ims:...)`.
pub const MOD_I: u8 = 1;
pub const MOD_M: u8 = 2;
pub const MOD_S: u8 = 4;

#[derive(Clone, Debug)]
pub struct Pattern {
    pub root: Node,
    pub group_count: u32,
    /// Group names by index (index 0 = group 1).
    pub group_names: Vec<Option<String>>,
}

#[derive(Clone, Debug)]
pub enum RegexError {
    Syntax(&'static str),
    /// Nesting deeper than the parser allows (not a SyntaxError).
    TooDeep,
}

const BINARY_PROPS: [&str; 98] = [
    "ASCII", "ASCII_Hex_Digit", "AHex", "Alphabetic", "Alpha", "Any", "Assigned", "Bidi_Control", "Bidi_C",
    "Bidi_Mirrored", "Bidi_M", "Case_Ignorable", "CI", "Cased", "Changes_When_Casefolded", "CWCF",
    "Changes_When_Casemapped", "CWCM", "Changes_When_Lowercased", "CWL", "Changes_When_NFKC_Casefolded", "CWKCF",
    "Changes_When_Titlecased", "CWT", "Changes_When_Uppercased", "CWU", "Dash", "Default_Ignorable_Code_Point", "DI",
    "Deprecated", "Dep", "Diacritic", "Dia", "Emoji", "Emoji_Component", "EComp", "Emoji_Modifier", "EMod",
    "Emoji_Modifier_Base", "EBase", "Emoji_Presentation", "EPres", "Extended_Pictographic", "ExtPict", "Extender",
    "Ext", "Grapheme_Base", "Gr_Base", "Grapheme_Extend", "Gr_Ext", "Hex_Digit", "Hex", "IDS_Binary_Operator",
    "IDSB", "IDS_Trinary_Operator", "IDST", "ID_Continue", "IDC", "ID_Start", "IDS", "Ideographic", "Ideo",
    "Join_Control", "Join_C", "Logical_Order_Exception", "LOE", "Lowercase", "Lower", "Math",
    "Noncharacter_Code_Point", "NChar", "Pattern_Syntax", "Pat_Syn", "Pattern_White_Space", "Pat_WS",
    "Quotation_Mark", "QMark", "Radical", "Regional_Indicator", "RI", "Sentence_Terminal", "STerm", "Soft_Dotted",
    "SD", "Terminal_Punctuation", "Term", "Unified_Ideograph", "UIdeo", "Uppercase", "Upper", "Variation_Selector",
    "VS", "White_Space", "space", "XID_Continue", "XIDC", "XID_Start", "XIDS",
];
const STRING_PROPS: [&str; 7] = [
    "Basic_Emoji",
    "Emoji_Keycap_Sequence",
    "RGI_Emoji_Modifier_Sequence",
    "RGI_Emoji_Flag_Sequence",
    "RGI_Emoji_Tag_Sequence",
    "RGI_Emoji_ZWJ_Sequence",
    "RGI_Emoji",
];

/// Checks the flags of a regular expression (`dgimsuyv`, each at most once, not both `u` and `v`).
pub fn valid_flags(flags: &str) -> bool {
    let mut seen = String::new();
    for c in flags.chars() {
        if !"dgimsuyv".contains(c) || seen.contains(c) {
            return false;
        }
        seen.push(c);
    }
    !(seen.contains('u') && seen.contains('v'))
}

/// Parses a pattern given as code points (the source text of a literal, or a decoded pattern string).
pub fn parse(pattern: &[u32], flags: &str) -> Result<Pattern, RegexError> {
    let u = flags.contains('u');
    let v = flags.contains('v');
    if u && v {
        return Err(RegexError::Syntax("flags u and v together"));
    }
    let unicode = u || v;
    // Outside u / v mode the pattern is a sequence of UTF-16 code units.
    let chars: Vec<u32> = if unicode {
        pattern.to_vec()
    } else {
        let mut out = Vec::with_capacity(pattern.len());
        for &c in pattern {
            if c >= 0x10000 {
                let x = c - 0x10000;
                out.push(0xD800 | (x >> 10));
                out.push(0xDC00 | (x & 0x3FF));
            } else {
                out.push(c);
            }
        }
        out
    };
    let total = count_groups(&chars, v);
    let mut p = RegexParser::new(&chars, unicode, v, unicode, total);
    let r = p.run();
    if !unicode {
        // Annex B: reparse with named groups if the first pass saw a group name.
        let saw_name = p.saw_group_name;
        if saw_name || r.is_err() && chars_contains_named_group(&chars) {
            let mut p2 = RegexParser::new(&chars, false, false, true, total);
            let r2 = p2.run()?;
            return Ok(p2.finish(r2));
        }
    }
    let root = r?;
    Ok(p.finish(root))
}

fn chars_contains_named_group(chars: &[u32]) -> bool {
    chars.windows(3).any(|w| w[0] == '(' as u32 && w[1] == '?' as u32 && w[2] == '<' as u32)
}

/// Counts capturing groups: `(` not followed by `?`, or `(?<name>`, outside classes and escapes.
fn count_groups(chars: &[u32], v: bool) -> u32 {
    let mut n = 0u32;
    let mut i = 0;
    let mut class_depth = 0u32;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' as u32 {
            i += 2;
            continue;
        }
        if c == '[' as u32 {
            if v {
                class_depth += 1;
            } else {
                class_depth = 1;
            }
        } else if c == ']' as u32 {
            class_depth = class_depth.saturating_sub(1);
        } else if c == '(' as u32 && class_depth == 0 {
            let next = chars.get(i + 1).copied();
            if next != Some('?' as u32) {
                n = n.saturating_add(1);
            } else if chars.get(i + 2) == Some(&('<' as u32))
                && !matches!(chars.get(i + 3).copied(), Some(x) if x == '=' as u32 || x == '!' as u32)
            {
                n = n.saturating_add(1);
            }
        }
        i += 1;
    }
    n
}

struct RegexParser<'a> {
    s: &'a [u32],
    pos: usize,
    unicode: bool,
    v: bool,
    named: bool,
    total_groups: u32,
    group_index: u32,
    names: Vec<(String, Vec<(u32, u32)>)>,
    group_names: Vec<Option<String>>,
    backref_names: Vec<String>,
    path: Vec<(u32, u32)>,
    next_disj: u32,
    depth: u32,
    saw_group_name: bool,
}

type PR<T> = Result<T, RegexError>;

fn syn<T>(m: &'static str) -> PR<T> {
    Err(RegexError::Syntax(m))
}

fn ch(c: char) -> u32 {
    c as u32
}

fn is_syntax_char(c: u32) -> bool {
    matches!(char::from_u32(c), Some('^' | '$' | '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|'))
}

fn hex(c: u32) -> Option<u32> {
    char::from_u32(c).and_then(|c| c.to_digit(16))
}

impl<'a> RegexParser<'a> {
    fn new(s: &'a [u32], unicode: bool, v: bool, named: bool, total: u32) -> Self {
        RegexParser {
            s,
            pos: 0,
            unicode,
            v,
            named,
            total_groups: total,
            group_index: 0,
            names: Vec::new(),
            group_names: Vec::new(),
            backref_names: Vec::new(),
            path: Vec::new(),
            next_disj: 0,
            depth: 0,
            saw_group_name: false,
        }
    }

    fn finish(self, root: Node) -> Pattern {
        Pattern { root, group_count: self.group_index, group_names: self.group_names }
    }

    fn peek(&self) -> Option<u32> {
        self.s.get(self.pos).copied()
    }

    fn peek_at(&self, k: usize) -> Option<u32> {
        self.s.get(self.pos + k).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(ch(c)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn looking_at(&self, text: &str) -> bool {
        text.chars().enumerate().all(|(i, c)| self.peek_at(i) == Some(ch(c)))
    }

    fn run(&mut self) -> PR<Node> {
        let n = self.disjunction()?;
        if self.pos < self.s.len() {
            return syn(if self.peek() == Some(ch(')')) { "unmatched ')'" } else { "unexpected character" });
        }
        if self.group_index >= u32::MAX {
            return syn("too many groups");
        }
        for name in &self.backref_names {
            if !self.names.iter().any(|(n, _)| n == name) {
                return syn("reference to an undefined group name");
            }
        }
        Ok(n)
    }

    fn disjunction(&mut self) -> PR<Node> {
        self.depth += 1;
        if self.depth > 400 {
            return Err(RegexError::TooDeep);
        }
        let id = self.next_disj;
        self.next_disj += 1;
        let mut alts = Vec::new();
        let mut k = 0;
        loop {
            self.path.push((id, k));
            let a = self.alternative();
            self.path.pop();
            alts.push(a?);
            if !self.eat('|') {
                break;
            }
            k += 1;
        }
        self.depth -= 1;
        Ok(if alts.len() == 1 { alts.pop().unwrap_or(Node::Empty) } else { Node::Alt(alts) })
    }

    fn alternative(&mut self) -> PR<Node> {
        let mut terms = Vec::new();
        while let Some(c) = self.peek() {
            if c == ch('|') || c == ch(')') {
                break;
            }
            terms.push(self.term()?);
        }
        Ok(match terms.len() {
            0 => Node::Empty,
            1 => terms.pop().unwrap_or(Node::Empty),
            _ => Node::Seq(terms),
        })
    }

    fn term(&mut self) -> PR<Node> {
        let Some(c) = self.peek() else { return syn("unexpected end") };
        // Assertions.
        if c == ch('^') {
            self.pos += 1;
            return self.no_quantifier(Node::Start);
        }
        if c == ch('$') {
            self.pos += 1;
            return self.no_quantifier(Node::End);
        }
        if self.looking_at("\\b") || self.looking_at("\\B") {
            let b = self.peek_at(1) == Some(ch('b'));
            self.pos += 2;
            return self.no_quantifier(Node::WordBoundary(b));
        }
        if self.looking_at("(?=") || self.looking_at("(?!") || self.looking_at("(?<=") || self.looking_at("(?<!") {
            let behind = self.peek_at(2) == Some(ch('<'));
            let negative = self.peek_at(if behind { 3 } else { 2 }) == Some(ch('!'));
            self.pos += if behind { 4 } else { 3 };
            let body = self.disjunction()?;
            if !self.eat(')') {
                return syn("missing ')'");
            }
            let node = Node::Look { behind, negative, body: Box::new(body) };
            // Annex B: lookaheads are quantifiable outside u / v mode.
            if behind || self.unicode {
                return self.no_quantifier(node);
            }
            return self.quantifier(node);
        }
        let atom = self.atom()?;
        self.quantifier(atom)
    }

    fn no_quantifier(&mut self, node: Node) -> PR<Node> {
        if self.at_quantifier() {
            return syn("nothing to repeat");
        }
        Ok(node)
    }

    /// Is a (syntactically valid) quantifier next?
    fn at_quantifier(&self) -> bool {
        match self.peek() {
            Some(c) if c == ch('*') || c == ch('+') || c == ch('?') => true,
            Some(c) if c == ch('{') => self.braced_len().is_some(),
            _ => false,
        }
    }

    /// Length of `{n}`, `{n,}` or `{n,m}` at pos, if that is what is there.
    fn braced_len(&self) -> Option<usize> {
        let mut i = self.pos + 1;
        let start = i;
        while self.s.get(i).is_some_and(|c| (ch('0')..=ch('9')).contains(c)) {
            i += 1;
        }
        if i == start {
            return None;
        }
        if self.s.get(i) == Some(&ch('}')) {
            return Some(i + 1 - self.pos);
        }
        if self.s.get(i) != Some(&ch(',')) {
            return None;
        }
        i += 1;
        while self.s.get(i).is_some_and(|c| (ch('0')..=ch('9')).contains(c)) {
            i += 1;
        }
        if self.s.get(i) == Some(&ch('}')) {
            return Some(i + 1 - self.pos);
        }
        None
    }

    fn digits(&mut self) -> u64 {
        let mut v: u64 = 0;
        while let Some(d) = self.peek().and_then(|c| char::from_u32(c)).and_then(|c| c.to_digit(10)) {
            v = v.saturating_mul(10).saturating_add(d as u64);
            self.pos += 1;
        }
        v
    }

    fn quantifier(&mut self, atom: Node) -> PR<Node> {
        let (min, max) = match self.peek() {
            Some(c) if c == ch('*') => {
                self.pos += 1;
                (0, None)
            }
            Some(c) if c == ch('+') => {
                self.pos += 1;
                (1, None)
            }
            Some(c) if c == ch('?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some(c) if c == ch('{') && self.braced_len().is_some() => {
                self.pos += 1;
                let min = self.digits();
                let max = if self.eat(',') {
                    if self.peek() == Some(ch('}')) { None } else { Some(self.digits()) }
                } else {
                    Some(min)
                };
                self.eat('}');
                if let Some(m) = max {
                    if min > m {
                        return syn("numbers out of order in quantifier");
                    }
                }
                (min, max)
            }
            _ => return Ok(atom),
        };
        let greedy = !self.eat('?');
        Ok(Node::Repeat { body: Box::new(atom), min, max, greedy })
    }

    fn atom(&mut self) -> PR<Node> {
        let Some(c) = self.peek() else { return syn("unexpected end") };
        match char::from_u32(c) {
            Some('.') => {
                self.pos += 1;
                Ok(Node::Dot)
            }
            Some('(') => self.group(),
            Some('[') => {
                self.pos += 1;
                let cls = if self.v { self.class_v()? } else { self.class_ranges()? };
                Ok(Node::Class(Box::new(cls)))
            }
            Some('\\') => {
                self.pos += 1;
                self.atom_escape()
            }
            Some('*' | '+' | '?') => syn("nothing to repeat"),
            Some('{') => {
                if self.unicode || self.braced_len().is_some() {
                    return syn("nothing to repeat");
                }
                self.pos += 1;
                Ok(Node::Char(c))
            }
            Some('}' | ']') if self.unicode => syn("lone quantifier bracket"),
            Some(')') => syn("unmatched ')'"),
            _ => {
                self.pos += 1;
                Ok(Node::Char(c))
            }
        }
    }

    fn group(&mut self) -> PR<Node> {
        self.pos += 1; // (
        if self.eat('?') {
            if self.peek() == Some(ch('<')) {
                self.pos += 1;
                self.saw_group_name = true;
                if !self.named {
                    // First pass outside u mode: will be reparsed with named groups.
                    return syn("group name");
                }
                let name = self.group_name()?;
                self.declare_name(&name)?;
                self.group_index += 1;
                let index = self.group_index;
                self.group_names.push(Some(name.clone()));
                let body = self.disjunction()?;
                if !self.eat(')') {
                    return syn("missing ')'");
                }
                return Ok(Node::Group { index: Some(index), name: Some(name), body: Box::new(body), add: 0, remove: 0 });
            }
            // Non-capturing group, maybe with modifiers.
            let add = self.modifiers()?;
            let mut remove = 0;
            let mut had_dash = false;
            if self.eat('-') {
                had_dash = true;
                remove = self.modifiers()?;
            }
            if !self.eat(':') {
                return syn("invalid group");
            }
            if had_dash && add == 0 && remove == 0 {
                return syn("empty modifiers");
            }
            if add & remove != 0 {
                return syn("modifier both added and removed");
            }
            let body = self.disjunction()?;
            if !self.eat(')') {
                return syn("missing ')'");
            }
            return Ok(Node::Group { index: None, name: None, body: Box::new(body), add, remove });
        }
        self.group_index += 1;
        let index = self.group_index;
        self.group_names.push(None);
        let body = self.disjunction()?;
        if !self.eat(')') {
            return syn("missing ')'");
        }
        Ok(Node::Group { index: Some(index), name: None, body: Box::new(body), add: 0, remove: 0 })
    }

    fn modifiers(&mut self) -> PR<u8> {
        let mut m = 0u8;
        loop {
            let bit = match self.peek().and_then(char::from_u32) {
                Some('i') => MOD_I,
                Some('m') => MOD_M,
                Some('s') => MOD_S,
                _ => break,
            };
            if m & bit != 0 {
                return syn("repeated modifier");
            }
            m |= bit;
            self.pos += 1;
        }
        Ok(m)
    }

    fn declare_name(&mut self, name: &str) -> PR<()> {
        for (n, path) in &self.names {
            if n != name {
                continue;
            }
            // Allowed only if the two groups are in different alternatives of some disjunction.
            let mut separated = false;
            for (a, b) in path.iter().zip(self.path.iter()) {
                if a.0 != b.0 {
                    break;
                }
                if a.1 != b.1 {
                    separated = true;
                    break;
                }
            }
            if !separated {
                return syn("duplicate group name");
            }
        }
        self.names.push((name.to_string(), self.path.clone()));
        Ok(())
    }

    /// `name>` after `<`.
    fn group_name(&mut self) -> PR<String> {
        let mut name = String::new();
        let mut first = true;
        loop {
            let Some(c) = self.peek() else { return syn("unterminated group name") };
            if c == ch('>') {
                self.pos += 1;
                break;
            }
            let cp = if c == ch('\\') {
                self.pos += 1;
                if !self.eat('u') {
                    return syn("invalid escape in group name");
                }
                match self.unicode_escape(true)? {
                    Some(cp) => cp,
                    None => return syn("invalid escape in group name"),
                }
            } else if (0xD800..0xDC00).contains(&c) && self.peek_at(1).is_some_and(|t| (0xDC00..0xE000).contains(&t)) {
                let t = self.peek_at(1).unwrap_or(0);
                self.pos += 2;
                0x10000 + ((c - 0xD800) << 10) + (t - 0xDC00)
            } else {
                self.pos += 1;
                c
            };
            let Some(chr) = char::from_u32(cp) else { return syn("invalid group name") };
            let ok = if first { is_id_start(chr) } else { is_id_part(chr) };
            if !ok {
                return syn("invalid group name");
            }
            name.push(chr);
            first = false;
        }
        if name.is_empty() {
            return syn("empty group name");
        }
        Ok(name)
    }

    /// After `\u`: RegExpUnicodeEscapeSequence. `unicode` = the [+UnicodeMode] forms (`\u{..}`, surrogate
    /// pairs). Returns None when the text is not an escape of that form.
    fn unicode_escape(&mut self, unicode: bool) -> PR<Option<u32>> {
        if unicode && self.peek() == Some(ch('{')) {
            let save = self.pos;
            self.pos += 1;
            let mut v: u32 = 0;
            let mut n = 0;
            while let Some(d) = self.peek().and_then(hex) {
                v = v.saturating_mul(16).saturating_add(d);
                if v > 0x10FFFF {
                    return syn("code point out of range");
                }
                n += 1;
                self.pos += 1;
            }
            if n == 0 || !self.eat('}') {
                self.pos = save;
                return Ok(None);
            }
            return Ok(Some(v));
        }
        let Some(v) = self.hex4() else { return Ok(None) };
        if unicode && (0xD800..0xDC00).contains(&v) && self.looking_at("\\u") {
            let save = self.pos;
            self.pos += 2;
            match self.hex4() {
                Some(t) if (0xDC00..0xE000).contains(&t) => return Ok(Some(0x10000 + ((v - 0xD800) << 10) + (t - 0xDC00))),
                _ => self.pos = save,
            }
        }
        Ok(Some(v))
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut v = 0;
        for k in 0..4 {
            v = v * 16 + hex(self.peek_at(k)?)?;
        }
        self.pos += 4;
        Some(v)
    }

    fn atom_escape(&mut self) -> PR<Node> {
        let Some(c) = self.peek() else { return syn("\\ at end of pattern") };
        // Back references.
        if (ch('1')..=ch('9')).contains(&c) {
            let save = self.pos;
            let n = self.digits();
            if self.unicode || n <= self.total_groups as u64 {
                if n > self.total_groups as u64 {
                    return syn("back reference to a missing group");
                }
                return Ok(Node::BackRef(n as u32));
            }
            // Annex B: not a back reference: legacy octal or identity escape.
            self.pos = save;
            if c >= ch('8') {
                self.pos += 1;
                return Ok(Node::Char(c));
            }
            return Ok(Node::Char(self.legacy_octal()));
        }
        if c == ch('k') && self.named {
            self.pos += 1;
            if !self.eat('<') {
                return syn("invalid named reference");
            }
            let name = self.group_name()?;
            self.backref_names.push(name.clone());
            return Ok(Node::NamedBackRef(name));
        }
        if let Some(item) = self.class_escape_set()? {
            return Ok(Node::Class(Box::new(Class { negated: false, op: SetOp::Union, items: alloc::vec![item] })));
        }
        if c == ch('c') && !self.unicode {
            let l = self.peek_at(1);
            if l.is_some_and(|l| char::from_u32(l).is_some_and(|l| l.is_ascii_alphabetic())) {
                self.pos += 2;
                return Ok(Node::Char(l.unwrap_or(0) % 32));
            }
            // `\` alone (Annex B): the backslash itself; `c` follows as a normal character.
            return Ok(Node::Char(ch('\\')));
        }
        let cv = self.character_escape(false)?;
        Ok(Node::Char(cv))
    }

    /// `\d \D \s \S \w \W \p{..} \P{..}` (the backslash already read).
    fn class_escape_set(&mut self) -> PR<Option<ClassItem>> {
        let Some(c) = self.peek().and_then(char::from_u32) else { return Ok(None) };
        let item = match c {
            'd' => ClassItem::Digit(false),
            'D' => ClassItem::Digit(true),
            's' => ClassItem::Space(false),
            'S' => ClassItem::Space(true),
            'w' => ClassItem::Word(false),
            'W' => ClassItem::Word(true),
            'p' | 'P' if self.unicode => {
                self.pos += 1;
                return Ok(Some(self.property(c == 'P')?));
            }
            _ => return Ok(None),
        };
        self.pos += 1;
        Ok(Some(item))
    }

    fn property(&mut self, negated: bool) -> PR<ClassItem> {
        if !self.eat('{') {
            return syn("invalid property escape");
        }
        let mut name = String::new();
        let mut value: Option<String> = None;
        loop {
            let Some(c) = self.peek().and_then(char::from_u32) else { return syn("invalid property escape") };
            if c == '}' {
                self.pos += 1;
                break;
            }
            if c == '=' && value.is_none() {
                value = Some(String::new());
                self.pos += 1;
                continue;
            }
            if !(c.is_ascii_alphanumeric() || c == '_') {
                return syn("invalid property escape");
            }
            match value.as_mut() {
                Some(v) => v.push(c),
                None => name.push(c),
            }
            self.pos += 1;
        }
        match &value {
            Some(v) => {
                let values: &[&str] = match name.as_str() {
                    "General_Category" | "gc" => GC_VALUES,
                    "Script" | "sc" | "Script_Extensions" | "scx" => SCRIPT_VALUES,
                    _ => return syn("invalid property name"),
                };
                if v.is_empty() || values.binary_search(&v.as_str()).is_err() {
                    return syn("invalid property value");
                }
            }
            None => {
                let ok = GC_VALUES.binary_search(&name.as_str()).is_ok() || BINARY_PROPS.contains(&name.as_str());
                if !ok {
                    if STRING_PROPS.contains(&name.as_str()) {
                        if !self.v || negated {
                            return syn("property of strings not allowed here");
                        }
                    } else {
                        return syn("invalid property name");
                    }
                }
            }
        }
        Ok(ClassItem::Property { name, value, negated })
    }

    /// LegacyOctalEscapeSequence (Annex B), at pos on the first octal digit.
    fn legacy_octal(&mut self) -> u32 {
        let first = self.peek().unwrap_or(ch('0')) - ch('0');
        self.pos += 1;
        let mut v = first;
        let max = if first <= 3 { 2 } else { 1 };
        for _ in 0..max {
            match self.peek() {
                Some(d) if (ch('0')..=ch('7')).contains(&d) => {
                    v = v * 8 + (d - ch('0'));
                    self.pos += 1;
                }
                _ => break,
            }
        }
        v
    }

    /// CharacterEscape (after `\`), returning its character value. `in_class` allows `\-` in u mode.
    fn character_escape(&mut self, in_class: bool) -> PR<u32> {
        let Some(c) = self.peek() else { return syn("\\ at end of pattern") };
        let cc = char::from_u32(c).unwrap_or('\u{FFFD}');
        self.pos += 1;
        Ok(match cc {
            'f' => 12,
            'n' => 10,
            'r' => 13,
            't' => 9,
            'v' => 11,
            'c' => {
                let l = self.peek().and_then(char::from_u32);
                match l {
                    Some(l) if l.is_ascii_alphabetic() => {
                        self.pos += 1;
                        l as u32 % 32
                    }
                    _ => return syn("invalid control escape"),
                }
            }
            '0' if !self.peek().is_some_and(|d| (ch('0')..=ch('9')).contains(&d)) => 0,
            '0'..='7' if !self.unicode => {
                self.pos -= 1;
                self.legacy_octal()
            }
            'x' => {
                match (self.peek().and_then(hex), self.peek_at(1).and_then(hex)) {
                    (Some(h), Some(l)) => {
                        self.pos += 2;
                        h * 16 + l
                    }
                    _ => {
                        if self.unicode {
                            return syn("invalid \\x escape");
                        }
                        ch('x')
                    }
                }
            }
            'u' => match self.unicode_escape(self.unicode)? {
                Some(v) => v,
                None => {
                    if self.unicode {
                        return syn("invalid \\u escape");
                    }
                    ch('u')
                }
            },
            '-' if self.unicode && in_class => ch('-'),
            _ => {
                if self.unicode {
                    if is_syntax_char(c) || cc == '/' {
                        c
                    } else {
                        return syn("invalid escape");
                    }
                } else if cc == 'k' && self.named {
                    return syn("invalid \\k escape");
                } else if (ch('0')..=ch('9')).contains(&c) {
                    // `\8`, `\9`, and `\0` followed by a digit handled above.
                    c
                } else {
                    c
                }
            }
        })
    }

    // ------------------------------------------------------------------ classes without v

    fn class_ranges(&mut self) -> PR<Class> {
        let negated = self.eat('^');
        let mut items = Vec::new();
        loop {
            let Some(c) = self.peek() else { return syn("unterminated character class") };
            if c == ch(']') {
                self.pos += 1;
                break;
            }
            let a = self.class_atom()?;
            if self.peek() == Some(ch('-')) && self.peek_at(1).is_some_and(|x| x != ch(']')) {
                self.pos += 1;
                let b = self.class_atom()?;
                match (&a, &b) {
                    (ClassItem::Char(x), ClassItem::Char(y)) => {
                        if x > y {
                            return syn("range out of order in character class");
                        }
                        items.push(ClassItem::Range(*x, *y));
                    }
                    _ => {
                        if self.unicode {
                            return syn("invalid character class range");
                        }
                        // Annex B: the `-` is a literal.
                        items.push(a);
                        items.push(ClassItem::Char(ch('-')));
                        items.push(b);
                    }
                }
                continue;
            }
            items.push(a);
        }
        Ok(Class { negated, op: SetOp::Union, items })
    }

    fn class_atom(&mut self) -> PR<ClassItem> {
        let Some(c) = self.peek() else { return syn("unterminated character class") };
        if c != ch('\\') {
            self.pos += 1;
            return Ok(ClassItem::Char(c));
        }
        self.pos += 1;
        let Some(e) = self.peek() else { return syn("\\ at end of pattern") };
        if e == ch('b') {
            self.pos += 1;
            return Ok(ClassItem::Char(8));
        }
        if let Some(item) = self.class_escape_set()? {
            return Ok(item);
        }
        if !self.unicode {
            if e == ch('c') {
                // `\c` + digit or `_` (Annex B ClassControlLetter), else a lone backslash.
                match self.peek_at(1).and_then(char::from_u32) {
                    Some(l) if l.is_ascii_digit() || l == '_' => {
                        self.pos += 2;
                        return Ok(ClassItem::Char(l as u32 % 32));
                    }
                    Some(l) if l.is_ascii_alphabetic() => {}
                    _ => return Ok(ClassItem::Char(ch('\\'))),
                }
            }
            if (ch('1')..=ch('9')).contains(&e) {
                if e >= ch('8') {
                    self.pos += 1;
                    return Ok(ClassItem::Char(e));
                }
                return Ok(ClassItem::Char(self.legacy_octal()));
            }
        }
        if self.unicode && (ch('1')..=ch('9')).contains(&e) {
            return syn("invalid class escape");
        }
        Ok(ClassItem::Char(self.character_escape(true)?))
    }

    // ------------------------------------------------------------------ classes with v (set notation)

    fn class_v(&mut self) -> PR<Class> {
        self.depth += 1;
        if self.depth > 400 {
            return Err(RegexError::TooDeep);
        }
        let negated = self.eat('^');
        let mut items: Vec<ClassItem> = Vec::new();
        let mut op: Option<SetOp> = None;
        let mut first = true;
        loop {
            let Some(c) = self.peek() else { return syn("unterminated character class") };
            if c == ch(']') {
                self.pos += 1;
                break;
            }
            if self.looking_at("&&") || self.looking_at("--") {
                let this = if self.looking_at("&&") { SetOp::Intersection } else { SetOp::Subtraction };
                if first {
                    return syn("set operator without left operand");
                }
                match op {
                    None if items.len() == 1 && !matches!(items[0], ClassItem::Range(..)) => op = Some(this),
                    Some(o) if o == this => {}
                    _ => return syn("mixed set operators"),
                }
                self.pos += 2;
                if this == SetOp::Intersection && self.peek() == Some(ch('&')) {
                    return syn("invalid set operation");
                }
                let operand = self.class_set_operand()?;
                if matches!(operand, ClassItem::Range(..)) {
                    return syn("range as set operand");
                }
                items.push(operand);
                continue;
            }
            if op.is_some() {
                return syn("missing set operator");
            }
            let operand = self.class_set_operand()?;
            // A range `a-b`?
            if let ClassItem::Char(a) = operand {
                if self.peek() == Some(ch('-')) && self.peek_at(1) != Some(ch('-')) {
                    self.pos += 1;
                    let b = match self.class_set_operand()? {
                        ClassItem::Char(b) => b,
                        _ => return syn("invalid class set range"),
                    };
                    if a > b {
                        return syn("range out of order in character class");
                    }
                    items.push(ClassItem::Range(a, b));
                    first = false;
                    continue;
                }
            }
            items.push(operand);
            first = false;
        }
        let cls = Class { negated, op: op.unwrap_or(SetOp::Union), items };
        if negated && may_contain_strings(&cls) {
            return syn("negated class may contain strings");
        }
        self.depth -= 1;
        Ok(cls)
    }

    fn class_set_operand(&mut self) -> PR<ClassItem> {
        let Some(c) = self.peek() else { return syn("unterminated character class") };
        if c == ch('[') {
            self.pos += 1;
            return Ok(ClassItem::Nested(Box::new(self.class_v()?)));
        }
        if c == ch('\\') {
            self.pos += 1;
            let Some(e) = self.peek() else { return syn("\\ at end of pattern") };
            if e == ch('q') && self.peek_at(1) == Some(ch('{')) {
                self.pos += 2;
                let mut strings = Vec::new();
                let mut cur = Vec::new();
                loop {
                    let Some(x) = self.peek() else { return syn("unterminated \\q") };
                    if x == ch('}') {
                        self.pos += 1;
                        strings.push(core::mem::take(&mut cur));
                        break;
                    }
                    if x == ch('|') {
                        self.pos += 1;
                        strings.push(core::mem::take(&mut cur));
                        continue;
                    }
                    cur.push(self.class_set_character()?);
                }
                return Ok(ClassItem::Strings(strings));
            }
            if let Some(item) = self.class_escape_set()? {
                return Ok(item);
            }
            self.pos -= 1;
        }
        Ok(ClassItem::Char(self.class_set_character()?))
    }

    fn class_set_character(&mut self) -> PR<u32> {
        let Some(c) = self.peek() else { return syn("unterminated character class") };
        if c == ch('\\') {
            self.pos += 1;
            let Some(e) = self.peek() else { return syn("\\ at end of pattern") };
            if e == ch('b') {
                self.pos += 1;
                return Ok(8);
            }
            if let Some(cc) = char::from_u32(e) {
                if "&-!#%,:;<=>@`~".contains(cc) {
                    self.pos += 1;
                    return Ok(e);
                }
            }
            if (ch('1')..=ch('9')).contains(&e) {
                return syn("invalid class escape");
            }
            return self.character_escape(false);
        }
        let cc = char::from_u32(c).unwrap_or('\u{FFFD}');
        if "()[]{}/-|".contains(cc) {
            return syn("syntax character in class set must be escaped");
        }
        if self.peek_at(1) == Some(c) && "&!#$%*+,.:;<=>?@^`~".contains(cc) {
            return syn("reserved double punctuator in class set");
        }
        self.pos += 1;
        Ok(c)
    }
}

fn may_contain_strings(c: &Class) -> bool {
    let item_may = |i: &ClassItem| match i {
        ClassItem::Strings(ss) => ss.iter().any(|s| s.len() != 1),
        ClassItem::Property { name, value: None, .. } => STRING_PROPS.contains(&name.as_str()),
        ClassItem::Nested(n) => !n.negated && may_contain_strings(n),
        _ => false,
    };
    match c.op {
        SetOp::Union => c.items.iter().any(item_may),
        SetOp::Intersection => c.items.iter().all(item_may),
        SetOp::Subtraction => c.items.first().is_some_and(item_may),
    }
}
