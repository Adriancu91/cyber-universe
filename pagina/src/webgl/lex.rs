//! The preprocessor and the tokens of GLSL ES (The OpenGL ES Shading Language 1.00 and 3.00, chapter 3).

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, PartialEq, Debug)]
pub enum T {
    Id(Rc<str>),
    Int(i32),
    Uint(u32),
    Float(f32),
    Op(&'static str),
    End,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub t: T,
    pub line: u32,
}

/// A mistake in the program: the line and what is wrong.
pub type Wrong = (u32, String);

const OPS: &[&str] = &[
    "<<=", ">>=", "++", "--", "<=", ">=", "==", "!=", "&&", "||", "^^", "<<", ">>", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "(", ")", "[", "]", "{", "}", ".", ",", "+", "-", "!", "~", "*", "/", "%", "<",
    ">", "&", "^", "|", "?", ":", "=", ";", "#",
];
/// The most tokens that a program may have after its macros are written out.
const MOST: usize = 400_000;

#[derive(Clone)]
struct Macro {
    args: Option<Vec<Rc<str>>>,
    body: Vec<Tok>,
}

pub struct Source {
    pub toks: Vec<Tok>,
    /// 100 or 300
    pub version: u32,
    /// The extensions that the program has enabled.
    pub extensions: Vec<String>,
}

struct Pre<'a> {
    macros: BTreeMap<Rc<str>, Macro>,
    out: Vec<Tok>,
    version: u32,
    extensions: Vec<String>,
    allowed: &'a [&'a str],
}

/// Comments become a space; their ends of line stay, so that the lines keep their numbers.
fn plain(src: &str) -> Result<String, Wrong> {
    let b = src.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let (mut i, mut line) = (0, 1);
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                out.push(b' ');
                loop {
                    if i + 1 >= b.len() {
                        return Err((line, "'*/' : the comment has no end".into()));
                    }
                    if b[i] == b'*' && b[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    if b[i] == b'\n' {
                        out.push(b'\n');
                        line += 1;
                    }
                    i += 1;
                }
            }
            b'\r' => {
                if b.get(i + 1) != Some(&b'\n') {
                    out.push(b'\n');
                    line += 1;
                }
                i += 1;
            }
            c => {
                line += (c == b'\n') as u32;
                // (Letters outside ASCII can only stand in comments.)
                out.push(if c < 128 { c } else { b'$' });
                i += 1;
            }
        }
    }
    Ok(String::from_utf8(out).unwrap_or_default())
}

fn number(s: &str, line: u32) -> Result<(T, usize), Wrong> {
    let b = s.as_bytes();
    let bad = || (line, format!("'{}' : not a number", s.chars().take(12).collect::<String>()));
    let digits = |from: usize, hex: bool| b[from..].iter().take_while(|c| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() }).count();
    let whole = |text: &str, radix: u32, n: usize| -> Result<(T, usize), Wrong> {
        let v = u32::from_str_radix(text, radix).map_err(|_| (line, format!("'{text}' : the number is too large")))?;
        Ok(if matches!(b.get(n), Some(b'u' | b'U')) { (T::Uint(v), n + 1) } else { (T::Int(v as i32), n) })
    };
    if b[0] == b'0' && matches!(b.get(1), Some(b'x' | b'X')) {
        let n = digits(2, true);
        return if n == 0 { Err(bad()) } else { whole(&s[2..2 + n], 16, 2 + n) };
    }
    let mut n = digits(0, false);
    let mut float = false;
    if b.get(n) == Some(&b'.') {
        float = true;
        n += 1;
        n += digits(n, false);
    }
    if matches!(b.get(n), Some(b'e' | b'E')) {
        let sign = matches!(b.get(n + 1), Some(b'+' | b'-')) as usize;
        let d = digits(n + 1 + sign, false);
        if d == 0 {
            return Err(bad());
        }
        float = true;
        n += 1 + sign + d;
    }
    if !float {
        return if b[0] == b'0' && n > 1 { whole(&s[1..n], 8, n) } else { whole(&s[..n], 10, n) };
    }
    let v = s[..n].parse::<f32>().map_err(|_| bad())?;
    Ok((T::Float(v), n + matches!(b.get(n), Some(b'f' | b'F')) as usize))
}

