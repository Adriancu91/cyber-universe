//! E-mail (P6-TUF-97, row 10 of the TUF lab queue, plan step 5.6): reading and writing Internet messages and talking
//! to mail servers, written from the public IETF texts only:
//!   - messages: RFC 5322 (headers, folding), RFC 2045/2046 (MIME, multipart, base64, quoted-printable),
//!     RFC 2047 (encoded words in headers), RFC 2231 (encoded / continued parameters), RFC 4648 (base64);
//!   - IMAP: a small part of RFC 9051 / 3501 (LOGIN, SELECT, FETCH with literals, LOGOUT);
//!   - SMTP: RFC 5321 (EHLO, MAIL, RCPT, DATA with dot-stuffing, QUIT) with AUTH PLAIN (RFC 4954 / 4616).
//! No I/O of its own: the protocols run over the `Conn` trait (TLS in /bin/email, a script in the host tests), so the
//! whole module can be tested on the build machine. No recursion: nested multiparts are walked with an explicit stack
//! (programs have a 64 KiB stack).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The largest message read or sent (bytes, as on the wire).
pub const MAX_MESSAGE: usize = 8 * 1024 * 1024;
/// At most this many MIME parts are looked at in one message.
const MAX_PARTS: usize = 256;
/// At most this deep multipart-in-multipart.
const MAX_DEPTH: usize = 16;

// ---------------------------------------------------------------------------------------------------------------
// base64 and quoted-printable
// ---------------------------------------------------------------------------------------------------------------

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// base64 of `data` on one line (no line breaks).
pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes base64, skipping anything outside the alphabet (line breaks, spaces) and stopping at the first '='.
pub fn b64_decode(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &b in s {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        acc = (acc << 6 | v as u32) & 0xFF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Decodes quoted-printable (RFC 2045 6.7); `header` = the RFC 2047 "Q" form, where '_' is a space.
pub fn qp_decode(s: &[u8], header: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let b = s[i];
        if b == b'=' {
            // A soft line break: '=' then optional spaces then CRLF / LF.
            let mut j = i + 1;
            while j < s.len() && (s[j] == b' ' || s[j] == b'\t') {
                j += 1;
            }
            if j < s.len() && (s[j] == b'\r' || s[j] == b'\n') {
                i = j + if s[j] == b'\r' && s.get(j + 1) == Some(&b'\n') { 2 } else { 1 };
                continue;
            }
            if j >= s.len() {
                break;
            }
            if let (Some(h), Some(l)) = (s.get(i + 1).and_then(|&c| hex_val(c)), s.get(i + 2).and_then(|&c| hex_val(c))) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
            out.push(b'=');
        } else if header && b == b'_' {
            out.push(b' ');
        } else {
            out.push(b);
        }
        i += 1;
    }
    out
}

/// Quoted-printable of UTF-8 text with CRLF line ends, lines kept at 76 characters with soft breaks.
pub fn qp_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            out.push_str("\r\n");
        }
        let line = line.strip_suffix('\r').unwrap_or(line).as_bytes();
        let mut col = 0;
        for (k, &b) in line.iter().enumerate() {
            let last = k + 1 == line.len();
            // Spaces at the end of a line would be lost on the way: encode them.
            let plain = (b == b' ' || b == b'\t') && !last || (33..=126).contains(&b) && b != b'=';
            let piece_len = if plain { 1 } else { 3 };
            if col + piece_len > 75 {
                out.push_str("=\r\n");
                col = 0;
            }
            if plain {
                out.push(b as char);
            } else {
                out.push('=');
                out.push(b"0123456789ABCDEF"[(b >> 4) as usize] as char);
                out.push(b"0123456789ABCDEF"[(b & 15) as usize] as char);
            }
            col += piece_len;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Character sets
// ---------------------------------------------------------------------------------------------------------------

/// ISO-8859-2 (Central European, Romanian with cedilla) 0xA0..=0xFF.
const LATIN2: [u16; 96] = [
    0xA0, 0x104, 0x2D8, 0x141, 0xA4, 0x13D, 0x15A, 0xA7, 0xA8, 0x160, 0x15E, 0x164, 0x179, 0xAD, 0x17D, 0x17B, //
    0xB0, 0x105, 0x2DB, 0x142, 0xB4, 0x13E, 0x15B, 0x2C7, 0xB8, 0x161, 0x15F, 0x165, 0x17A, 0x2DD, 0x17E, 0x17C, //
    0x154, 0xC1, 0xC2, 0x102, 0xC4, 0x139, 0x106, 0xC7, 0x10C, 0xC9, 0x118, 0xCB, 0x11A, 0xCD, 0xCE, 0x10E, //
    0x110, 0x143, 0x147, 0xD3, 0xD4, 0x150, 0xD6, 0xD7, 0x158, 0x16E, 0xDA, 0x170, 0xDC, 0xDD, 0x162, 0xDF, //
    0x155, 0xE1, 0xE2, 0x103, 0xE4, 0x13A, 0x107, 0xE7, 0x10D, 0xE9, 0x119, 0xEB, 0x11B, 0xED, 0xEE, 0x10F, //
    0x111, 0x144, 0x148, 0xF3, 0xF4, 0x151, 0xF6, 0xF7, 0x159, 0x16F, 0xFA, 0x171, 0xFC, 0xFD, 0x163, 0x2D9,
];

/// ISO-8859-16 (South-Eastern European, Romanian with comma below) differs from Latin-1 only in these places.
const LATIN10: [(u8, u16); 40] = [
    (0xA1, 0x104), (0xA2, 0x105), (0xA3, 0x141), (0xA4, 0x20AC), (0xA5, 0x201E), (0xA6, 0x160), (0xA8, 0x161),
    (0xAA, 0x218), (0xAC, 0x179), (0xAE, 0x17A), (0xAF, 0x17B), (0xB2, 0x10C), (0xB3, 0x142), (0xB4, 0x17D),
    (0xB5, 0x201D), (0xB8, 0x17E), (0xB9, 0x10D), (0xBA, 0x219), (0xBC, 0x152), (0xBD, 0x153), (0xBE, 0x178),
    (0xBF, 0x17C), (0xC3, 0x102), (0xC5, 0x106), (0xD0, 0x110), (0xD1, 0x143), (0xD5, 0x150), (0xD7, 0x15A),
    (0xD8, 0x170), (0xDD, 0x118), (0xDE, 0x21A), (0xE3, 0x103), (0xE5, 0x107), (0xF0, 0x111), (0xF1, 0x144),
    (0xF5, 0x151), (0xF7, 0x15B), (0xF8, 0x171), (0xFD, 0x119), (0xFE, 0x21B),
];

/// Windows-1252 0x80..=0x9F (0 = not assigned).
const CP1252: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0, 0x17D, 0, //
    0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0, 0x17E, 0x178,
];

/// Windows-1250 0x80..=0xBF (0 = not assigned); from 0xC0 it is the same as ISO-8859-2.
const CP1250: [u16; 64] = [
    0x20AC, 0, 0x201A, 0, 0x201E, 0x2026, 0x2020, 0x2021, 0, 0x2030, 0x160, 0x2039, 0x15A, 0x164, 0x17D, 0x179, //
    0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0, 0x2122, 0x161, 0x203A, 0x15B, 0x165, 0x17E, 0x17A, //
    0xA0, 0x2C7, 0x2D8, 0x141, 0xA4, 0x104, 0xA6, 0xA7, 0xA8, 0xA9, 0x15E, 0xAB, 0xAC, 0xAD, 0xAE, 0x17B, //
    0xB0, 0xB1, 0x2DB, 0x142, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0x105, 0x15F, 0xBB, 0x13D, 0x2DD, 0x13E, 0x17C,
];

