//! Addresses, after the WHATWG "URL" standard: parsing, the setters of the `URL` class, serialization, hosts
//! (domains, IPv4, IPv6, Punycode).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum Path {
    /// `mailto:…`, `data:…`
    Opaque(String),
    List(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Url {
    pub scheme: String,
    pub username: String,
    pub password: String,
    /// Serialized; "" = the empty host.
    pub host: Option<String>,
    pub port: Option<u16>,
    pub path: Path,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

/// The parts that the setters of `URL` change.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Protocol,
    Username,
    Password,
    Host,
    Hostname,
    Port,
    Pathname,
    Search,
    Hash,
}

fn special_port(scheme: &str) -> Option<Option<u16>> {
    Some(match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        "ftp" => Some(21),
        "file" => None,
        _ => return None,
    })
}

// ---- percent encoding

fn c0(c: char) -> bool {
    (c as u32) < 0x20 || c as u32 > 0x7e
}
fn in_fragment(c: char) -> bool {
    c0(c) || matches!(c, ' ' | '"' | '<' | '>' | '`')
}
fn in_query(c: char) -> bool {
    c0(c) || matches!(c, ' ' | '"' | '#' | '<' | '>')
}
fn in_special_query(c: char) -> bool {
    in_query(c) || c == '\''
}
fn in_path(c: char) -> bool {
    in_query(c) || matches!(c, '?' | '^' | '`' | '{' | '}')
}
fn in_userinfo(c: char) -> bool {
    in_path(c) || matches!(c, '/' | ':' | ';' | '=' | '@' | '[' | '\\' | ']' | '|')
}

fn encode_char(c: char, set: fn(char) -> bool, out: &mut String) {
    if set(c) {
        let mut b = [0; 4];
        for x in c.encode_utf8(&mut b).bytes() {
            out.push_str(&format!("%{x:02X}"));
        }
    } else {
        out.push(c);
    }
}

fn encode(s: &str, set: fn(char) -> bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        encode_char(c, set, &mut out);
    }
    out
}

