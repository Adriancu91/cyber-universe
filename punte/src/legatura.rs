//! The form of the link between the OS and the relay (C-202 step b, P6-560): who speaks when, both proofs of the key, and how
//! one HTTP request travels. No network here: bytes in, pieces out, so the same code is tested on the host.
//!
//! ```text
//! OS -> relay   GET /punte HTTP/1.1 + Upgrade: cyber-punte/1      (409 = another OS holds the one place)
//! relay -> OS   101, then  ASTEPT <nonce of the relay, 64 hex digits>
//! OS -> relay   OS <nonce of the OS> <proof of the OS>
//! relay -> OS   RELEU <proof of the relay>                        (CHEIE = the OS's proof is wrong, and the link is closed)
//! relay -> OS   CERERE <number> <head bytes> <body bytes>, then the head and the body
//! OS -> relay   RASPUNS <number> <HTTP status> <body bytes>, then the body (JSON, or nothing)
//! either way    ping, answered pong                               (the OS answers nothing while it works on a request)
//! ```
//! Every line ends in `\n`. The head is the HTTP method on its first line, then one `name: value` line per header.
//! The key itself never travels: a proof is an HMAC-SHA256 over both nonces, with a different label for each side, so neither
//! an old proof nor the other side's own can be sent back. The bytes are protected by the TLS link underneath.

use crate::mcp::BODY_MAX;
use alloc::{format, string::String, vec::Vec};
use cyber_crypto::{hmac::hmac, sha2::Sha256};

pub const UPGRADE: &str = "cyber-punte/1";
pub const PATH: &str = "/punte";
/// The key (`punte.cheie`): so many visible characters, no spaces.
pub const KEY_MIN: usize = 32;
pub const KEY_MAX: usize = 256;
/// The longest line. `OS` and its two values take 132 bytes.
const LINE_MAX: usize = 160;
/// The largest head of one request.
pub const HEAD_MAX: usize = 16 * 1024;
/// Most headers in one request.
const HEADERS_MAX: usize = 100;

const LABEL_OS: &[u8] = b"cyber-punte/1 os\0";
const LABEL_RELAY: &[u8] = b"cyber-punte/1 releu\0";

/// The key out of its file, or `None` when it is not one.
pub fn key(file: &[u8]) -> Option<&[u8]> {
    let key = file.trim_ascii();
    ((KEY_MIN..=KEY_MAX).contains(&key.len()) && key.iter().all(|b| (0x21..0x7f).contains(b))).then_some(key)
}

fn proof(label: &[u8], key: &[u8], relay: &[u8; 32], os: &[u8; 32]) -> [u8; 32] {
    let mut data = Vec::with_capacity(label.len() + 64);
    data.extend_from_slice(label);
    data.extend_from_slice(relay);
    data.extend_from_slice(os);
    let mut out = [0; 32];
    hmac::<Sha256>(key, &data, &mut out);
    out
}

pub fn os_proof(key: &[u8], relay: &[u8; 32], os: &[u8; 32]) -> [u8; 32] {
    proof(LABEL_OS, key, relay, os)
}

pub fn relay_proof(key: &[u8], relay: &[u8; 32], os: &[u8; 32]) -> [u8; 32] {
    proof(LABEL_RELAY, key, relay, os)
}

/// The OS's answer to `ASTEPT`.
pub fn os_line(key: &[u8], relay: &[u8; 32], os: &[u8; 32]) -> String {
    format!("OS {} {}\n", crate::mcp::hex(os), crate::mcp::hex(&os_proof(key, relay, os)))
}

/// One thing the relay said.
#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    Ping,
    Pong,
    /// The place is ours; the relay's nonce.
    Wait([u8; 32]),
    /// The relay's proof (not checked yet).
    Relay([u8; 32]),
    WrongKey,
    Request { number: u32, head: Vec<u8>, body: Vec<u8> },
    /// A word of a newer relay: nothing to do.
    Other,
}

