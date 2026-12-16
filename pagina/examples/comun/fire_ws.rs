//! A small WebSocket client for the test runner (RFC 6455), over the same local connections as `retea.rs`.

use super::retea::{Event, connect};
use cyber_pagina::SocketEvent;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::Sender;

pub struct Line {
    s: TcpStream,
    /// Data sent before the connection is ready waits (pages cannot do it; our own close can).
    closing: bool,
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend((data.len() as u64 * 8).to_be_bytes());
    for block in m.chunks(64) {
        let mut w = [0u32; 80];
        for (i, c) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, x) in w.iter().enumerate() {
            let (f, k) = match i {
                0..20 => (b & c | !b & d, 0x5a827999),
                20..40 => (b ^ c ^ d, 0x6ed9eba1),
                40..60 => (b & c | b & d | c & d, 0x8f1bbcdcu32),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*x);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0; 20];
    for (o, x) in out.chunks_mut(4).zip(h) {
        o.copy_from_slice(&x.to_be_bytes());
    }
    out
}

fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3)
        .flat_map(|c| {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            (0..4).map(move |i| if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        })
        .collect()
}

fn frame(op: u8, data: &[u8]) -> Vec<u8> {
    let mut f = vec![0x80 | op];
    match data.len() {
        n if n < 126 => f.push(0x80 | n as u8),
        n if n < 65536 => {
            f.push(0x80 | 126);
            f.extend((n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend((n as u64).to_be_bytes());
        }
    }
    // (The mask hides nothing here: it only has to be there.)
    let mask = [0x12u8, 0x34, 0x56, 0x78];
    f.extend(mask);
    f.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

impl Line {
    pub fn send(&mut self, data: &[u8], binary: bool) {
        if !self.closing {
            let _ = self.s.write_all(&frame(if binary { 2 } else { 1 }, data));
        }
    }
    pub fn close(&mut self, code: u16, reason: &str) {
        self.closing = true;
        let mut b = Vec::new();
        if code != 1005 {
            b.extend(code.to_be_bytes());
            b.extend(reason.bytes());
        }
        let _ = self.s.write_all(&frame(8, &b));
    }
    /// Stops at once.
    pub fn cut(&self) {
        let _ = self.s.shutdown(std::net::Shutdown::Both);
    }
}

/// Connects on a thread of its own; what happens comes as `Event::Socket`. `headers` = those of the handshake.
pub fn open(id: u32, url: String, protocols: String, headers: Vec<(String, String)>, tx: Sender<Event>) -> Option<Line> {
    let lost = move |tx: &Sender<Event>| drop(tx.send(Event::Socket(id, SocketEvent::Close { code: 1006, reason: String::new(), clean: false })));
    let (s, host, path) = match connect(&url) {
        Ok(x) => x,
        Err(_) => {
            lost(&tx);
            return None;
        }
    };
    let line = s.try_clone().ok().map(|s| Line { s, closing: false });
    std::thread::spawn(move || {
        if run(id, s, &host, &path, &url, &protocols, &headers, &tx).is_none() {
            lost(&tx);
        }
    });
    line
}

#[allow(clippy::too_many_arguments)]
fn run(id: u32, mut s: TcpStream, host: &str, path: &str, url: &str, protocols: &str, headers: &[(String, String)], tx: &Sender<Event>) -> Option<()> {
    let key = base64(&sha1(format!("{id} {:?}", std::time::SystemTime::now()).as_bytes())[..16]);
    let mut ask = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n");
    if !protocols.is_empty() {
        ask += &format!("Sec-WebSocket-Protocol: {protocols}\r\n");
    }
    for (k, v) in headers {
        ask += &format!("{k}: {v}\r\n");
    }
    s.write_all((ask + "\r\n").as_bytes()).ok()?;
    let mut have: Vec<u8> = Vec::new();
    let more = |s: &mut TcpStream, have: &mut Vec<u8>| -> Option<()> {
        let mut b = [0u8; 65536];
        let n = s.read(&mut b).ok().filter(|n| *n > 0)?;
        have.extend(&b[..n]);
        Some(())
    };
    let end = loop {
        if let Some(i) = have.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if have.len() > 1 << 20 {
            return None;
        }
        more(&mut s, &mut have)?;
    };
    let head: String = have.drain(..end + 4).map(|b| b as char).collect();
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.to_string();
    let answer: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string())).collect();
    let get = |n: &str| answer.iter().filter(|h| h.0 == n).map(|h| h.1.as_str()).collect::<Vec<_>>();
    let _ = tx.send(Event::SocketHead(url.to_string(), answer.clone()));
    let accept = base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
    let chosen = get("sec-websocket-protocol");
    let good = status == "101"
        && get("upgrade").iter().any(|v| v.eq_ignore_ascii_case("websocket"))
        && get("connection").iter().any(|v| v.split(',').any(|t| t.trim().eq_ignore_ascii_case("upgrade")))
        && get("sec-websocket-accept") == [accept.as_str()]
        && get("sec-websocket-extensions").is_empty()
        && chosen.len() <= 1
        && chosen.first().is_none_or(|c| protocols.split(", ").any(|p| p == *c))
        && (protocols.is_empty() || !chosen.is_empty());
    if !good {
        return None;
    }
    tx.send(Event::Socket(id, SocketEvent::Open(chosen.first().unwrap_or(&"").to_string()))).ok()?;
    let (mut kind, mut message): (u8, Vec<u8>) = (0, Vec::new());
    loop {
        let (fin, op, body) = loop {
            let (a, b) = match have[..] {
                [a, b, ..] => (a, b),
                _ => {
                    more(&mut s, &mut have)?;
                    continue;
                }
            };
            // No reserved bits, and servers do not mask.
            if a & 0x70 != 0 || b & 0x80 != 0 {
                return None;
            }
            let (from, n) = match b & 127 {
                126 if have.len() >= 4 => (4, u16::from_be_bytes([have[2], have[3]]) as usize),
                127 if have.len() >= 10 => (10, u64::from_be_bytes(have[2..10].try_into().ok()?) as usize),
                126 | 127 => {
                    more(&mut s, &mut have)?;
                    continue;
                }
                n => (2, n as usize),
            };
            if n > 1 << 30 {
                return None;
            }
            if have.len() < from + n {
                more(&mut s, &mut have)?;
                continue;
            }
            let body = have[from..from + n].to_vec();
            have.drain(..from + n);
            break (a & 0x80 != 0, a & 15, body);
        };
        match op {
            8 => {
                let code = if body.len() >= 2 { u16::from_be_bytes([body[0], body[1]]) } else { 1005 };
                if body.len() == 1 {
                    return None;
                }
                let reason = String::from_utf8(body.get(2..).unwrap_or(&[]).to_vec()).ok()?;
                let _ = s.write_all(&frame(8, &body));
                tx.send(Event::Socket(id, SocketEvent::Close { code, reason, clean: true })).ok()?;
                return Some(());
            }
            9 => drop(s.write_all(&frame(10, &body))),
            10 => {}
            0 | 1 | 2 => {
                if (op == 0) != (kind != 0) {
                    return None;
                }
                if op != 0 {
                    kind = op;
                }
                message.extend(body);
                if fin {
                    let m = std::mem::take(&mut message);
                    let e = if kind == 1 { SocketEvent::Text(String::from_utf8(m).ok()?) } else { SocketEvent::Bytes(m) };
                    kind = 0;
                    tx.send(Event::Socket(id, e)).ok()?;
                }
            }
            _ => return None,
        }
    }
}