pub fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let hex = |i: usize| b.get(i).and_then(|c| (*c as char).to_digit(16));
    let mut i = 0;
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(x), Some(y)) => {
                out.push((x * 16 + y) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

// ---- hosts

fn forbidden_host(c: char) -> bool {
    matches!(c, '\0' | '\t' | '\n' | '\r' | ' ' | '#' | '/' | ':' | '<' | '>' | '?' | '@' | '[' | '\\' | ']' | '^' | '|')
}

fn parse_host(s: &str, special: bool) -> Option<String> {
    if let Some(r) = s.strip_prefix('[') {
        return Some(format!("[{}]", ipv6_text(&parse_ipv6(r.strip_suffix(']')?)?)));
    }
    if !special {
        if s.chars().any(forbidden_host) {
            return None;
        }
        return Some(encode(s, c0));
    }
    let domain = String::from_utf8_lossy(&percent_decode(s)).into_owned();
    let ascii = to_ascii(&domain)?;
    if ascii.is_empty() || ascii.chars().any(|c| forbidden_host(c) || c == '%' || c as u32 <= 0x1f || c == '\x7f') {
        return None;
    }
    // Ends in a number: it has to be an IPv4 address.
    let mut parts: Vec<&str> = ascii.split('.').collect();
    if parts.len() > 1 && parts.last() == Some(&"") {
        parts.pop();
    }
    let last = parts.last().copied().unwrap_or("");
    if (!last.is_empty() && last.bytes().all(|b| b.is_ascii_digit())) || ipv4_number(last).is_some() {
        return parse_ipv4(&ascii);
    }
    Some(ascii)
}

fn ipv4_number(s: &str) -> Option<u64> {
    if s.is_empty() {
        return None;
    }
    let (d, radix) = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        (h, 16)
    } else if s.len() >= 2 && s.starts_with('0') {
        (&s[1..], 8)
    } else {
        (s, 10)
    };
    if d.is_empty() {
        return Some(0);
    }
    if !d.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    Some(u64::from_str_radix(d, radix).unwrap_or(u64::MAX))
}

fn parse_ipv4(s: &str) -> Option<String> {
    let mut parts: Vec<&str> = s.split('.').collect();
    if parts.last() == Some(&"") && parts.len() > 1 {
        parts.pop();
    }
    if parts.len() > 4 {
        return None;
    }
    let n: Vec<u64> = parts.iter().map(|p| ipv4_number(p)).collect::<Option<_>>()?;
    let (last, first) = n.split_last()?;
    if first.iter().any(|x| *x > 255) || *last >= 256u64.pow(5 - n.len() as u32) {
        return None;
    }
    let mut ip = *last;
    for (i, x) in first.iter().enumerate() {
        ip += x * 256u64.pow(3 - i as u32);
    }
    Some(format!("{}.{}.{}.{}", ip >> 24 & 255, ip >> 16 & 255, ip >> 8 & 255, ip & 255))
}

fn parse_ipv6(s: &str) -> Option<[u16; 8]> {
    let c: Vec<char> = s.chars().collect();
    let at = |i: usize| c.get(i).copied();
    let mut a = [0u16; 8];
    let (mut piece, mut compress, mut i) = (0usize, None, 0usize);
    if at(0) == Some(':') {
        if at(1) != Some(':') {
            return None;
        }
        i = 2;
        piece = 1;
        compress = Some(1);
    }
    while let Some(ch) = at(i) {
        if piece == 8 {
            return None;
        }
        if ch == ':' {
            if compress.is_some() {
                return None;
            }
            i += 1;
            piece += 1;
            compress = Some(piece);
            continue;
        }
        let (mut v, mut len) = (0u32, 0);
        while len < 4 {
            match at(i).and_then(|c| c.to_digit(16)) {
                Some(d) => v = v * 16 + d,
                None => break,
            }
            i += 1;
            len += 1;
        }
        match at(i) {
            Some('.') => {
                if len == 0 || piece > 6 {
                    return None;
                }
                i -= len;
                let mut seen = 0;
                while at(i).is_some() {
                    let mut v: Option<u32> = None;
                    if seen > 0 {
                        if at(i) != Some('.') || seen >= 4 {
                            return None;
                        }
                        i += 1;
                    }
                    if !at(i).is_some_and(|c| c.is_ascii_digit()) {
                        return None;
                    }
                    while let Some(d) = at(i).and_then(|c| c.to_digit(10)) {
                        v = Some(match v {
                            None => d,
                            Some(0) => return None,
                            Some(v) => v * 10 + d,
                        });
                        if v.is_some_and(|v| v > 255) {
                            return None;
                        }
                        i += 1;
                    }
                    a[piece] = a[piece] * 256 + v? as u16;
                    seen += 1;
                    if seen == 2 || seen == 4 {
                        piece += 1;
                    }
                }
                if seen != 4 {
                    return None;
                }
                break;
            }
            Some(':') => {
                i += 1;
                at(i)?;
            }
            Some(_) => return None,
            None => {}
        }
        a[piece] = v as u16;
        piece += 1;
    }
    match compress {
        Some(k) => {
            let mut swaps = piece - k;
            piece = 7;
            while piece != 0 && swaps > 0 {
                a.swap(piece, k + swaps - 1);
                piece -= 1;
                swaps -= 1;
            }
        }
        None if piece != 8 => return None,
        None => {}
    }
    Some(a)
}

fn ipv6_text(a: &[u16; 8]) -> String {
    // The longest run of zeros (at least two).
    let (mut best, mut best_len) = (8, 1);
    let mut i = 0;
    while i < 8 {
        let mut n = 0;
        while i + n < 8 && a[i + n] == 0 {
            n += 1;
        }
        if n > best_len {
            (best, best_len) = (i, n);
        }
        i += n.max(1);
    }
    let mut out = String::new();
    let mut i = 0;
    while i < 8 {
        if i == best {
            out.push_str(if i == 0 { "::" } else { ":" });
            i += best_len;
            continue;
        }
        out.push_str(&format!("{:x}", a[i]));
        if i != 7 {
            out.push(':');
        }
        i += 1;
    }
    out
}

// ---- domains (UTS #46, with NFKC and case folding in place of its own mapping table)

fn to_ascii(domain: &str) -> Option<String> {
    // An ASCII name is taken as it is, even with a wrong "xn--" label.
    if domain.is_ascii() {
        return Some(domain.to_ascii_lowercase());
    }
    let kept: String = domain.chars().filter(|c| !ignored(*c)).map(|c| if matches!(c, '\u{3002}' | '\u{ff0e}' | '\u{ff61}') { '.' } else { c }).collect();
    let lower = |s: &str| -> String { s.chars().flat_map(|c| if c == 'ẞ' { "ß".chars().collect::<Vec<_>>() } else { c.to_lowercase().collect() }).collect() };
    let mapped = cyber_js::nfkc(&lower(&cyber_js::nfkc(&lower(&kept))));
    let mut out: Vec<String> = Vec::new();
    for label in mapped.split('.') {
        if let Some(p) = label.strip_prefix("xn--") {
            let u = punycode_decode(p)?;
            // It must be what encoding would give.
            if u.is_ascii() || !valid_label(&u) || cyber_js::nfkc(&lower(&u)) != u || punycode_encode(&u)? != p {
                return None;
            }
            out.push(label.to_string());
        } else if label.is_ascii() {
            out.push(label.to_string());
        } else {
            if !valid_label(label) {
                return None;
            }
            out.push(format!("xn--{}", punycode_encode(label)?));
        }
    }
    Some(out.join("."))
}

fn ignored(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{200b}' | '\u{2060}' | '\u{2064}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}' | '\u{180b}'..='\u{180d}')
}