fn tokens(s: &str, line: u32) -> Result<Vec<Tok>, Wrong> {
    let b = s.as_bytes();
    let (mut i, mut line, mut out) = (0, line, Vec::new());
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            i += 1;
        } else if c.is_ascii_whitespace() || c == 0x0b {
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let n = b[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
            out.push(Tok { t: T::Id(s[i..i + n].into()), line });
            i += n;
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|c| c.is_ascii_digit())) {
            let (t, n) = number(&s[i..], line)?;
            out.push(Tok { t, line });
            i += n;
        } else {
            let Some(op) = OPS.iter().find(|o| s[i..].starts_with(**o)) else { return Err((line, format!("'{}' : this character has no place here", c as char))) };
            out.push(Tok { t: T::Op(op), line });
            i += op.len();
        }
    }
    Ok(out)
}

pub fn read(src: &str, allowed: &[&str]) -> Result<Source, Wrong> {
    let text = plain(src)?;
    let mut p = Pre { macros: BTreeMap::new(), out: Vec::new(), version: 100, extensions: Vec::new(), allowed };
    // "#version 300 es" may only be the very first line.
    if text.starts_with("#version") {
        let line = text.lines().next().unwrap_or("");
        let w: Vec<&str> = line[8..].split_whitespace().collect();
        p.version = match w[..] {
            ["300", "es"] => 300,
            ["100"] => 100,
            _ => return Err((1, "'version' : this version of the language is not known".into())),
        };
    }
    p.define("GL_ES", 1);
    p.define("__VERSION__", p.version as i32);
    p.define("GL_FRAGMENT_PRECISION_HIGH", 1);
    for e in allowed {
        p.define(e, 1);
    }
    // For each open #if: is this part read, has one part been read, has there been an #else, is the whole of it read.
    let mut ifs: Vec<(bool, bool, bool, bool)> = Vec::new();
    let mut pending: Vec<Tok> = Vec::new();
    let mut lines = text.split('\n').enumerate();
    while let Some((i, l)) = lines.next() {
        let first = i as u32 + 1;
        // A backslash at the end joins the next line to this one.
        let mut l = alloc::borrow::Cow::Borrowed(l);
        while l.ends_with('\\') {
            let mut t = l[..l.len() - 1].to_string();
            let Some((_, more)) = lines.next() else { break };
            t.push_str(more);
            l = t.into();
        }
        let reading = ifs.iter().all(|f| f.0);
        let trimmed = l.trim_start();
        if !trimmed.starts_with('#') {
            if reading {
                pending.extend(tokens(&l, first)?);
            }
            continue;
        }
        let body = trimmed[1..].trim();
        let n = body.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
        let (word, rest) = (&body[..n], &body[n..]);
        if reading && !pending.is_empty() {
            let t = core::mem::take(&mut pending);
            p.expand_out(&t)?;
        }
        match word {
            "ifdef" | "ifndef" => {
                let yes = reading && p.known(rest.trim()) == (word == "ifdef");
                ifs.push((yes, yes, false, reading));
            }
            "if" => {
                let yes = reading && p.condition(rest, first)?;
                ifs.push((yes, yes, false, reading));
            }
            "elif" | "else" => {
                let Some(f) = ifs.last().copied() else { return Err((first, format!("'{word}' : there is no #if"))) };
                if f.2 {
                    return Err((first, format!("'{word}' : after #else")));
                }
                let yes = f.3 && !f.1 && (word == "else" || p.condition(rest, first)?);
                let k = ifs.len() - 1;
                ifs[k] = (yes, f.1 || yes, word == "else", f.3);
            }
            "endif" => {
                if ifs.pop().is_none() {
                    return Err((first, "'endif' : there is no #if".into()));
                }
            }
            _ if !reading => {}
            "define" => p.directive_define(rest, first)?,
            "undef" => {
                p.macros.remove(rest.trim());
            }
            "error" => return Err((first, format!("'#error' : {}", rest.trim()))),
            "extension" => p.extension(rest, first)?,
            "version" => {
                if first != 1 || !l.starts_with('#') {
                    return Err((first, "'#version' : must be the first thing in the program".into()));
                }
            }
            "pragma" | "line" | "" => {}
            _ => return Err((first, format!("'{word}' : not a directive"))),
        }
    }
    if !ifs.is_empty() {
        return Err((text.split('\n').count() as u32, "'#if' : has no #endif".into()));
    }
    p.expand_out(&pending)?;
    let line = p.out.last().map_or(1, |t| t.line);
    p.out.push(Tok { t: T::End, line });
    Ok(Source { toks: p.out, version: p.version, extensions: p.extensions })
}