/// Bytes in `charset` -> text. UTF-8 / ASCII, Latin-1, Latin-2, Latin-10 and Windows-1252 are known; anything else
/// is read as UTF-8 when it is valid, else as Latin-1 (never fails, never panics).
pub fn to_text(bytes: &[u8], charset: &str) -> String {
    let cs = charset.trim().to_ascii_lowercase();
    let cs = cs.as_str();
    let map = |f: &dyn Fn(u8) -> char| bytes.iter().map(|&b| if b < 0x80 { b as char } else { f(b) }).collect::<String>();
    let chr = |u: u32| char::from_u32(u).unwrap_or('\u{FFFD}');
    match cs {
        "iso-8859-2" | "iso8859-2" | "latin2" | "l2" => {
            map(&|b| if b < 0xA0 { chr(b as u32) } else { chr(LATIN2[(b - 0xA0) as usize] as u32) })
        }
        "windows-1250" | "cp1250" => map(&|b| {
            let u = if b < 0xC0 { CP1250[(b - 0x80) as usize] } else { LATIN2[(b - 0xA0) as usize] };
            if u == 0 { '\u{FFFD}' } else { chr(u as u32) }
        }),
        "iso-8859-16" | "iso8859-16" | "latin10" => {
            map(&|b| chr(LATIN10.iter().find(|(k, _)| *k == b).map(|&(_, u)| u as u32).unwrap_or(b as u32)))
        }
        "windows-1252" | "cp1252" => map(&|b| {
            if b < 0xA0 {
                let u = CP1252[(b - 0x80) as usize];
                if u == 0 { '\u{FFFD}' } else { chr(u as u32) }
            } else {
                chr(b as u32)
            }
        }),
        "iso-8859-1" | "iso8859-1" | "latin1" | "l1" => map(&|b| chr(b as u32)),
        _ => match core::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            Err(_) if cs == "utf-8" || cs == "utf8" => String::from_utf8_lossy(bytes).into_owned(),
            Err(_) => map(&|b| chr(b as u32)),
        },
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Headers
// ---------------------------------------------------------------------------------------------------------------

/// Decodes RFC 2047 encoded words (`=?charset?B|Q?text?=`) in a header value; spaces between two encoded words go.
pub fn decode_words(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut rest = v;
    let mut pending_space = String::new();
    let mut last_was_word = false;
    while !rest.is_empty() {
        if let Some((text, used)) = encoded_word(rest) {
            if !last_was_word {
                out.push_str(&pending_space);
            }
            pending_space.clear();
            out.push_str(&text);
            rest = &rest[used..];
            last_was_word = true;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        rest = &rest[c.len_utf8()..];
        if c == ' ' || c == '\t' {
            pending_space.push(c);
            continue;
        }
        out.push_str(&pending_space);
        pending_space.clear();
        out.push(c);
        last_was_word = false;
    }
    out.push_str(&pending_space);
    out
}

/// One encoded word at the start of `s`: (decoded text, bytes used).
fn encoded_word(s: &str) -> Option<(String, usize)> {
    let body = s.strip_prefix("=?")?;
    let q1 = body.find('?')?;
    let charset = &body[..q1];
    let after = &body[q1 + 1..];
    let mut enc = after.chars();
    let e = enc.next()?.to_ascii_uppercase();
    let after = after.get(1..)?.strip_prefix('?')?;
    let end = after.find("?=")?;
    let text = &after[..end];
    if text.contains(' ') || charset.is_empty() || charset.contains(' ') {
        return None;
    }
    // RFC 2231 language suffix: charset*lang.
    let charset = charset.split('*').next().unwrap_or(charset);
    let bytes = match e {
        'B' => b64_decode(text.as_bytes()),
        'Q' => qp_decode(text.as_bytes(), true),
        _ => return None,
    };
    let used = 2 + q1 + 1 + 2 + end + 2;
    Some((to_text(&bytes, charset), used))
}

/// The headers of one entity: (name as written, unfolded raw value) in order, and where the body starts.
pub fn split_head(raw: &[u8]) -> (Vec<(String, String)>, usize) {
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut i = 0;
    let mut body = raw.len();
    while i < raw.len() {
        let end = raw[i..].iter().position(|&b| b == b'\n').map(|p| i + p).unwrap_or(raw.len());
        let mut line = &raw[i..end];
        if line.last() == Some(&b'\r') {
            line = &line[..line.len() - 1];
        }
        let next = (end + 1).min(raw.len());
        if line.is_empty() {
            body = next;
            break;
        }
        let text = to_text(line, "");
        if line[0] == b' ' || line[0] == b'\t' {
            if let Some(last) = headers.last_mut() {
                last.1.push(' ');
                last.1.push_str(text.trim());
            }
        } else if let Some((name, value)) = text.split_once(':') {
            if headers.len() < 512 {
                headers.push((name.trim().to_string(), value.trim().to_string()));
            }
        } else if i == 0 && !text.contains(':') {
            // No header at all: the whole thing is body.
            body = 0;
            break;
        }
        i = next;
        if i >= raw.len() {
            body = raw.len();
        }
    }
    (headers, body)
}

fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// A structured header value `main; a=b; c="d"` -> (main lowercased, parameters with lowercased names). RFC 2231
/// continuations (`name*0=`, `name*1*=`) and encodings (`name*=utf-8''%C8%99`) are put together.
pub fn params(v: &str) -> (String, Vec<(String, String)>) {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut esc = false;
    for c in v.chars() {
        if esc {
            cur.push(c);
            esc = false;
        } else if quoted && c == '\\' {
            esc = true;
        } else if c == '"' {
            quoted = !quoted;
            cur.push(c);
        } else if c == ';' && !quoted {
            parts.push(core::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    parts.push(cur);
    let main = parts.first().map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    // Raw pairs; quoted values unquoted; `extended` marks a `*` value (charset'lang'%xx).
    let mut raw: Vec<(String, Option<u32>, bool, String)> = Vec::new();
    for p in parts.iter().skip(1) {
        let Some((n, val)) = p.split_once('=') else { continue };
        let n = n.trim().to_ascii_lowercase();
        let val = val.trim();
        let val = if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
            val[1..val.len() - 1].to_string()
        } else {
            val.trim_matches('"').to_string()
        };
        let (n, extended) = match n.strip_suffix('*') {
            Some(b) => (b.to_string(), true),
            None => (n, false),
        };
        let (base, index) = match n.rsplit_once('*') {
            Some((b, i)) if i.bytes().all(|c| c.is_ascii_digit()) && !i.is_empty() => (b.to_string(), i.parse().ok()),
            _ => (n, None),
        };
        if raw.len() < 64 {
            raw.push((base, index, extended, val));
        }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, (name, _, _, _)) in raw.iter().enumerate() {
        if raw[..k].iter().any(|(n, ..)| n == name) {
            continue;
        }
        let mut pieces: Vec<&(String, Option<u32>, bool, String)> = raw.iter().filter(|(n, ..)| n == name).collect();
        pieces.sort_by_key(|(_, i, ..)| i.unwrap_or(0));
        let mut bytes: Vec<u8> = Vec::new();
        let mut charset = String::new();
        let mut any_ext = false;
        for (j, (_, _, ext, val)) in pieces.iter().enumerate() {
            if *ext {
                any_ext = true;
                let mut v = val.as_str();
                if j == 0 {
                    let mut it = v.splitn(3, '\'');
                    if let (Some(cs), Some(_lang), Some(rest)) = (it.next(), it.next(), it.next()) {
                        charset = cs.to_string();
                        v = rest;
                    }
                }
                let vb = v.as_bytes();
                let mut i = 0;
                while i < vb.len() {
                    if vb[i] == b'%' {
                        if let (Some(h), Some(l)) = (vb.get(i + 1).and_then(|&c| hex_val(c)), vb.get(i + 2).and_then(|&c| hex_val(c))) {
                            bytes.push(h << 4 | l);
                            i += 3;
                            continue;
                        }
                    }
                    bytes.push(vb[i]);
                    i += 1;
                }
            } else {
                bytes.extend_from_slice(val.as_bytes());
            }
        }
        let value = if any_ext { to_text(&bytes, &charset) } else { decode_words(&to_text(&bytes, "")) };
        out.push((name.clone(), value));
    }
    (main, out)
}

fn param<'a>(p: &'a [(String, String)], name: &str) -> Option<&'a str> {
    p.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

// ---------------------------------------------------------------------------------------------------------------
// Reading a message
// ---------------------------------------------------------------------------------------------------------------

/// An attachment (or any part that is not the text shown).
pub struct Attachment {
    pub name: String,
    pub ctype: String,
    pub data: Vec<u8>,
}

/// A message, as shown.
pub struct Message {
    pub headers: Vec<(String, String)>,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub date: String,
    /// The text shown: the first text/plain part, else the first text/html made plain.
    pub text: String,
    /// The text came from HTML.
    pub from_html: bool,
    pub attachments: Vec<Attachment>,
}

/// P6-547: does a message with this Content-Type carry files? `multipart/mixed` is what the mail programs send a letter
/// with files as (RFC 2046 5.1.3); a message that is itself a file (a scanner sends the PDF alone) or a named text is an
/// attachment for `parse` too. `alternative` / `related` are one text in two forms or with its pictures.
fn type_has_files(v: &str) -> bool {
    let (t, p) = params(v);
    if !t.contains('/') {
        return false; // not a type: `parse` shows it as text
    }
    match t.split_once('/') {
        Some(("multipart", sub)) => sub == "mixed",
        _ => !(t == "text/plain" || t == "text/html") || param(&p, "name").is_some(),
    }
}

/// Reads a whole message (RFC 5322 + MIME). Never fails: what cannot be understood is shown as text.
pub fn parse(raw: &[u8]) -> Message {
    let (headers, _) = split_head(raw);
    let get = |n: &str| header(&headers, n).map(decode_words).unwrap_or_default();
    let mut m = Message {
        from: get("From"),
        to: get("To"),
        cc: get("Cc"),
        subject: get("Subject"),
        date: get("Date"),
        headers: Vec::new(),
        text: String::new(),
        from_html: false,
        attachments: Vec::new(),
    };
    let mut html: Option<String> = None;
    let mut have_plain = false;
    // Work stack: (entity bytes range, depth, default content type).
    let mut stack: Vec<(usize, usize, usize, bool)> = alloc::vec![(0, raw.len(), 0, false)];
    let mut seen = 0;
    while let Some((start, end, depth, digest)) = stack.pop() {
        seen += 1;
        if seen > MAX_PARTS {
            break;
        }
        let ent = &raw[start..end];
        let (h, body_at) = split_head(ent);
        let body = &ent[body_at.min(ent.len())..];
        let default_type = if digest { "message/rfc822" } else { "text/plain" };
        let (ctype, cparams) = match header(&h, "Content-Type") {
            Some(v) => {
                let (t, p) = params(v);
                if t.contains('/') { (t, p) } else { (default_type.to_string(), p) }
            }
            None => (default_type.to_string(), Vec::new()),
        };
        let (disp, dparams) = header(&h, "Content-Disposition").map(params).unwrap_or_default();
        let cte = header(&h, "Content-Transfer-Encoding").unwrap_or("").trim().to_ascii_lowercase();
        if ctype.starts_with("multipart/") && depth < MAX_DEPTH {
            if let Some(b) = param(&cparams, "boundary").filter(|b| !b.is_empty()) {
                let parts = split_multipart(body, b.as_bytes());
                let base = start + body_at.min(ent.len());
                let digest = ctype == "multipart/digest";
                for &(s, e) in parts.iter().rev() {
                    stack.push((base + s, base + e, depth + 1, digest));
                }
                continue;
            }
        }
        let data = match cte.as_str() {
            "base64" => b64_decode(body),
            "quoted-printable" => qp_decode(body, false),
            _ => body.to_vec(),
        };
        let name = param(&dparams, "filename").or_else(|| param(&cparams, "name")).map(clean_name);
        // The text shown: text parts that are neither marked as attachments nor named.
        let as_body = (ctype == "text/plain" || ctype == "text/html") && disp != "attachment" && name.is_none();
        if as_body {
            let t = to_text(&data, param(&cparams, "charset").unwrap_or("us-ascii"));
            if ctype == "text/plain" {
                if have_plain {
                    m.text.push_str("\n\n");
                }
                m.text.push_str(&t);
                have_plain = true;
                continue;
            } else if html.is_none() {
                html = Some(t);
                continue;
            } else if have_plain {
                // Another HTML version of text already shown.
                continue;
            }
        }
        if m.attachments.len() < MAX_PARTS {
            let n = m.attachments.len() + 1;
            let name = name.unwrap_or_else(|| default_name(&ctype, n));
            m.attachments.push(Attachment { name, ctype, data });
        }
    }
    if !have_plain {
        if let Some(h) = html {
            m.text = html_to_text(&h);
            m.from_html = true;
        }
    }
    m.headers = headers;
    m
}

/// The byte ranges of the parts of a multipart body (between `--boundary` lines, up to `--boundary--`).
fn split_multipart(body: &[u8], boundary: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut part_start: Option<usize> = None;
    while i < body.len() {
        let end = body[i..].iter().position(|&b| b == b'\n').map(|p| i + p).unwrap_or(body.len());
        let line = &body[i..end];
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let next = (end + 1).min(body.len());
        if line.len() >= 2 + boundary.len() && line.starts_with(b"--") && &line[2..2 + boundary.len()] == boundary {
            let tail = &line[2 + boundary.len()..];
            let close = tail.starts_with(b"--");
            if close || tail.iter().all(|&b| b == b' ' || b == b'\t') {
                if let Some(s) = part_start {
                    // The line break before the boundary belongs to the boundary.
                    let mut e = i;
                    if e > s && body[e - 1] == b'\n' {
                        e -= 1;
                        if e > s && body[e - 1] == b'\r' {
                            e -= 1;
                        }
                    }
                    if out.len() < MAX_PARTS {
                        out.push((s, e.max(s)));
                    }
                }
                if close {
                    return out;
                }
                part_start = Some(next);
            }
        }
        i = next;
    }
    // No closing line: the last part runs to the end.
    if let Some(s) = part_start {
        if s < body.len() && out.len() < MAX_PARTS {
            out.push((s, body.len()));
        }
    }
    out
}

/// An attachment name made safe for a file name: no folders, no control characters, not empty, at most 120 characters.
/// P6-541: a long name is cut before its extension (the extension says which program opens it); no dot at the end.
pub fn clean_name(n: &str) -> String {
    let base = n.rsplit(['/', '\\']).next().unwrap_or(n);
    let mut s: String = base.chars().filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
    while s.starts_with('.') {
        s.remove(0);
    }
    let s = s.trim().trim_end_matches(['.', ' ']);
    let long = s.chars().count();
    if s.is_empty() {
        "atasament".to_string()
    } else if long <= 120 {
        s.to_string()
    } else {
        let ext = s.rsplit_once('.').map(|(_, e)| e).filter(|e| (1..=10).contains(&e.chars().count()) && !e.contains(' '));
        let tail = ext.map(|e| format!(".{}", e)).unwrap_or_default();
        let stem: String = s.chars().take(120 - tail.chars().count()).collect();
        format!("{}{}", stem.trim_end_matches(['.', ' ']), tail)
    }
}

fn default_name(ctype: &str, n: usize) -> String {
    let ext = match ctype {
        "message/rfc822" => "eml",
        "text/plain" => "txt",
        "text/html" => "html",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "application/pdf" => "pdf",
        _ => "bin",
    };
    format!("atasament-{}.{}", n, ext)
}

/// HTML made plain: tags out (script / style with their content), line breaks for blocks, a few entities.
pub fn html_to_text(h: &str) -> String {
    let mut out = String::with_capacity(h.len() / 2);
    let b = h.as_bytes();
    let mut i = 0;
    let mut skip_until: Option<&str> = None;
    while i < b.len() {
        if b[i] == b'<' {
            let end = h[i..].find('>').map(|p| i + p).unwrap_or(b.len() - 1);
            let tag = h.get(i + 1..end).unwrap_or("").trim().to_ascii_lowercase();
            let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            if let Some(stop) = skip_until {
                if tag.starts_with('/') && name == stop {
                    skip_until = None;
                }
            } else if !tag.starts_with('/') && (name == "script" || name == "style" || name == "head") {
                skip_until = Some(match name.as_str() {
                    "script" => "script",
                    "style" => "style",
                    _ => "head",
                });
            } else if matches!(name.as_str(), "br" | "p" | "div" | "tr" | "li" | "h1" | "h2" | "h3" | "h4" | "table" | "ul" | "ol") {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                if name == "li" && !tag.starts_with('/') {
                    out.push_str("- ");
                }
            } else if name == "td" || name == "th" {
                out.push(' ');
            }
            i = end + 1;
            continue;
        }
        if skip_until.is_some() {
            i += 1;
            continue;
        }
        let c = h[i..].chars().next().unwrap_or(' ');
        if c == '&' {
            if let Some(semi) = h[i..].find(';').filter(|&p| p <= 10) {
                let ent = &h[i + 1..i + semi];
                let r = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    _ => ent
                        .strip_prefix("#x")
                        .or_else(|| ent.strip_prefix("#X"))
                        .and_then(|x| u32::from_str_radix(x, 16).ok())
                        .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                        .and_then(char::from_u32),
                };
                if let Some(r) = r {
                    out.push(r);
                    i += semi + 1;
                    continue;
                }
            }
        }
        if c == '\r' || c == '\n' || c == '\t' {
            if !out.ends_with(' ') && !out.ends_with('\n') {
                out.push(' ');
            }
        } else if !(c == ' ' && (out.ends_with(' ') || out.ends_with('\n'))) {
            out.push(c);
        }
        i += c.len_utf8();
    }
    let lines: Vec<&str> = out.lines().map(|l| l.trim()).collect();
    let mut res = String::new();
    let mut blank = 0;
    for l in lines {
        if l.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        res.push_str(l);
        res.push('\n');
    }
    res.trim().to_string()
}

/// The bare address in "Name <a@b>" or "a@b" (None when it does not look like one).
pub fn addr_spec(s: &str) -> Option<String> {
    let s = s.trim();
    let a = match (s.rfind('<'), s.rfind('>')) {
        (Some(l), Some(r)) if l < r => &s[l + 1..r],
        _ => s,
    };
    let a = a.trim();
    let (local, domain) = a.split_once('@')?;
    let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_graphic() && !matches!(c, '<' | '>' | '(' | ')' | ',' | ';' | ':' | '\\' | '"' | '[' | ']' | '@'));
    if ok(local) && ok(domain) && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') {
        Some(a.to_string())
    } else {
        None
    }
}