fn valid_label(l: &str) -> bool {
    !l.chars().any(|c| {
        matches!(c, '\u{fffd}' | '\u{80}'..='\u{9f}' | '\u{e000}'..='\u{f8ff}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2028}' | '\u{2029}' | '\u{fdd0}'..='\u{fdef}' | '\u{fff0}'..='\u{ffff}' | '\u{e0000}'..='\u{e0fff}')
    }) && !l.starts_with(|c: char| matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{20d0}'..='\u{20ff}'))
}

/// RFC 3492.
fn adapt(mut delta: u32, points: u32, first: bool) -> u32 {
    delta = if first { delta / 700 } else { delta / 2 };
    delta += delta / points;
    let mut k = 0;
    while delta > 455 {
        delta /= 35;
        k += 36;
    }
    k + 36 * delta / (delta + 38)
}

fn punycode_encode(s: &str) -> Option<String> {
    let input: Vec<u32> = s.chars().map(|c| c as u32).collect();
    let mut out: String = s.chars().filter(|c| c.is_ascii()).collect();
    let b = out.len() as u32;
    let mut h = b;
    if b > 0 {
        out.push('-');
    }
    let (mut n, mut delta, mut bias) = (128u32, 0u32, 72u32);
    while (h as usize) < input.len() {
        let m = input.iter().copied().filter(|c| *c >= n).min()?;
        delta = delta.checked_add((m - n).checked_mul(h + 1)?)?;
        n = m;
        for &c in &input {
            if c < n {
                delta = delta.checked_add(1)?;
            }
            if c == n {
                let (mut q, mut k) = (delta, 36);
                loop {
                    let t = if k <= bias { 1 } else if k >= bias + 26 { 26 } else { k - bias };
                    let digit = if q < t { q } else { t + (q - t) % (36 - t) };
                    out.push(if digit < 26 { (b'a' + digit as u8) as char } else { (b'0' + (digit - 26) as u8) as char });
                    if q < t {
                        break;
                    }
                    q = (q - t) / (36 - t);
                    k += 36;
                }
                bias = adapt(delta, h + 1, h == b);
                delta = 0;
                h += 1;
            }
        }
        delta += 1;
        n += 1;
    }
    Some(out)
}

fn punycode_decode(s: &str) -> Option<String> {
    let (basic, ext) = match s.rfind('-') {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => ("", s),
    };
    if !s.is_ascii() || ext.is_empty() {
        return None;
    }
    let mut out: Vec<char> = basic.chars().collect();
    let (mut n, mut i, mut bias) = (128u32, 0u32, 72u32);
    let mut it = ext.bytes().peekable();
    while it.peek().is_some() {
        let (old, mut w, mut k) = (i, 1u32, 36);
        loop {
            let digit = match it.next()? {
                c @ b'a'..=b'z' => c - b'a',
                c @ b'A'..=b'Z' => c - b'A',
                c @ b'0'..=b'9' => c - b'0' + 26,
                _ => return None,
            } as u32;
            i = i.checked_add(digit.checked_mul(w)?)?;
            let t = if k <= bias { 1 } else if k >= bias + 26 { 26 } else { k - bias };
            if digit < t {
                break;
            }
            w = w.checked_mul(36 - t)?;
            k += 36;
        }
        let len = out.len() as u32 + 1;
        bias = adapt(i - old, len, old == 0);
        n = n.checked_add(i / len)?;
        i %= len;
        out.insert(i as usize, char::from_u32(n)?);
        i += 1;
    }
    Some(out.into_iter().collect())
}

// ---- the parser

fn windows_drive(s: &str, normalized: bool) -> bool {
    let b = s.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && (b[1] == b':' || (!normalized && b[1] == b'|'))
}

fn starts_with_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && s.is_char_boundary(2) && windows_drive(&s[..2], false) && (b.len() == 2 || matches!(b[2], b'/' | b'\\' | b'?' | b'#'))
}

