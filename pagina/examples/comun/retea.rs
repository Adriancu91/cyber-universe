//! A small HTTP/1.1 client for the test runner: talks only to the WPT server started on this machine (127.0.0.1),
//! whatever the name in the address. `https` goes through `tools/tls_local.py`, which adds TLS (port + 10000).

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::mpsc::Sender;
use std::time::Duration;

pub struct Ask {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

pub enum Event {
    Start(u32, u16, String, Vec<(String, String)>),
    Data(u32, Vec<u8>),
    End(u32, Result<(), String>),
    /// The answer to `Pagina::load_later`.
    Loaded(u32, Option<cyber_pagina::Resource>),
    Socket(u32, cyber_pagina::SocketEvent),
    /// The headers with which the server answered a WebSocket handshake (address, headers).
    SocketHead(String, Vec<(String, String)>),
}

pub struct Answer {
    pub status: u16,
    pub text: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// The names that lead to the WPT server.
fn ours(host: &str) -> bool {
    !host.starts_with("nonexistent") && ["web-platform.test", "not-web-platform.test"].iter().any(|h| host == *h || host.strip_suffix(h).is_some_and(|r| r.ends_with('.')))
        || matches!(host, "localhost" | "127.0.0.1")
}

pub fn connect(url: &str) -> Result<(TcpStream, String, String), String> {
    let (scheme, rest) = url.split_once("://").ok_or("bad address")?;
    let rest = rest.split('#').next().unwrap_or("");
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(cut);
    let host = host.rsplit('@').next().unwrap_or(host);
    let (name, port) = match host.rsplit_once(':') {
        Some((n, p)) => (n, p.parse::<u16>().map_err(|_| "bad port")?),
        None => (host, if matches!(scheme, "https" | "wss") { 443 } else { 80 }),
    };
    if !ours(name) {
        return Err("no such host".into());
    }
    // (The FedCM tests reach the list at the root of a site through a proxy of their own, `support/proxy.sub.pac`.)
    let port = if port == 443 && path.starts_with("/.well-known/web-identity") { 8443 } else { port };
    if port < 8000 || port > 9999 {
        return Err("connection refused".into());
    }
    let port = if matches!(scheme, "https" | "wss") { port + 10000 } else { port };
    let s = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    Ok((s, host.to_string(), path))
}

/// Header values are byte strings: one character = one byte.
fn bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

struct Lines {
    s: TcpStream,
    have: Vec<u8>,
    at: usize,
}

impl Lines {
    fn fill(&mut self) -> Result<bool, String> {
        if self.at == self.have.len() {
            self.have.clear();
            self.at = 0;
        }
        let mut b = [0u8; 65536];
        let n = self.s.read(&mut b).map_err(|e| e.to_string())?;
        self.have.extend_from_slice(&b[..n]);
        Ok(n > 0)
    }
    fn line(&mut self) -> Result<String, String> {
        loop {
            if let Some(i) = self.have[self.at..].iter().position(|c| *c == b'\n') {
                let l = &self.have[self.at..self.at + i];
                let l = l.strip_suffix(b"\r").unwrap_or(l);
                let t = l.iter().map(|b| *b as char).collect();
                self.at += i + 1;
                return Ok(t);
            }
            if !self.fill()? {
                return Err("the connection was closed".into());
            }
        }
    }
    /// What has come, at most `max` bytes; empty = the end.
    fn some(&mut self, max: usize) -> Result<Vec<u8>, String> {
        if self.at == self.have.len() && !self.fill()? {
            return Ok(Vec::new());
        }
        let n = max.min(self.have.len() - self.at);
        let out = self.have[self.at..self.at + n].to_vec();
        self.at += n;
        Ok(out)
    }
}

type Head = (u16, String, Vec<(String, String)>);

/// One exchange; `start` gets the head, `data` every piece (false = stop).
fn exchange(s: TcpStream, host: &str, path: &str, r: &Ask, start: &mut dyn FnMut(Head), data: &mut dyn FnMut(Vec<u8>) -> bool) -> Result<(), String> {
    let mut out = format!("{} {path} HTTP/1.1\r\nHost: {host}\r\n", r.method).into_bytes();
    for (k, v) in &r.headers {
        out.extend(bytes(k));
        out.extend(b": ");
        out.extend(bytes(v));
        out.extend(b"\r\n");
    }
    let has = |n: &str| r.headers.iter().any(|h| h.0.eq_ignore_ascii_case(n));
    if !has("content-length") {
        match &r.body {
            Some(b) => out.extend(format!("Content-Length: {}\r\n", b.len()).bytes()),
            None if matches!(r.method.as_str(), "POST" | "PUT") => out.extend(b"Content-Length: 0\r\n"),
            None => {}
        }
    }
    if !has("connection") {
        out.extend(b"Connection: keep-alive\r\n");
    }
    out.extend(b"\r\n");
    if let Some(b) = &r.body {
        out.extend(b);
    }
    let mut w = s.try_clone().map_err(|e| e.to_string())?;
    // The server may answer before it has read everything.
    let sent = w.write_all(&out);
    let mut l = Lines { s, have: Vec::new(), at: 0 };
    let (status, text, headers) = loop {
        let first = l.line().map_err(|e| sent.as_ref().err().map_or(e, |x| x.to_string()))?;
        let mut p = first.splitn(3, ' ');
        let version = p.next().unwrap_or("");
        if !version.starts_with("HTTP/") {
            return Err("not an HTTP answer".into());
        }
        let status: u16 = p.next().and_then(|c| c.trim().parse().ok()).ok_or("bad status")?;
        let text = p.next().unwrap_or("").to_string();
        let mut headers: Vec<(String, String)> = Vec::new();
        loop {
            let h = l.line()?;
            if h.is_empty() {
                break;
            }
            if h.contains(['\0', '\r']) {
                return Err("a control character in a header".into());
            }
            if h.starts_with([' ', '\t']) {
                if let Some(last) = headers.last_mut() {
                    last.1.push(' ');
                    last.1.push_str(h.trim_matches([' ', '\t']));
                }
                continue;
            }
            if let Some((k, v)) = h.split_once(':') {
                headers.push((k.to_string(), v.trim_matches([' ', '\t']).to_string()));
            }
        }
        if !(100..200).contains(&status) || status == 101 {
            break (status, text, headers);
        }
    };
    let get = |n: &str| headers.iter().find(|h| h.0.eq_ignore_ascii_case(n)).map(|h| h.1.clone());
    let chunked = get("transfer-encoding").is_some_and(|t| t.to_ascii_lowercase().contains("chunked"));
    let mut lengths: Vec<String> = headers.iter().filter(|h| h.0.eq_ignore_ascii_case("content-length")).flat_map(|h| h.1.split(',').map(|x| x.trim().to_string()).collect::<Vec<_>>()).collect();
    lengths.dedup();
    if !chunked && lengths.len() > 1 {
        return Err("different lengths".into());
    }
    let length: Option<usize> = lengths.first().and_then(|t| t.parse().ok());
    let packed = get("content-encoding").map(|e| e.trim().to_ascii_lowercase()).filter(|e| matches!(e.as_str(), "gzip" | "x-gzip" | "deflate" | "br" | "zstd"));
    start((status, text, headers));
    if r.method == "HEAD" || matches!(status, 101 | 204 | 205 | 304) {
        return Ok(());
    }
    let mut kept = Vec::new();
    let mut give = |b: Vec<u8>| {
        if packed.is_some() {
            kept.extend(b);
            true
        } else {
            b.is_empty() || data(b)
        }
    };
    if chunked {
        loop {
            let size = l.line()?;
            let mut left = usize::from_str_radix(size.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "bad chunk")?;
            if left == 0 {
                while l.line().is_ok_and(|t| !t.is_empty()) {}
                break;
            }
            while left > 0 {
                let b = l.some(left)?;
                if b.is_empty() {
                    return Err("the connection was closed".into());
                }
                left -= b.len();
                if !give(b) {
                    return Ok(());
                }
            }
            l.line()?;
        }
    } else {
        let mut left = length.unwrap_or(usize::MAX);
        while left > 0 {
            let b = l.some(left)?;
            if b.is_empty() {
                if length.is_some() {
                    return Err("the connection was closed".into());
                }
                break;
            }
            left -= b.len();
            if !give(b) {
                return Ok(());
            }
        }
    }
    if let Some(p) = packed {
        if !kept.is_empty() {
            data(super::inflate::unpack(&p, &kept).ok_or("bad compressed data")?);
        }
    }
    Ok(())
}

/// Starts an exchange on a thread of its own; `shutdown` on the socket given back ends it.
pub fn start(id: u32, r: Ask, tx: Sender<Event>) -> Option<TcpStream> {
    let (s, host, path) = match connect(&r.url) {
        Ok(x) => x,
        Err(e) => {
            let _ = tx.send(Event::End(id, Err(e)));
            return None;
        }
    };
    let keep = s.try_clone().ok();
    std::thread::spawn(move || {
        let end = exchange(s, &host, &path, &r, &mut |h| drop(tx.send(Event::Start(id, h.0, h.1, h.2))), &mut |b| tx.send(Event::Data(id, b)).is_ok());
        let _ = tx.send(Event::End(id, end));
    });
    keep
}

/// One exchange, waited for.
pub fn whole(r: &Ask) -> Result<Answer, String> {
    let (s, host, path) = connect(&r.url)?;
    let end = s.try_clone();
    let (mut head, mut body) = (None, Vec::new());
    exchange(s, &host, &path, r, &mut |h| head = Some(h), &mut |b| {
        body.extend(b);
        true
    })?;
    if let Ok(e) = end {
        let _ = e.shutdown(Shutdown::Both);
    }
    let (status, text, headers) = head.ok_or("no answer")?;
    Ok(Answer { status, text, headers, body })
}