/// Cuts the relay's bytes into what it said. After an `Err` the link has no meaning any more and must be closed.
#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
    /// The request being received: its number, head and body sizes.
    request: Option<(u32, usize, usize)>,
    /// Requests are taken only after both proofs.
    trusted: bool,
}

impl Reader {
    pub fn new() -> Reader {
        Reader::default()
    }

    pub fn trust(&mut self) {
        self.trusted = true;
    }

    /// In the middle of something: the rest must come soon.
    pub fn partial(&self) -> bool {
        self.request.is_some() || !self.buf.is_empty()
    }

    pub fn feed(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// The next whole thing said; `None` = more bytes are needed.
    pub fn next(&mut self) -> Result<Option<Said>, &'static str> {
        if let Some((number, head, body)) = self.request {
            if self.buf.len() < head + body {
                return Ok(None);
            }
            self.request = None;
            let mut rest: Vec<u8> = self.buf.drain(..head + body).collect();
            let body = rest.split_off(head);
            return Ok(Some(Said::Request { number, head: rest, body }));
        }
        let end = self.buf.iter().take(LINE_MAX + 1).position(|&b| b == b'\n');
        let Some(end) = end else {
            return if self.buf.len() > LINE_MAX { Err("rand prea lung") } else { Ok(None) };
        };
        let line: Vec<u8> = self.buf.drain(..=end).collect();
        let line = core::str::from_utf8(&line).map_err(|_| "rand care nu e text")?;
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        match words.as_slice() {
            ["ping"] => Ok(Some(Said::Ping)),
            ["pong"] => Ok(Some(Said::Pong)),
            ["CHEIE"] => Ok(Some(Said::WrongKey)),
            ["ASTEPT", nonce] => unhex(nonce).map(|n| Some(Said::Wait(n))).ok_or("ASTEPT fara valoarea lui"),
            ["RELEU", proof] => unhex(proof).map(|p| Some(Said::Relay(p))).ok_or("RELEU fara dovada"),
            ["CERERE", number, head, body] => {
                if !self.trusted {
                    return Err("cerere inainte de dovada cheii");
                }
                let (Some(number), Some(head), Some(body)) = (decimal(number), decimal(head), decimal(body)) else {
                    return Err("CERERE cu numere gresite");
                };
                let (head, body) = (head as usize, body as usize);
                if head > HEAD_MAX || body > BODY_MAX {
                    return Err("cerere prea mare");
                }
                self.request = Some((number, head, body));
                self.next()
            }
            ["ASTEPT" | "RELEU" | "CERERE", ..] => Err("rand gresit de la releu"),
            _ => Ok(Some(Said::Other)),
        }
    }
}

/// The method and the headers of a request's head, or `None` when it is not one. A name or a value that another program could
/// read differently (a space before the colon, a control character, a folded line) is refused, not repaired.
pub fn head(bytes: &[u8]) -> Option<(&str, Vec<(&str, &str)>)> {
    let text = core::str::from_utf8(bytes).ok()?;
    let mut lines = text.strip_suffix('\n')?.split('\n');
    let method = lines.next().filter(|m| !m.is_empty() && m.bytes().all(|b| b.is_ascii_uppercase()))?;
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let token = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
        if name.is_empty() || !name.bytes().all(token) || value.chars().any(|c| c.is_control() && c != '\t') || headers.len() == HEADERS_MAX {
            return None;
        }
        headers.push((name, value.trim_matches([' ', '\t'])));
    }
    Some((method, headers))
}

/// The answer to request `number`, ready to send.
pub fn answer(number: u32, status: u16, body: &str) -> Vec<u8> {
    let mut out = format!("RASPUNS {} {} {}\n", number, status, body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Digits only (`parse` alone would take a `+` too).
fn decimal(word: &str) -> Option<u32> {
    word.bytes().all(|b| b.is_ascii_digit()).then(|| word.parse().ok()).flatten()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let t = text.as_bytes();
    if t.len() != 64 {
        return None;
    }
    let mut out = [0; 32];
    for (o, pair) in out.iter_mut().zip(t.chunks(2)) {
        *o = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(out)
}