fn single_dot(s: &str) -> bool {
    matches!(s.to_ascii_lowercase().as_str(), "." | "%2e")
}
fn double_dot(s: &str) -> bool {
    matches!(s.to_ascii_lowercase().as_str(), ".." | ".%2e" | "%2e." | "%2e%2e")
}

impl Url {
    pub fn is_special(&self) -> bool {
        special_port(&self.scheme).is_some()
    }
    fn default_port(&self) -> Option<u16> {
        special_port(&self.scheme).flatten()
    }

    fn empty() -> Url {
        Url { scheme: String::new(), username: String::new(), password: String::new(), host: None, port: None, path: Path::List(Vec::new()), query: None, fragment: None }
    }

    /// The basic URL parser, without a state override.
    pub fn parse(input: &str, base: Option<&Url>) -> Option<Url> {
        let input = input.trim_matches(|c: char| c <= ' ');
        let clean: String = input.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
        let (rest, fragment) = match clean.find('#') {
            Some(i) => (&clean[..i], Some(encode(&clean[i + 1..], in_fragment))),
            None => (clean.as_str(), None),
        };
        let mut u = Url::empty();
        let scheme_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')));
        let has_scheme = rest.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme_end.is_some_and(|i| rest[i..].starts_with(':'));
        if has_scheme {
            let i = scheme_end.unwrap_or(0);
            u.scheme = rest[..i].to_ascii_lowercase();
            let after = &rest[i + 1..];
            if u.scheme == "file" {
                u.parse_file(after, base.filter(|b| b.scheme == "file"))?;
            } else if u.is_special() {
                let slashes = after.starts_with("//");
                match base.filter(|b| b.scheme == u.scheme && !slashes) {
                    Some(b) => u.parse_relative(after, b)?,
                    None => u.parse_authority(after.trim_start_matches(['/', '\\']))?,
                }
            } else if let Some(r) = after.strip_prefix("//") {
                u.parse_authority(r)?;
            } else if after.starts_with('/') {
                u.parse_path_and_query(after);
            } else {
                let (p, q) = split_query(after);
                // Trailing spaces of an opaque path are encoded when a query or fragment follows.
                u.path = Path::Opaque(opaque_path(p, q.is_some() || fragment.is_some()));
                u.query = q.map(|q| encode(q, in_query));
            }
        } else {
            let b = base?;
            if let Path::Opaque(_) = b.path {
                if !rest.is_empty() || fragment.is_none() {
                    return None;
                }
                u = b.clone();
            } else {
                u.scheme = b.scheme.clone();
                if b.scheme == "file" { u.parse_file(rest, Some(b))? } else { u.parse_relative(rest, b)? }
            }
        }
        u.fragment = fragment;
        Some(u)
    }