impl Pre<'_> {
    fn define(&mut self, name: &str, v: i32) {
        self.macros.insert(name.into(), Macro { args: None, body: vec![Tok { t: T::Int(v), line: 0 }] });
    }
    fn known(&self, name: &str) -> bool {
        matches!(name, "__LINE__" | "__FILE__") || self.macros.contains_key(name)
    }
    fn extension(&mut self, rest: &str, line: u32) -> Result<(), Wrong> {
        let (name, what) = rest.split_once(':').ok_or((line, "'extension' : needs a name and a behaviour".to_string()))?;
        let (name, what) = (name.trim(), what.trim());
        if !matches!(what, "enable" | "require" | "warn" | "disable") {
            return Err((line, format!("'{what}' : not a behaviour")));
        }
        if name == "all" {
            return if matches!(what, "enable" | "require") { Err((line, "'all' : cannot be enabled".into())) } else { Ok(()) };
        }
        if !self.allowed.contains(&name) {
            return if what == "require" { Err((line, format!("'{name}' : extension is not supported"))) } else { Ok(()) };
        }
        self.extensions.retain(|e| e != name);
        if what != "disable" {
            self.extensions.push(name.into());
        }
        Ok(())
    }
    fn directive_define(&mut self, rest: &str, line: u32) -> Result<(), Wrong> {
        let rest = rest.trim_start();
        let n = rest.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
        let name = &rest[..n];
        if name.is_empty() || name.as_bytes()[0].is_ascii_digit() {
            return Err((line, "'define' : needs a name".into()));
        }
        if name.starts_with("GL_") || name.contains("__") && self.version == 100 && self.known(name) {
            return Err((line, format!("'{name}' : this name is reserved")));
        }
        let (args, body) = if rest[n..].starts_with('(') {
            let (list, body) = rest[n + 1..].split_once(')').ok_or((line, format!("'{name}' : ')' is missing")))?;
            let list = list.trim();
            (Some(if list.is_empty() { Vec::new() } else { list.split(',').map(|a| Rc::from(a.trim())).collect() }), body)
        } else {
            (None, &rest[n..])
        };
        let body = tokens(body, line)?;
        self.macros.insert(name.into(), Macro { args, body });
        Ok(())
    }
    fn expand_out(&mut self, src: &[Tok]) -> Result<(), Wrong> {
        let mut out = core::mem::take(&mut self.out);
        let r = self.expand(src, &mut Vec::new(), &mut out);
        self.out = out;
        r
    }
    fn expand(&self, src: &[Tok], hidden: &mut Vec<Rc<str>>, out: &mut Vec<Tok>) -> Result<(), Wrong> {
        let mut i = 0;
        while let Some(tok) = src.get(i) {
            i += 1;
            let line = tok.line;
            if out.len() > MOST || hidden.len() > 60 {
                return Err((line, "the program is too long".into()));
            }
            let T::Id(name) = &tok.t else {
                out.push(tok.clone());
                continue;
            };
            match &**name {
                "__LINE__" => {
                    out.push(Tok { t: T::Int(line as i32), line });
                    continue;
                }
                "__FILE__" => {
                    out.push(Tok { t: T::Int(0), line });
                    continue;
                }
                _ => {}
            }
            let m = match self.macros.get(name) {
                Some(m) if !hidden.contains(name) => m,
                _ => {
                    out.push(tok.clone());
                    continue;
                }
            };
            let body: Vec<Tok> = match &m.args {
                None => m.body.iter().map(|t| Tok { t: t.t.clone(), line }).collect(),
                Some(names) => {
                    if src.get(i).is_none_or(|t| t.t != T::Op("(")) {
                        out.push(tok.clone());
                        continue;
                    }
                    let (mut depth, mut args, mut now) = (0, Vec::new(), Vec::new());
                    loop {
                        let Some(t) = src.get(i) else { return Err((line, format!("'{name}' : the macro has no ')'"))) };
                        i += 1;
                        match t.t {
                            T::Op("(") => {
                                depth += 1;
                                if depth == 1 {
                                    continue;
                                }
                            }
                            T::Op(")") => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            T::Op(",") if depth == 1 => {
                                args.push(core::mem::take(&mut now));
                                continue;
                            }
                            _ => {}
                        }
                        now.push(t.clone());
                    }
                    if !(names.is_empty() && now.is_empty()) {
                        args.push(now);
                    }
                    if args.len() != names.len() {
                        return Err((line, format!("'{name}' : the macro takes {} arguments", names.len())));
                    }
                    let mut full = Vec::with_capacity(args.len());
                    for a in &args {
                        let mut o = Vec::new();
                        hidden.push("".into());
                        let r = self.expand(a, hidden, &mut o);
                        hidden.pop();
                        r?;
                        full.push(o);
                    }
                    let mut b = Vec::new();
                    for t in &m.body {
                        match &t.t {
                            T::Id(n) if names.contains(n) => {
                                let k = names.iter().position(|x| x == n).unwrap_or(0);
                                b.extend(full[k].iter().cloned());
                            }
                            _ => b.push(Tok { t: t.t.clone(), line }),
                        }
                        if b.len() > MOST {
                            return Err((line, "the program is too long".into()));
                        }
                    }
                    b
                }
            };
            hidden.push(name.clone());
            let r = self.expand(&body, hidden, out);
            hidden.pop();
            r?;
        }
        Ok(())
    }
    fn condition(&mut self, text: &str, line: u32) -> Result<bool, Wrong> {
        let raw = tokens(text, line)?;
        // `defined X` is answered before the macros are written out.
        let (mut t, mut i) = (Vec::new(), 0);
        while i < raw.len() {
            if raw[i].t == T::Id("defined".into()) {
                let open = raw.get(i + 1).is_some_and(|t| t.t == T::Op("("));
                let Some(T::Id(n)) = raw.get(i + 1 + open as usize).map(|t| &t.t) else { return Err((line, "'defined' : needs a name".into())) };
                t.push(Tok { t: T::Int(self.known(n) as i32), line });
                i += 2 + 2 * open as usize;
            } else {
                t.push(raw[i].clone());
                i += 1;
            }
        }
        let mut out = Vec::new();
        self.expand(&t, &mut Vec::new(), &mut out)?;
        let mut at = 0;
        let v = sum(&out, &mut at, 0, 0).filter(|_| at == out.len());
        v.map(|v| v != 0).ok_or((line, "'#if' : the condition cannot be read".into()))
    }
}