/// The items of an address list (`To`, `Cc`, the "Catre" field): split at the commas that are not inside quotes or
/// `<...>` (`"Pop, Ion" <ion@x.ro>, ana@y.ro`), trimmed, the empty ones left out. P6-TUF-104.
pub fn address_list(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut angle, mut esc) = (false, false, false);
    for c in s.chars() {
        match c {
            _ if esc => esc = false,
            '\\' if quoted => esc = true,
            '"' if !angle => quoted = !quoted,
            '<' if !quoted => angle = true,
            '>' if !quoted => angle = false,
            ',' if !quoted && !angle => {
                if !cur.trim().is_empty() {
                    out.push(cur.trim().to_string());
                }
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// One address as it goes in a header: a name with letters outside ASCII (`Ștefan Țăran <stefan@x.ro>`) as an encoded
/// word (RFC 2047), since 8-bit headers are not allowed without SMTPUTF8 (P6-TUF-104; before, they went raw).
fn address_header(t: &str) -> String {
    let t = t.trim();
    if t.is_ascii() {
        return t.to_string();
    }
    match t.rfind('<') {
        Some(p) => {
            let name = t[..p].trim().trim_matches('"').replace("\\\"", "\"");
            format!("{} {}", encode_words(&name).replace("\r\n ", " "), t[p..].trim())
        }
        None => t.to_string(), // a bare address with 8-bit letters: addr_spec refused it already
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Writing a message
// ---------------------------------------------------------------------------------------------------------------

/// A message to send.
pub struct Outgoing<'a> {
    pub from: &'a str,
    pub to: &'a [String],
    pub subject: &'a str,
    pub text: &'a str,
    pub attachments: &'a [(String, Vec<u8>)],
    /// RFC 5322 date, from `date_header`.
    pub date: &'a str,
    /// 16 random bytes: the Message-ID and the boundary.
    pub random: [u8; 16],
    /// The Message-ID answered (`<...>`), or empty: In-Reply-To and References (RFC 5322 3.6.4).
    pub in_reply_to: &'a str,
}

/// A header value as RFC 2047 encoded words when it is not plain ASCII (each word <= 75 characters).
pub fn encode_words(v: &str) -> String {
    if v.bytes().all(|b| (32..127).contains(&b)) && !v.contains("=?") {
        return v.to_string();
    }
    let mut out = String::new();
    let mut chunk = String::new();
    for c in v.chars() {
        if chunk.len() + c.len_utf8() > 45 {
            if !out.is_empty() {
                out.push_str("\r\n ");
            }
            out.push_str(&format!("=?UTF-8?B?{}?=", b64_encode(chunk.as_bytes())));
            chunk.clear();
        }
        chunk.push(c);
    }
    if !chunk.is_empty() {
        if !out.is_empty() {
            out.push_str("\r\n ");
        }
        out.push_str(&format!("=?UTF-8?B?{}?=", b64_encode(chunk.as_bytes())));
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// RFC 2231 percent form of a UTF-8 parameter value.
fn pct(v: &str) -> String {
    let mut s = String::new();
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{:02X}", b));
        }
    }
    s
}

/// Refuses line breaks in anything that goes into a header (they would add headers of their own).
fn no_breaks(what: &str, v: &str) -> Result<(), String> {
    if v.contains('\r') || v.contains('\n') || v.contains('\0') {
        return Err(format!("{} contine un rand nou", what));
    }
    Ok(())
}

/// The whole message, CRLF lines, ready for DATA (before dot-stuffing).
pub fn compose(o: &Outgoing) -> Result<Vec<u8>, String> {
    no_breaks("expeditorul", o.from)?;
    no_breaks("subiectul", o.subject)?;
    let from = addr_spec(o.from).ok_or_else(|| format!("adresa expeditorului nu e buna: {}", o.from))?;
    if o.to.is_empty() {
        return Err("lipseste destinatarul".to_string());
    }
    for t in o.to {
        no_breaks("destinatarul", t)?;
        addr_spec(t).ok_or_else(|| format!("adresa nu e buna: {}", t))?;
    }
    let domain = from.split_once('@').map(|(_, d)| d).unwrap_or("cyber.local");
    let id = hex(&o.random);
    let boundary = format!("=_cyber_{}", &id[..24]);
    let mut m = String::new();
    m.push_str(&format!("Date: {}\r\n", o.date));
    m.push_str(&format!("From: {}\r\n", o.from.trim()));
    m.push_str(&format!("To: {}\r\n", o.to.iter().map(|t| address_header(t)).collect::<Vec<_>>().join(",\r\n ")));
    m.push_str(&format!("Subject: {}\r\n", encode_words(o.subject.trim())));
    m.push_str(&format!("Message-ID: <{}@{}>\r\n", id, domain));
    let answered = o.in_reply_to.trim();
    if !answered.is_empty() {
        no_breaks("scrisoarea la care raspunzi", answered)?;
        m.push_str(&format!("In-Reply-To: {}\r\nReferences: {}\r\n", answered, answered));
    }
    m.push_str("MIME-Version: 1.0\r\n");
    m.push_str("User-Agent: Cyber Universe OS email\r\n");
    let text_head = "Content-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: quoted-printable\r\n";
    if o.attachments.is_empty() {
        m.push_str(text_head);
        m.push_str("\r\n");
        m.push_str(&qp_encode(o.text));
        m.push_str("\r\n");
        return Ok(m.into_bytes());
    }
    m.push_str(&format!("Content-Type: multipart/mixed; boundary=\"{}\"\r\n\r\n", boundary));
    m.push_str("Aceasta este o scrisoare MIME.\r\n");
    m.push_str(&format!("--{}\r\n{}\r\n{}\r\n", boundary, text_head, qp_encode(o.text)));
    for (name, data) in o.attachments {
        no_breaks("numele atasamentului", name)?;
        let n = clean_name(name);
        // RFC 2046 5.2.1: message/rfc822 may not be base64; a saved message goes as plain bytes.
        let ctype = match mime_type(&n) {
            "message/rfc822" => "application/octet-stream",
            t => t,
        };
        let (name_param, file_param) = if n.is_ascii() && !n.contains('"') && !n.contains('\\') {
            (format!("name=\"{}\"", n), format!("filename=\"{}\"", n))
        } else {
            (format!("name=\"{}\"", encode_words(&n).replace("\r\n ", " ")), format!("filename*=UTF-8''{}", pct(&n)))
        };
        m.push_str(&format!("--{}\r\nContent-Type: {}; {}\r\nContent-Transfer-Encoding: base64\r\n", boundary, ctype, name_param));
        m.push_str(&format!("Content-Disposition: attachment; {}\r\n\r\n", file_param));
        let b = b64_encode(data);
        for line in b.as_bytes().chunks(76) {
            m.push_str(core::str::from_utf8(line).unwrap_or(""));
            m.push_str("\r\n");
        }
    }
    m.push_str(&format!("--{}--\r\n", boundary));
    Ok(m.into_bytes())
}

/// The content type from a file name's ending.
pub fn mime_type(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "txt" | "md" | "csv" => "text/plain",
        "html" | "htm" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "eml" => "message/rfc822",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

/// The RFC 5322 date for the computer's clock reading (y, mo, d, h, mi, s): `utc_shift` hours are taken off for UTC
/// (the clock may keep local time), then the time is written in the `zone` (hours from UTC), e.g.
/// "Wed, 16 Dec 2026 23:30:00 +0200".
pub fn date_header(clock: (u16, u8, u8, u8, u8, u8), utc_shift: i32, zone: i32) -> String {
    let (y, mo, d, h, mi, s) = clock;
    let mo = mo.clamp(1, 12) as u32;
    let secs = days_from_civil(y as i64, mo, d.clamp(1, 31) as u32) * 86_400 + h as i64 * 3600 + mi as i64 * 60 + s as i64;
    let local = secs - utc_shift as i64 * 3600 + zone as i64 * 3600;
    let days = local.div_euclid(86_400);
    let rest = local.rem_euclid(86_400);
    let (yy, mm, dd) = civil_from_days(days);
    const WD: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!(
        "{}, {} {} {} {:02}:{:02}:{:02} {}{:02}00",
        WD[days.rem_euclid(7) as usize],
        dd,
        MN[(mm - 1) as usize],
        yy,
        rest / 3600,
        rest / 60 % 60,
        rest % 60,
        if zone < 0 { '-' } else { '+' },
        zone.unsigned_abs()
    )
}

// ---------------------------------------------------------------------------------------------------------------
// The connection
// ---------------------------------------------------------------------------------------------------------------

/// A byte pipe to a server (TLS in the OS).
pub trait Conn {
    fn send(&mut self, data: &[u8]) -> Result<(), String>;
    /// Some bytes, or Ok(0) when the server closed.
    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, String>;
}

/// Buffered line / exact reads over a `Conn`.
pub struct Reader<C: Conn> {
    pub conn: C,
    buf: Vec<u8>,
    pos: usize,
    chunk: Vec<u8>,
}

impl<C: Conn> Reader<C> {
    pub fn new(conn: C) -> Self {
        // The TLS layer wants room for a whole record (16 KiB) on each read.
        Reader { conn, buf: Vec::new(), pos: 0, chunk: alloc::vec![0u8; 17 * 1024] }
    }

    fn fill(&mut self) -> Result<(), String> {
        if self.pos > 0 && self.pos == self.buf.len() {
            self.buf.clear();
            self.pos = 0;
        } else if self.pos > 64 * 1024 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        let n = self.conn.recv(&mut self.chunk)?;
        if n == 0 {
            return Err("serverul a inchis legatura".to_string());
        }
        self.buf.extend_from_slice(&self.chunk[..n.min(self.chunk.len())]);
        Ok(())
    }

    /// One line without its CRLF (at most 64 KiB).
    pub fn line(&mut self) -> Result<Vec<u8>, String> {
        loop {
            if let Some(p) = self.buf[self.pos..].iter().position(|&b| b == b'\n') {
                let mut l = self.buf[self.pos..self.pos + p].to_vec();
                self.pos += p + 1;
                if l.last() == Some(&b'\r') {
                    l.pop();
                }
                return Ok(l);
            }
            if self.buf.len() - self.pos > 64 * 1024 {
                return Err("rand prea lung de la server".to_string());
            }
            self.fill()?;
        }
    }

    /// Exactly `n` bytes.
    pub fn exact(&mut self, n: usize) -> Result<Vec<u8>, String> {
        while self.buf.len() - self.pos < n {
            self.fill()?;
        }
        let v = self.buf[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(v)
    }

    pub fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.conn.send(data)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// IMAP
// ---------------------------------------------------------------------------------------------------------------

/// One untagged response line with its literals in order (the line keeps the `{n}` marks).
pub struct ImapLine {
    pub text: String,
    pub literals: Vec<Vec<u8>>,
}

/// P6-TUF-110: which messages the list shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Unread,
    Starred,
}

/// A short look at one message in the mailbox.
pub struct Summary {
    pub number: u32,
    /// Its UID (fixed while the folder's UIDVALIDITY stays; the number moves when a message before it goes).
    pub uid: u32,
    pub size: u64,
    pub from: String,
    pub subject: String,
    pub date: String,
    /// Read already (the `\Seen` flag, P6-TUF-103); true when the server did not send the flags.
    pub seen: bool,
    /// P6-TUF-109: marked important, with a star (the `\Flagged` flag; the phone shows the same).
    pub flagged: bool,
    /// P6-TUF-115: has attachments, as far as its Content-Type tells (`type_has_files`).
    pub attached: bool,
}

pub struct Imap<C: Conn> {
    r: Reader<C>,
    tag: u32,
    /// Messages in the selected mailbox.
    pub exists: u32,
    /// The UID the next new message of the selected mailbox will get, and the mailbox's UIDVALIDITY (RFC 3501 2.3.1.1);
    /// 0 when the server did not say.
    pub uid_next: u32,
    pub uid_validity: u32,
    /// False when the selected mailbox says it keeps no star: PERMANENTFLAGS without `\Flagged` (RFC 3501 7.1; P6-536).
    pub keeps_stars: bool,
}

/// A folder of the account.
pub struct Folder {
    /// The name shown (decoded from modified UTF-7), with the server's separator, e.g. `[Gmail]/Trimise`.
    pub name: String,
    /// The flags, as sent (`\HasNoChildren \Sent`).
    pub flags: String,
}

/// One `* LIST (flags) "/" name` line; the name quoted, an atom, or a literal.
fn list_line(l: &ImapLine) -> Option<Folder> {
    let t = l.text.strip_prefix("* ")?;
    let (kind, rest) = t.split_once(' ')?;
    if !kind.eq_ignore_ascii_case("LIST") {
        return None;
    }
    let rest = rest.strip_prefix('(')?;
    let (flags, rest) = rest.split_once(')')?;
    let rest = rest.trim_start();
    // The separator: "x" or NIL.
    let rest = if let Some(r) = rest.strip_prefix('"') {
        let r = r.strip_prefix('\\').unwrap_or(r);
        r.get(1..)?.strip_prefix('"')?
    } else {
        rest.get(3..).filter(|_| rest[..3].eq_ignore_ascii_case("NIL"))?
    };
    let raw = rest.trim();
    let name = if literal_size(raw).is_some() {
        String::from_utf8_lossy(l.literals.first()?).into_owned()
    } else if let Some(q) = raw.strip_prefix('"') {
        let mut s = String::new();
        let mut esc = false;
        for c in q.chars() {
            match (esc, c) {
                (false, '\\') => esc = true,
                (false, '"') => break,
                (_, c) => {
                    s.push(c);
                    esc = false;
                }
            }
        }
        s
    } else {
        raw.to_string()
    };
    if name.is_empty() {
        return None;
    }
    Some(Folder { name: utf7_decode(&name), flags: flags.to_string() })
}

/// Mailbox names, modified UTF-7 (RFC 3501 5.1.3): `&` + base64 of UTF-16BE with `,` for `/`, no padding, `-`;
/// `&-` is `&`. What does not decode is left as written.
pub fn utf7_decode(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        let after = &rest[p + 1..];
        let Some(end) = after.find('-') else {
            out.push_str(&rest[p..]);
            return out;
        };
        let b = &after[..end];
        if b.is_empty() {
            out.push('&');
        } else {
            let bytes = b64_decode(b.replace(',', "/").as_bytes());
            let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            let text: String = char::decode_utf16(units.iter().copied()).map(|r| r.unwrap_or('\u{fffd}')).collect();
            if units.is_empty() || bytes.len() % 2 != 0 || text.contains('\u{fffd}') {
                out.push_str(&rest[p..p + 2 + end]);
            } else {
                out.push_str(&text);
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The other way: printable ASCII stays, `&` becomes `&-`, the rest goes in `&...-` runs.
pub fn utf7_encode(s: &str) -> String {
    let mut out = String::new();
    let mut run: Vec<u16> = Vec::new();
    let flush = |run: &mut Vec<u16>, out: &mut String| {
        if !run.is_empty() {
            let bytes: Vec<u8> = run.iter().flat_map(|u| u.to_be_bytes()).collect();
            out.push('&');
            out.push_str(b64_encode(&bytes).trim_end_matches('=').replace('/', ",").as_str());
            out.push('-');
            run.clear();
        }
    };
    for c in s.chars() {
        if (' '..='~').contains(&c) {
            flush(&mut run, &mut out);
            if c == '&' {
                out.push_str("&-");
            } else {
                out.push(c);
            }
        } else {
            let mut b = [0u16; 2];
            run.extend_from_slice(c.encode_utf16(&mut b));
        }
    }
    flush(&mut run, &mut out);
    out
}

/// An IMAP string: quoted when it is plain, None when it needs a literal (line breaks, 8-bit).
fn imap_quoted(s: &str) -> Option<String> {
    if s.bytes().all(|b| (32..127).contains(&b)) {
        Some(format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
    } else {
        None
    }
}

impl<C: Conn> Imap<C> {
    /// Reads the server greeting.
    pub fn start(conn: C) -> Result<Self, String> {
        let mut r = Reader::new(conn);
        let g = r.line()?;
        let g = String::from_utf8_lossy(&g).into_owned();
        if g.starts_with("* BYE") {
            return Err(format!("serverul IMAP refuza: {}", g));
        }
        if !g.starts_with("* OK") && !g.starts_with("* PREAUTH") {
            return Err(format!("nu pare un server IMAP: {}", g.chars().take(80).collect::<String>()));
        }
        Ok(Imap { r, tag: 0, exists: 0, uid_next: 0, uid_validity: 0, keeps_stars: true })
    }

    /// Sends a command made of pieces: plain text, or strings that go as literals (waiting for "+").
    fn command(&mut self, pieces: &[Result<&str, &[u8]>]) -> Result<(String, Vec<ImapLine>), String> {
        self.tag += 1;
        let tag = format!("c{}", self.tag);
        let mut line = format!("{} ", tag).into_bytes();
        for p in pieces {
            match p {
                Ok(t) => line.extend_from_slice(t.as_bytes()),
                Err(bytes) => {
                    line.extend_from_slice(format!("{{{}}}\r\n", bytes.len()).as_bytes());
                    self.r.send(&line)?;
                    line.clear();
                    self.wait_go_ahead(&tag)?;
                    line.extend_from_slice(bytes);
                }
            }
        }
        line.extend_from_slice(b"\r\n");
        self.r.send(&line)?;
        let mut lines = Vec::new();
        let mut total = 0usize;
        loop {
            let l = self.r.line()?;
            let mut text = String::from_utf8_lossy(&l).into_owned();
            if text.starts_with(&format!("{} ", tag)) {
                let rest = text[tag.len() + 1..].to_string();
                if rest.starts_with("OK") {
                    return Ok((rest, lines));
                }
                return Err(rest);
            }
            let mut literals = Vec::new();
            while let Some(n) = literal_size(&text) {
                total += n;
                if total > MAX_MESSAGE + 1024 * 1024 {
                    return Err(format!("raspuns prea mare (peste {} MiB)", MAX_MESSAGE >> 20));
                }
                literals.push(self.r.exact(n)?);
                let more = self.r.line()?;
                text.push_str(&String::from_utf8_lossy(&more));
            }
            if lines.len() < 100_000 {
                lines.push(ImapLine { text, literals });
            }
        }
    }

    /// Waits for the "+" that asks for a literal. The server may say other things first ("* ..." at any time, RFC 3501
    /// 7), or refuse the command outright (its tagged answer, e.g. NO [TRYCREATE]): then the literal is never sent.
    fn wait_go_ahead(&mut self, tag: &str) -> Result<(), String> {
        for _ in 0..1000 {
            let l = self.r.line()?;
            if l.starts_with(b"+") {
                return Ok(());
            }
            let text = String::from_utf8_lossy(&l).into_owned();
            if let Some(answer) = text.strip_prefix(tag).and_then(|t| t.strip_prefix(' ')) {
                return Err(answer.to_string());
            }
            if !text.starts_with("* ") || literal_size(&text).is_some() {
                return Err(format!("serverul IMAP nu primeste: {}", text));
            }
        }
        Err("serverul IMAP nu cere scrisoarea".to_string())
    }

    pub fn login(&mut self, user: &str, password: &str) -> Result<(), String> {
        let u = imap_quoted(user);
        let p = imap_quoted(password);
        let ub = user.as_bytes();
        let pb = password.as_bytes();
        let pieces: [Result<&str, &[u8]>; 4] = [
            Ok("LOGIN "),
            u.as_deref().map(Ok).unwrap_or(Err(ub)),
            Ok(" "),
            p.as_deref().map(Ok).unwrap_or(Err(pb)),
        ];
        self.command(&pieces).map(|_| ()).map_err(|e| format!("autentificarea a fost refuzata ({})", e.trim()))
    }

    /// Selects a mailbox (read-only, EXAMINE: nothing gets marked); returns the number of messages.
    pub fn examine(&mut self, folder: &str) -> Result<u32, String> {
        self.open(folder, "EXAMINE ")
    }

    /// The same, for writing (SELECT): only to move a message out (P6-TUF-102).
    pub fn select(&mut self, folder: &str) -> Result<u32, String> {
        self.open(folder, "SELECT ")
    }

    /// Whether the server says it can do `name` (CAPABILITY, asked after the login: the list may change with it).
    pub fn can(&mut self, name: &str) -> Result<bool, String> {
        let (_, lines) = self.command(&[Ok("CAPABILITY")]).map_err(|e| format!("CAPABILITY: {}", e.trim()))?;
        Ok(lines.iter().any(|l| {
            let mut w = l.text.split_ascii_whitespace();
            w.next() == Some("*") && w.next().is_some_and(|k| k.eq_ignore_ascii_case("CAPABILITY")) && w.any(|c| c.eq_ignore_ascii_case(name))
        }))
    }

    /// Moves the message with UID `uid` of the selected folder to `folder` (UID MOVE, RFC 6851); the server keeps it
    /// whole there (a move to the trash can be undone from the trash). Returns where it went, (UIDVALIDITY, UID) in
    /// `folder`, when the server says it (COPYUID, RFC 4315, in an untagged or in the tagged OK).
    pub fn move_uid(&mut self, uid: u32, folder: &str) -> Result<Option<(u32, u32)>, String> {
        let q = imap_quoted(&utf7_encode(folder)).ok_or("numele dosarului nu se poate scrie")?;
        let u = format!("UID MOVE {} ", uid);
        let (done, lines) = self.command(&[Ok(&u), Ok(&q)]).map_err(|e| format!("mutarea in {}: {}", folder, e.trim()))?;
        Ok(lines.iter().map(|l| l.text.as_str()).chain([done.as_str()]).find_map(copy_uid))
    }

    /// Marks the message with UID `uid` of the selected folder as read or unread (UID STORE +/-FLAGS.SILENT (\Seen),
    /// RFC 3501 6.4.6 / 6.4.8); only after SELECT.
    pub fn store_seen(&mut self, uid: u32, seen: bool) -> Result<(), String> {
        let q = format!("UID STORE {} {}FLAGS.SILENT (\\Seen)", uid, if seen { '+' } else { '-' });
        self.command(&[Ok(&q)]).map(|_| ()).map_err(|e| format!("semnul citita: {}", e.trim()))
    }

    /// P6-TUF-109: puts or takes away the star (UID STORE +/-FLAGS.SILENT (\Flagged), RFC 3501 2.3.2); only after SELECT.
    /// Such a server would answer OK and forget the star when the connection ends, so it is refused here (P6-536).
    pub fn store_flagged(&mut self, uid: u32, on: bool) -> Result<(), String> {
        if !self.keeps_stars {
            return Err("dosarul acesta nu pastreaza stele (asa spune serverul)".to_string());
        }
        let q = format!("UID STORE {} {}FLAGS.SILENT (\\Flagged)", uid, if on { '+' } else { '-' });
        self.command(&[Ok(&q)]).map(|_| ()).map_err(|e| format!("steaua: {}", e.trim()))
    }

    fn open(&mut self, folder: &str, verb: &str) -> Result<u32, String> {
        let q = imap_quoted(&utf7_encode(folder)).ok_or("numele dosarului nu se poate scrie")?;
        let (_, lines) = self.command(&[Ok(verb), Ok(&q)]).map_err(|e| format!("dosarul {}: {}", folder, e.trim()))?;
        (self.uid_next, self.uid_validity) = (0, 0);
        self.keeps_stars = true; // a server that does not say keeps them all (RFC 3501 7.1)
        for l in &lines {
            let mut w = l.text.split(' ');
            if let (Some("*"), Some(n), Some(k)) = (w.next(), w.next(), w.next()) {
                if k.eq_ignore_ascii_case("EXISTS") {
                    self.exists = n.parse().unwrap_or(0);
                }
            }
            // `* OK [UIDNEXT 4392] ...`, `* OK [UIDVALIDITY 3857529045] ...`
            let up = l.text.to_ascii_uppercase();
            if let Some(p) = up.find("[PERMANENTFLAGS (") {
                let kept = up[p + 17..].split(')').next().unwrap_or("");
                self.keeps_stars = kept.split_ascii_whitespace().any(|f| f == "\\FLAGGED");
            }
            for (key, slot) in [("[UIDNEXT ", &mut self.uid_next), ("[UIDVALIDITY ", &mut self.uid_validity)] {
                if let Some(p) = up.find(key) {
                    *slot = up[p + key.len()..].split(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse().ok()).unwrap_or(0);
                }
            }
        }
        Ok(self.exists)
    }

    /// Short looks at messages first..=last (sequence numbers).
    pub fn summaries(&mut self, first: u32, last: u32) -> Result<Vec<Summary>, String> {
        if first == 0 || last < first {
            return Ok(Vec::new());
        }
        self.summaries_set(&format!("{}:{}", first, last))
    }

    /// Short looks at the messages `numbers` (sequence numbers, e.g. from `search`).
    pub fn summaries_of(&mut self, numbers: &[u32]) -> Result<Vec<Summary>, String> {
        if numbers.is_empty() {
            return Ok(Vec::new());
        }
        let set: Vec<String> = numbers.iter().map(|n| format!("{}", n)).collect();
        self.summaries_set(&set.join(","))
    }

    /// The folders of the account (LIST "" "*"), those that can be opened, in the server's order.
    pub fn folders(&mut self) -> Result<Vec<Folder>, String> {
        let (_, lines) = self.command(&[Ok("LIST \"\" \"*\"")]).map_err(|e| format!("lista dosarelor: {}", e.trim()))?;
        let mut out = Vec::new();
        for l in &lines {
            if let Some(f) = list_line(l) {
                if !f.flags.to_ascii_lowercase().contains("\\noselect") && out.len() < 1000 {
                    out.push(f);
                }
            }
        }
        Ok(out)
    }

    /// The messages of the open folder whose headers or text contain `text` (SEARCH TEXT; the server compares,
    /// without regard to case), only those not read yet or only those with a star when `filter` says so (P6-TUF-110:
    /// UNSEEN, FLAGGED, RFC 3501 6.4.4; the keys side by side must all hold). An empty `text` = no TEXT key.
    /// Sequence numbers, smallest first.
    pub fn search(&mut self, text: &str, filter: Filter) -> Result<Vec<u32>, String> {
        let q = imap_quoted(text);
        let tb = text.as_bytes();
        let key = match filter {
            Filter::All => "",
            Filter::Unread => "UNSEEN ",
            Filter::Starred => "FLAGGED ",
        };
        let head = match (&q, text.is_empty()) {
            (_, true) => format!("SEARCH {}", if key.is_empty() { "ALL" } else { key.trim_end() }),
            (Some(_), false) => format!("SEARCH {}TEXT ", key),
            (None, false) => format!("SEARCH CHARSET UTF-8 {}TEXT ", key),
        };
        let mut pieces: Vec<Result<&str, &[u8]>> = alloc::vec![Ok(head.as_str())];
        match (&q, text.is_empty()) {
            (_, true) => {}
            (Some(q), false) => pieces.push(Ok(q)),
            (None, false) => pieces.push(Err(tb)),
        }
        let (_, lines) = self.command(&pieces).map_err(|e| format!("cautarea: {}", e.trim()))?;
        let mut out: Vec<u32> = Vec::new();
        for l in &lines {
            let mut w = l.text.split_ascii_whitespace();
            if w.next() == Some("*") && w.next().is_some_and(|k| k.eq_ignore_ascii_case("SEARCH")) {
                out.extend(w.filter_map(|n| n.parse::<u32>().ok()).filter(|&n| n > 0));
            }
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// Puts `message` at the end of `folder` (APPEND, RFC 3501 6.3.11), marked as read: the copy of a sent message.
    /// No folder needs to be open.
    pub fn append(&mut self, folder: &str, message: &[u8]) -> Result<(), String> {
        let q = imap_quoted(&utf7_encode(folder)).ok_or("numele dosarului nu se poate scrie")?;
        self.command(&[Ok("APPEND "), Ok(&q), Ok(" (\\Seen) "), Err(message)])
            .map(|_| ())
            .map_err(|e| format!("copia in {}: {}", folder, e.trim()))
    }

    /// The messages of the open folder with a UID from `first` to `last` (SEARCH UID first:last), as sequence numbers.
    /// P6-517: never `first:*`: `*` is the last message whatever its UID, so when a new message was already deleted
    /// (read on the phone, say) an old one would come back as new.
    pub fn search_uids(&mut self, first: u32, last: u32) -> Result<Vec<u32>, String> {
        if first == 0 || last < first {
            return Ok(Vec::new());
        }
        let q = format!("SEARCH UID {}:{}", first, last);
        let (_, lines) = self.command(&[Ok(&q)]).map_err(|e| format!("cautarea celor noi: {}", e.trim()))?;
        let mut out: Vec<u32> = Vec::new();
        for l in &lines {
            let mut w = l.text.split_ascii_whitespace();
            if w.next() == Some("*") && w.next().is_some_and(|k| k.eq_ignore_ascii_case("SEARCH")) {
                out.extend(w.filter_map(|n| n.parse::<u32>().ok()).filter(|&n| n > 0));
            }
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// P6-TUF-111: which of `uids` are still in the open folder (SEARCH UID <set>, then their UIDs).
    pub fn search_uid_set(&mut self, uids: &[u32]) -> Result<Vec<u32>, String> {
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let set: Vec<String> = uids.iter().map(|u| format!("{}", u)).collect();
        let q = format!("SEARCH UID {}", set.join(","));
        let (_, lines) = self.command(&[Ok(&q)]).map_err(|e| format!("cautarea scrisorilor alese: {}", e.trim()))?;
        let mut numbers: Vec<u32> = Vec::new();
        for l in &lines {
            let mut w = l.text.split_ascii_whitespace();
            if w.next() == Some("*") && w.next().is_some_and(|k| k.eq_ignore_ascii_case("SEARCH")) {
                numbers.extend(w.filter_map(|n| n.parse::<u32>().ok()).filter(|&n| n > 0));
            }
        }
        Ok(self.summaries_of(&numbers)?.into_iter().map(|s| s.uid).filter(|u| uids.contains(u)).collect())
    }

    fn summaries_set(&mut self, range: &str) -> Result<Vec<Summary>, String> {
        let (_, lines) = self.command(&[Ok("FETCH "), Ok(range), Ok(" (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT CONTENT-TYPE)])")])?;
        let mut out = Vec::new();
        for l in &lines {
            let Some(number) = fetch_number(&l.text) else { continue };
            let size = l.text.find("RFC822.SIZE ").and_then(|p| {
                l.text[p + 12..].split(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse().ok())
            });
            // The server may speak of any message at any time ("* 9 FETCH (FLAGS ...)"): that is not an answer to us.
            if size.is_none() && l.literals.is_empty() {
                continue;
            }
            let head = l.literals.first().map(|v| v.as_slice()).unwrap_or(b"");
            let (h, _) = split_head(head);
            let get = |n: &str| header(&h, n).map(decode_words).unwrap_or_default();
            let uid = fetch_item(&l.text, "UID").unwrap_or(0);
            let flags = fetch_flags(&l.text);
            let has = |f: &str| flags.is_some_and(|fl| fl.split_ascii_whitespace().any(|w| w.eq_ignore_ascii_case(f)));
            let seen = flags.is_none() || has("\\Seen");
            let flagged = has("\\Flagged");
            let attached = header(&h, "Content-Type").is_some_and(type_has_files);
            out.push(Summary { number, uid, size: size.unwrap_or(0), from: get("From"), subject: get("Subject"), date: get("Date"), seen, flagged, attached });
        }
        out.sort_by_key(|s| s.number);
        Ok(out)
    }

    /// The whole message number `n`, as on the wire (BODY.PEEK: it is not marked as read).
    pub fn message(&mut self, n: u32) -> Result<Vec<u8>, String> {
        let num = format!("{}", n);
        let (_, mut lines) = self.command(&[Ok("FETCH "), Ok(&num), Ok(" BODY.PEEK[]")])?;
        for l in lines.iter_mut() {
            if fetch_number(&l.text) == Some(n) && !l.literals.is_empty() {
                return Ok(l.literals.swap_remove(0));
            }
        }
        Err(format!("scrisoarea {} nu exista", n))
    }

    pub fn logout(&mut self) {
        let _ = self.command(&[Ok("LOGOUT")]);
    }
}

/// `{n}` (or `{n+}`) at the end of a line.
fn literal_size(line: &str) -> Option<usize> {
    let body = line.strip_suffix('}')?;
    let open = body.rfind('{')?;
    let n = body[open + 1..].trim_end_matches('+');
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) || n.len() > 9 {
        return None;
    }
    n.parse().ok()
}

/// (UIDVALIDITY, the new UID) in "... [COPYUID 38505 304 3956] ..." (one message moved).
fn copy_uid(line: &str) -> Option<(u32, u32)> {
    let p = line.to_ascii_uppercase().find("[COPYUID ")?;
    let mut w = line.get(p + 9..)?.split(']').next()?.split_ascii_whitespace();
    let validity = w.next()?.parse().ok()?;
    Some((validity, w.nth(1)?.parse().ok()?))
}

/// A number item of a FETCH line: `UID 12` in `* 3 FETCH (UID 12 RFC822.SIZE ...`.
fn fetch_item(line: &str, name: &str) -> Option<u32> {
    let up = line.to_ascii_uppercase();
    let p = up.find('(')?;
    let mut w = up[p + 1..].split(|c: char| c == ' ' || c == '(' || c == ')').filter(|w| !w.is_empty());
    while let Some(k) = w.next() {
        if k == name {
            return w.next()?.parse().ok();
        }
    }
    None
}

/// The flags of a FETCH line: `\Seen \Answered` in `* 3 FETCH (UID 12 FLAGS (\Seen \Answered) RFC822.SIZE ...`.
/// Anywhere on the line: the server chooses the order of the items (P6-524), and the headers are not in it (they come
/// as a literal).
fn fetch_flags(line: &str) -> Option<&str> {
    let p = line.to_ascii_uppercase().find("FLAGS (")?;
    let rest = &line[p + 7..];
    Some(&rest[..rest.find(')')?])
}

/// The sequence number in "* N FETCH (".
fn fetch_number(line: &str) -> Option<u32> {
    let mut w = line.split(' ');
    if w.next() != Some("*") {
        return None;
    }
    let n = w.next()?.parse().ok()?;
    if w.next()?.eq_ignore_ascii_case("FETCH") { Some(n) } else { None }
}

// ---------------------------------------------------------------------------------------------------------------
// SMTP
// ---------------------------------------------------------------------------------------------------------------

pub struct Smtp<C: Conn> {
    r: Reader<C>,
}

impl<C: Conn> Smtp<C> {
    /// A reply: (code, all its text).
    fn reply(&mut self) -> Result<(u16, String), String> {
        let mut text = String::new();
        for _ in 0..1000 {
            let l = self.r.line()?;
            let l = String::from_utf8_lossy(&l).into_owned();
            let code: u16 = l.get(..3).and_then(|c| c.parse().ok()).ok_or_else(|| format!("raspuns SMTP de neinteles: {}", l))?;
            text.push_str(l.get(4..).unwrap_or(""));
            if l.as_bytes().get(3) != Some(&b'-') {
                return Ok((code, text));
            }
            text.push('\n');
        }
        Err("raspuns SMTP prea lung".to_string())
    }

    fn expect(&mut self, cmd: &str, want: u16, what: &str) -> Result<String, String> {
        if !cmd.is_empty() {
            self.r.send(cmd.as_bytes())?;
        }
        let (code, text) = self.reply()?;
        if code / 100 != want / 100 {
            return Err(format!("{}: serverul a raspuns {} {}", what, code, text.lines().next().unwrap_or("")));
        }
        Ok(text)
    }

    /// Greeting, EHLO and AUTH PLAIN.
    pub fn start(conn: C, user: &str, password: &str) -> Result<Self, String> {
        let mut s = Smtp { r: Reader::new(conn) };
        s.expect("", 220, "salutul serverului SMTP")?;
        let ehlo = s.expect("EHLO cyber-universe\r\n", 250, "EHLO")?;
        if !ehlo.lines().any(|l| l.to_ascii_uppercase().starts_with("AUTH") && l.to_ascii_uppercase().contains("PLAIN")) {
            return Err("serverul SMTP nu primeste AUTH PLAIN".to_string());
        }
        let mut cred = Vec::new();
        cred.push(0);
        cred.extend_from_slice(user.as_bytes());
        cred.push(0);
        cred.extend_from_slice(password.as_bytes());
        let cmd = format!("AUTH PLAIN {}\r\n", b64_encode(&cred));
        s.r.send(cmd.as_bytes())?;
        let (code, text) = s.reply()?;
        if code != 235 {
            return Err(format!("autentificarea a fost refuzata ({} {})", code, text.lines().next().unwrap_or("")));
        }
        Ok(s)
    }

    /// Sends one message to the given addresses.
    pub fn send(&mut self, from: &str, to: &[String], message: &[u8]) -> Result<String, String> {
        if message.len() > MAX_MESSAGE {
            return Err(format!("scrisoarea are peste {} MiB", MAX_MESSAGE >> 20));
        }
        let from = addr_spec(from).ok_or("adresa expeditorului nu e buna")?;
        self.expect(&format!("MAIL FROM:<{}>\r\n", from), 250, "MAIL FROM")?;
        for t in to {
            let a = addr_spec(t).ok_or_else(|| format!("adresa nu e buna: {}", t))?;
            self.expect(&format!("RCPT TO:<{}>\r\n", a), 250, &format!("destinatarul {}", a))?;
        }
        self.expect("DATA\r\n", 354, "DATA")?;
        let mut data = Vec::with_capacity(message.len() + message.len() / 64 + 8);
        let mut line_start = true;
        for &b in message {
            if line_start && b == b'.' {
                data.push(b'.');
            }
            data.push(b);
            line_start = b == b'\n';
        }
        if !data.ends_with(b"\r\n") {
            data.extend_from_slice(b"\r\n");
        }
        data.extend_from_slice(b".\r\n");
        self.r.send(&data)?;
        let (code, text) = self.reply()?;
        if code != 250 {
            return Err(format!("scrisoarea a fost refuzata ({} {})", code, text.lines().next().unwrap_or("")));
        }
        Ok(text)
    }

    pub fn quit(&mut self) {
        let _ = self.expect("QUIT\r\n", 221, "QUIT");
    }
}