    fn slash(&self, c: Option<char>) -> bool {
        c == Some('/') || (c == Some('\\') && self.is_special())
    }

    /// "relative state"
    fn parse_relative(&mut self, s: &str, b: &Url) -> Option<()> {
        let mut c = s.chars();
        if self.slash(c.next()) {
            if self.slash(c.next()) {
                let r = if self.is_special() { s.trim_start_matches(['/', '\\']) } else { &s[2..] };
                return self.parse_authority(r);
            }
            self.copy_authority(b);
            self.parse_path_and_query(s);
            return Some(());
        }
        self.copy_authority(b);
        self.path = b.path.clone();
        if s.is_empty() {
            self.query = b.query.clone();
        } else if let Some(q) = s.strip_prefix('?') {
            self.set_query(q);
        } else {
            self.shorten();
            self.continue_path(s);
        }
        Some(())
    }

    fn copy_authority(&mut self, b: &Url) {
        self.username = b.username.clone();
        self.password = b.password.clone();
        self.host = b.host.clone();
        self.port = b.port;
    }

    fn set_query(&mut self, q: &str) {
        self.query = Some(encode(q, if self.is_special() { in_special_query } else { in_query }));
    }

    fn shorten(&mut self) {
        let file = self.scheme == "file";
        if let Path::List(p) = &mut self.path {
            if file && p.len() == 1 && windows_drive(&p[0], true) {
                return;
            }
            p.pop();
        }
    }

    /// `s` starts after "//".
    fn parse_authority(&mut self, s: &str) -> Option<()> {
        let end = s.find(|c| matches!(c, '/' | '?') || (c == '\\' && self.is_special())).unwrap_or(s.len());
        let (auth, rest) = s.split_at(end);
        let host = match auth.rfind('@') {
            Some(i) => {
                let (user, pass) = auth[..i].split_once(':').unwrap_or((&auth[..i], ""));
                self.username = encode(user, in_userinfo);
                self.password = encode(pass, in_userinfo);
                if auth.len() == i + 1 {
                    return None;
                }
                &auth[i + 1..]
            }
            None => auth,
        };
        let (h, port) = split_port(host);
        if h.is_empty() && (self.is_special() || port.is_some()) {
            return None;
        }
        self.host = Some(if h.is_empty() { String::new() } else { parse_host(h, self.is_special())? });
        if let Some(p) = port.filter(|p| !p.is_empty()) {
            if !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n = p.trim_start_matches('0');
            let n: u16 = if n.is_empty() { 0 } else { n.parse().ok()? };
            self.port = if self.default_port() == Some(n) { None } else { Some(n) };
        }
        self.parse_path_and_query(rest);
        Some(())
    }

    fn parse_file(&mut self, s: &str, base: Option<&Url>) -> Option<()> {
        self.host = Some(String::new());
        let is_slash = |c: Option<char>| matches!(c, Some('/' | '\\'));
        let mut c = s.chars();
        if is_slash(c.next()) {
            if is_slash(c.next()) {
                // "file host state"
                let r = &s[2..];
                let end = r.find(['/', '\\', '?']).unwrap_or(r.len());
                let h = &r[..end];
                if windows_drive(h, false) {
                    self.parse_path_and_query(r);
                    return Some(());
                }
                if !h.is_empty() {
                    let host = parse_host(h, true)?;
                    self.host = Some(if host == "localhost" { String::new() } else { host });
                }
                self.parse_path_and_query(&r[end..]);
                return Some(());
            }
            if let Some(b) = base {
                self.host = b.host.clone();
                if !starts_with_drive(&s[1..]) {
                    if let Path::List(p) = &b.path {
                        if let Some(d) = p.first().filter(|d| windows_drive(d, true)) {
                            self.path = Path::List(alloc::vec![d.clone()]);
                        }
                    }
                }
            }
            self.continue_path(&s[1..]);
            return Some(());
        }
        if let Some(b) = base {
            self.host = b.host.clone();
            self.path = b.path.clone();
            if s.is_empty() {
                self.query = b.query.clone();
            } else if let Some(q) = s.strip_prefix('?') {
                self.set_query(q);
            } else {
                if starts_with_drive(s) {
                    self.path = Path::List(Vec::new());
                } else {
                    self.shorten();
                }
                self.continue_path(s);
            }
            return Some(());
        }
        self.continue_path(s);
        Some(())
    }