/// The value of a condition, by the strength of its operators.
fn sum(t: &[Tok], at: &mut usize, least: u8, depth: u32) -> Option<i64> {
    if depth > 60 {
        return None;
    }
    let tok = t.get(*at)?;
    *at += 1;
    let mut a = match &tok.t {
        T::Int(v) => *v as i64,
        T::Uint(v) => *v as i64,
        T::Op("(") => {
            let v = sum(t, at, 0, depth + 1)?;
            if t.get(*at)?.t != T::Op(")") {
                return None;
            }
            *at += 1;
            v
        }
        T::Op("-") => sum(t, at, 11, depth + 1)?.wrapping_neg(),
        T::Op("+") => sum(t, at, 11, depth + 1)?,
        T::Op("!") => (sum(t, at, 11, depth + 1)? == 0) as i64,
        T::Op("~") => !sum(t, at, 11, depth + 1)?,
        // (An undefined name is a mistake in the standard; everybody reads it as 0.)
        T::Id(_) => 0,
        _ => return None,
    };
    while let Some(T::Op(op)) = t.get(*at).map(|t| &t.t) {
        let p = match *op {
            "||" => 1,
            "&&" => 2,
            "|" => 3,
            "^" => 4,
            "&" => 5,
            "==" | "!=" => 6,
            "<" | ">" | "<=" | ">=" => 7,
            "<<" | ">>" => 8,
            "+" | "-" => 9,
            "*" | "/" | "%" => 10,
            _ => break,
        };
        if p <= least {
            break;
        }
        *at += 1;
        let b = sum(t, at, p, depth + 1)?;
        a = match *op {
            "||" => (a != 0 || b != 0) as i64,
            "&&" => (a != 0 && b != 0) as i64,
            "|" => a | b,
            "^" => a ^ b,
            "&" => a & b,
            "==" => (a == b) as i64,
            "!=" => (a != b) as i64,
            "<" => (a < b) as i64,
            ">" => (a > b) as i64,
            "<=" => (a <= b) as i64,
            ">=" => (a >= b) as i64,
            "<<" => a.checked_shl(b as u32).unwrap_or(0),
            ">>" => a.checked_shr(b as u32).unwrap_or(0),
            "+" => a.wrapping_add(b),
            "-" => a.wrapping_sub(b),
            "*" => a.wrapping_mul(b),
            "/" => a.checked_div(b)?,
            _ => a.checked_rem(b)?,
        };
    }
    Some(a)
}