    /// "path start state": `s` begins with a slash, '?' or nothing.
    fn parse_path_and_query(&mut self, s: &str) {
        let (p, q) = split_query(s);
        self.path = Path::List(Vec::new());
        if self.is_special() || !p.is_empty() {
            let p = if self.slash(p.chars().next()) { &p[1..] } else { p };
            self.segments(p);
        }
        if let Some(q) = q {
            self.set_query(q);
        }
    }

    fn continue_path(&mut self, s: &str) {
        let (p, q) = split_query(s);
        self.segments(p);
        if let Some(q) = q {
            self.set_query(q);
        }
    }

    /// "path state" over the text after the first slash.
    fn segments(&mut self, p: &str) {
        let special = self.is_special();
        let file = self.scheme == "file";
        let parts: Vec<&str> = if special { p.split(['/', '\\']).collect() } else { p.split('/').collect() };
        let n = parts.len();
        for (i, raw) in parts.into_iter().enumerate() {
            let last = i + 1 == n;
            let mut seg = encode(raw, in_path);
            if double_dot(&seg) {
                self.shorten();
                if last {
                    self.push(String::new());
                }
            } else if single_dot(&seg) {
                if last {
                    self.push(String::new());
                }
            } else {
                if file && matches!(&self.path, Path::List(l) if l.is_empty()) && windows_drive(&seg, false) {
                    seg.replace_range(1..2, ":");
                }
                self.push(seg);
            }
        }
    }

    fn push(&mut self, s: String) {
        if let Path::List(l) = &mut self.path {
            l.push(s);
        }
    }

    // ---- serialization

    pub fn path_text(&self) -> String {
        match &self.path {
            Path::Opaque(s) => s.clone(),
            Path::List(l) => l.iter().fold(String::new(), |a, s| a + "/" + s),
        }
    }

    pub fn host_text(&self) -> String {
        match (&self.host, self.port) {
            (None, _) => String::new(),
            (Some(h), None) => h.clone(),
            (Some(h), Some(p)) => format!("{h}:{p}"),
        }
    }

    pub fn href(&self) -> String {
        let mut out = format!("{}:", self.scheme);
        if self.host.is_some() {
            out.push_str("//");
            if !self.username.is_empty() || !self.password.is_empty() {
                out.push_str(&self.username);
                if !self.password.is_empty() {
                    out.push(':');
                    out.push_str(&self.password);
                }
                out.push('@');
            }
            out.push_str(&self.host_text());
        } else if matches!(&self.path, Path::List(l) if l.len() > 1 && l[0].is_empty()) {
            out.push_str("/.");
        }
        out.push_str(&self.path_text());
        if let Some(q) = &self.query {
            out.push('?');
            out.push_str(q);
        }
        if let Some(f) = &self.fragment {
            out.push('#');
            out.push_str(f);
        }
        out
    }

    pub fn origin(&self) -> String {
        match self.scheme.as_str() {
            "http" | "https" | "ws" | "wss" | "ftp" => format!("{}://{}", self.scheme, self.host_text()),
            "blob" => Url::parse(&self.path_text(), None).filter(|u| matches!(u.scheme.as_str(), "http" | "https")).map_or_else(|| "null".into(), |u| u.origin()),
            _ => "null".into(),
        }
    }

    /// The setters of the `URL` class.
    pub fn set(&mut self, part: Part, value: &str) {
        let clean: String = value.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
        let opaque = matches!(self.path, Path::Opaque(_));
        let no_login = self.host.as_deref().is_none_or(str::is_empty) || self.scheme == "file";
        match part {
            Part::Protocol => {
                let end = clean.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))).unwrap_or(clean.len());
                let s = clean[..end].to_ascii_lowercase();
                if !s.starts_with(|c: char| c.is_ascii_alphabetic()) || !(end == clean.len() || clean[end..].starts_with(':')) {
                    return;
                }
                if special_port(&s).is_some() != self.is_special()
                    || (s == "file" && (!self.username.is_empty() || !self.password.is_empty() || self.port.is_some()))
                    || (self.scheme == "file" && self.host.as_deref() == Some(""))
                {
                    return;
                }
                self.scheme = s;
                if self.port == self.default_port() {
                    self.port = None;
                }
            }
            Part::Username if !no_login => self.username = encode(value, in_userinfo),
            Part::Password if !no_login => self.password = encode(value, in_userinfo),
            Part::Username | Part::Password => {}
            Part::Host | Part::Hostname => {
                if opaque {
                    return;
                }
                let end = clean.find(|c| matches!(c, '/' | '?' | '#') || (c == '\\' && self.is_special())).unwrap_or(clean.len());
                let (h, port) = split_port(&clean[..end]);
                if part == Part::Hostname && port.is_some() {
                    return;
                }
                if h.is_empty() && (port.is_some() || (self.is_special() && self.scheme != "file") || !self.username.is_empty() || !self.password.is_empty() || self.port.is_some()) {
                    return;
                }
                if self.scheme == "file" && port.is_some() {
                    return;
                }
                let host = if h.is_empty() {
                    String::new()
                } else {
                    match parse_host(h, self.is_special()) {
                        Some(h) => h,
                        None => return,
                    }
                };
                self.host = Some(if self.scheme == "file" && host == "localhost" { String::new() } else { host });
                if let Some(p) = port {
                    self.set_port(p);
                }
            }
            Part::Port if !no_login => {
                if value.is_empty() { self.port = None } else { self.set_port(&clean) }
            }
            Part::Port => {}
            Part::Pathname => {
                if opaque {
                    return;
                }
                self.path = Path::List(Vec::new());
                let s = if self.slash(clean.chars().next()) { &clean[1..] } else { clean.as_str() };
                if self.is_special() || !clean.is_empty() || self.host.is_none() {
                    self.segments(s);
                }
            }
            Part::Search => {
                if value.is_empty() {
                    self.query = None;
                    self.strip_opaque();
                } else {
                    self.set_query(clean.strip_prefix('?').unwrap_or(&clean));
                }
            }
            Part::Hash => {
                if value.is_empty() {
                    self.fragment = None;
                    self.strip_opaque();
                } else {
                    self.fragment = Some(encode(clean.strip_prefix('#').unwrap_or(&clean), in_fragment));
                }
            }
        }
    }

    fn strip_opaque(&mut self) {}

    fn set_port(&mut self, s: &str) {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        if end == 0 {
            return;
        }
        let n = s[..end].trim_start_matches('0');
        let n: u16 = match if n.is_empty() { Ok(0) } else { n.parse() } {
            Ok(n) => n,
            Err(_) => return,
        };
        self.port = if self.default_port() == Some(n) { None } else { Some(n) };
    }
}

/// An opaque path; its last trailing space is encoded when something follows it.
fn opaque_path(p: &str, followed: bool) -> String {
    let mut s = encode(p, c0);
    if followed && s.ends_with(' ') {
        s.pop();
        s.push_str("%20");
    }
    s
}

fn split_query(s: &str) -> (&str, Option<&str>) {
    match s.find('?') {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    }
}

/// Splits at the ':' before a port (not one inside "[…]").
fn split_port(s: &str) -> (&str, Option<&str>) {
    let mut inside = false;
    for (i, c) in s.char_indices() {
        match c {
            '[' => inside = true,
            ']' => inside = false,
            ':' if !inside => return (&s[..i], Some(&s[i + 1..])),
            _ => {}
        }
    }
    (s, None)
}

/// `r` made absolute against `base`; `None` = not a valid address.
pub fn resolve(r: &str, base: &str) -> Option<String> {
    let b = Url::parse(base, None);
    Url::parse(r, b.as_ref()).map(|u| u.href())
}
