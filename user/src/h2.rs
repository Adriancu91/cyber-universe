//! P6-TUF-125: HTTP/2 (RFC 9113) for one request on a fresh connection, as `http_client` does with HTTP/1.1: the
//! preface and SETTINGS (push off, a large window), the request as HEADERS (+ CONTINUATION) and DATA on stream 1, the
//! answer gathered from HEADERS / CONTINUATION / DATA (padding and priority taken off), flow control both ways
//! (WINDOW_UPDATE), PING answered, SETTINGS acknowledged, RST_STREAM and GOAWAY turned into errors, then GOAWAY.
//! Headers go through `hpack`. `alloc` only (the pipe is a trait), so the same file is tested on the host.

use crate::hpack;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// The decrypted byte stream under HTTP/2 (TLS with ALPN "h2").
pub trait Pipe {
    fn send(&mut self, data: &[u8]) -> Result<(), String>;
    /// At least one byte, or 0 when the other side closed.
    fn recv(&mut self, out: &mut [u8]) -> Result<usize, String>;
}

pub struct Answer {
    pub status: u16,
    /// Without the pseudo-headers; names in lower case, as HTTP/2 sends them.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

const DATA: u8 = 0;
const HEADERS: u8 = 1;
const RST_STREAM: u8 = 3;
const SETTINGS: u8 = 4;
const PUSH_PROMISE: u8 = 5;
const PING: u8 = 6;
const GOAWAY: u8 = 7;
const WINDOW_UPDATE: u8 = 8;
const CONTINUATION: u8 = 9;

const END_STREAM: u8 = 0x1;
const ACK: u8 = 0x1;
const END_HEADERS: u8 = 0x4;
const PADDED: u8 = 0x8;
const PRIORITY: u8 = 0x20;

/// What we let the server send before it must wait for a WINDOW_UPDATE (per stream and for the connection).
const WINDOW: u32 = 1 << 24;
/// The largest frame we accept (the default; we do not raise it) and the size of our HPACK table.
const MAX_FRAME: usize = 16_384;
const TABLE: usize = 4096;
const MAX_HEADERS: usize = 256 * 1024;

fn frame(kind: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let n = payload.len();
    let mut f = Vec::with_capacity(9 + n);
    f.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8, kind, flags]);
    f.extend_from_slice(&(stream & 0x7fff_ffff).to_be_bytes());
    f.extend_from_slice(payload);
    f
}

/// Error codes of §7, for the messages.
fn code_name(c: u32) -> &'static str {
    match c {
        0 => "fara eroare",
        1 => "eroare de protocol",
        2 => "eroare interna",
        3 => "control al fluxului",
        7 => "refuzat",
        8 => "anulat",
        11 => "calmeaza-te",
        13 => "cere HTTP/1.1",
        _ => "alt cod",
    }
}

struct Reader<'p, P: Pipe> {
    pipe: &'p mut P,
    buf: Vec<u8>,
    at: usize,
}

impl<P: Pipe> Reader<'_, P> {
    /// The next frame: (type, flags, stream, payload).
    fn next(&mut self) -> Result<(u8, u8, u32, Vec<u8>), String> {
        loop {
            let have = self.buf.len() - self.at;
            if have >= 9 {
                let h = &self.buf[self.at..self.at + 9];
                let len = (h[0] as usize) << 16 | (h[1] as usize) << 8 | h[2] as usize;
                if len > MAX_FRAME {
                    return Err(format!("HTTP/2: cadru prea mare ({} octeti)", len));
                }
                if have >= 9 + len {
                    let (kind, flags) = (h[3], h[4]);
                    let stream = u32::from_be_bytes([h[5], h[6], h[7], h[8]]) & 0x7fff_ffff;
                    let payload = self.buf[self.at + 9..self.at + 9 + len].to_vec();
                    self.at += 9 + len;
                    if self.at > 64 * 1024 {
                        self.buf.drain(..self.at);
                        self.at = 0;
                    }
                    return Ok((kind, flags, stream, payload));
                }
            }
            let mut chunk = vec![0u8; 16 * 1024];
            let n = self.pipe.recv(&mut chunk)?;
            if n == 0 {
                return Err(String::from("HTTP/2: conexiunea s-a inchis inainte de raspuns"));
            }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }
}

/// Takes off the padding (and the priority fields of HEADERS) of a frame's payload (§6.1, §6.2).
fn unpad(flags: u8, mut p: Vec<u8>, priority: bool) -> Result<Vec<u8>, String> {
    let mut start = 0;
    let mut pad = 0;
    if flags & PADDED != 0 {
        pad = *p.first().ok_or("HTTP/2: cadru cu umplutura goala")? as usize;
        start = 1;
    }
    if priority && flags & PRIORITY != 0 {
        start += 5;
    }
    if start + pad > p.len() {
        return Err(String::from("HTTP/2: umplutura mai mare decat cadrul"));
    }
    let end = p.len() - pad;
    p.truncate(end);
    p.drain(..start);
    Ok(p)
}

/// One request on a new connection. `headers`: names in lower case, without the connection-specific ones.
#[allow(clippy::too_many_arguments)]
pub fn exchange<P: Pipe>(pipe: &mut P, method: &str, authority: &str, path: &str, headers: &[(String, String)], body: &[u8], max_body: usize) -> Result<Answer, String> {
    // The preface, our SETTINGS (ENABLE_PUSH 0, INITIAL_WINDOW_SIZE, HEADER_TABLE_SIZE) and the connection's window.
    let mut out = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec();
    let mut settings = Vec::new();
    for (id, v) in [(2u16, 0u32), (4, WINDOW), (1, TABLE as u32)] {
        settings.extend_from_slice(&id.to_be_bytes());
        settings.extend_from_slice(&v.to_be_bytes());
    }
    out.extend(frame(SETTINGS, 0, 0, &settings));
    out.extend(frame(WINDOW_UPDATE, 0, 0, &(WINDOW - 65_535).to_be_bytes()));
    let mut list: Vec<(&str, &str)> = vec![(":method", method), (":scheme", "https"), (":authority", authority), (":path", path)];
    for (k, v) in headers {
        if !matches!(k.as_str(), "connection" | "host" | "keep-alive" | "proxy-connection" | "transfer-encoding" | "upgrade" | "te") {
            list.push((k, v));
        }
    }
    let block = hpack::encode(&list);
    // The first piece in HEADERS, the rest in CONTINUATION frames.
    let pieces: Vec<&[u8]> = if block.is_empty() { vec![&block[..]] } else { block.chunks(MAX_FRAME).collect() };
    for (i, piece) in pieces.iter().enumerate() {
        let last = i + 1 == pieces.len();
        let flags = if last { END_HEADERS } else { 0 } | if i == 0 && body.is_empty() { END_STREAM } else { 0 };
        out.extend(frame(if i == 0 { HEADERS } else { CONTINUATION }, flags, 1, piece));
    }
    pipe.send(&out)?;

    let mut r = Reader { pipe, buf: Vec::new(), at: 0 };
    // Sending the body needs the server's windows and frame size.
    let (mut send_conn, mut send_stream, mut send_frame) = (65_535i64, 65_535i64, MAX_FRAME);
    let mut sent = 0;
    let mut status = None;
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut data = Vec::new();
    let mut decoder = hpack::Decoder::new(TABLE);
    // A header block being put together: (stream, its bytes, END_STREAM on its HEADERS).
    let mut block: Option<(u32, Vec<u8>, bool)> = None;
    let mut unacked = 0usize;
    let mut done = false;
    while !done {
        // The body goes out as the windows allow.
        while sent < body.len() && send_conn > 0 && send_stream > 0 {
            let n = (body.len() - sent).min(send_frame).min(send_conn as usize).min(send_stream as usize);
            let last = sent + n == body.len();
            r.pipe.send(&frame(DATA, if last { END_STREAM } else { 0 }, 1, &body[sent..sent + n]))?;
            sent += n;
            send_conn -= n as i64;
            send_stream -= n as i64;
        }
        let (kind, flags, stream, payload) = r.next()?;
        if let Some((s, _, _)) = &block
            && (kind != CONTINUATION || stream != *s)
        {
            return Err(String::from("HTTP/2: lipseste CONTINUATION"));
        }
        match kind {
            SETTINGS if stream == 0 => {
                if flags & ACK != 0 {
                    continue;
                }
                if payload.len() % 6 != 0 {
                    return Err(String::from("HTTP/2: SETTINGS stricat"));
                }
                for s in payload.chunks(6) {
                    let v = u32::from_be_bytes([s[2], s[3], s[4], s[5]]);
                    match u16::from_be_bytes([s[0], s[1]]) {
                        4 if v > 0x7fff_ffff => return Err(String::from("HTTP/2: fereastra prea mare")),
                        // §6.9.2: a new initial window changes the open stream's window by the difference.
                        4 => {
                            send_stream += i64::from(v) - 65_535;
                        }
                        5 if (16_384..=16_777_215).contains(&v) => send_frame = (v as usize).min(MAX_FRAME),
                        5 => return Err(String::from("HTTP/2: marime de cadru gresita")),
                        _ => {}
                    }
                }
                r.pipe.send(&frame(SETTINGS, ACK, 0, &[]))?;
            }
            PING if stream == 0 && payload.len() == 8 => {
                if flags & ACK == 0 {
                    r.pipe.send(&frame(PING, ACK, 0, &payload))?;
                }
            }
            WINDOW_UPDATE if payload.len() == 4 => {
                let inc = i64::from(u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) & 0x7fff_ffff);
                match stream {
                    0 => send_conn += inc,
                    1 => send_stream += inc,
                    _ => {}
                }
            }
            GOAWAY if stream == 0 && payload.len() >= 8 => {
                let last = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) & 0x7fff_ffff;
                let code = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
                // Stream 1 may still finish when the server says it will process it.
                if last < 1 || code != 0 {
                    return Err(format!("HTTP/2: serverul inchide conexiunea ({}, cod {})", code_name(code), code));
                }
            }
            RST_STREAM if stream == 1 && payload.len() == 4 => {
                let code = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                return Err(format!("HTTP/2: serverul a oprit cererea ({}, cod {})", code_name(code), code));
            }
            PUSH_PROMISE => return Err(String::from("HTTP/2: PUSH_PROMISE desi l-am oprit")),
            HEADERS | CONTINUATION => {
                let mut piece = if kind == HEADERS { unpad(flags, payload, true)? } else { payload };
                let (s, mut bytes, ends) = match block.take() {
                    Some(b) => b,
                    None if kind == HEADERS => (stream, Vec::new(), flags & END_STREAM != 0),
                    None => return Err(String::from("HTTP/2: CONTINUATION fara HEADERS")),
                };
                bytes.append(&mut piece);
                if bytes.len() > MAX_HEADERS {
                    return Err(String::from("HTTP/2: antete prea mari"));
                }
                if flags & END_HEADERS == 0 {
                    block = Some((s, bytes, ends));
                    continue;
                }
                // Every block goes through the decoder, so its table stays the server's.
                let list = decoder.decode(&bytes, MAX_HEADERS).map_err(|e| format!("HTTP/2: antete HPACK stricate ({:?})", e))?;
                if s != 1 {
                    continue;
                }
                let code = list.iter().find(|(k, _)| k == ":status").and_then(|(_, v)| v.parse::<u16>().ok());
                match (status, code) {
                    // 1xx answers come before the real one (§8.1).
                    (None, Some(c)) if (100..200).contains(&c) => {}
                    (None, Some(c)) => {
                        status = Some(c);
                        fields = list.into_iter().filter(|(k, _)| !k.starts_with(':')).collect();
                    }
                    (None, None) => return Err(String::from("HTTP/2: raspuns fara :status")),
                    // Trailers: not used.
                    (Some(_), _) => {}
                }
                done = ends && status.is_some();
            }
            DATA => {
                let size = payload.len();
                let piece = unpad(flags, payload, false)?;
                if stream == 1 {
                    if status.is_none() {
                        return Err(String::from("HTTP/2: date inainte de antete"));
                    }
                    if data.len() + piece.len() > max_body {
                        return Err(format!("raspuns prea mare (peste {} KiB)", max_body >> 10));
                    }
                    data.extend_from_slice(&piece);
                    done = flags & END_STREAM != 0;
                }
                // Give the window back once a good part of it is used (padding counts too).
                unacked += size;
                if unacked >= (WINDOW / 2) as usize && !done {
                    let inc = (unacked as u32).to_be_bytes();
                    let mut w = frame(WINDOW_UPDATE, 0, 0, &inc);
                    w.extend(frame(WINDOW_UPDATE, 0, 1, &inc));
                    r.pipe.send(&w)?;
                    unacked = 0;
                }
            }
            _ => {} // PRIORITY, frames of other streams, unknown types: ignored (§5.5)
        }
    }
    // We are done with the connection: GOAWAY (last stream 0, no error).
    let _ = r.pipe.send(&frame(GOAWAY, 0, 0, &[0, 0, 0, 0, 0, 0, 0, 0]));
    let status = status.ok_or("HTTP/2: fara raspuns")?;
    if let Some(len) = fields.iter().find(|(k, _)| k == "content-length").and_then(|(_, v)| v.parse::<usize>().ok())
        && len != data.len()
        && status != 304
        && method != "HEAD"
    {
        return Err(format!("HTTP/2: {} octeti in loc de {}", data.len(), len));
    }
    Ok(Answer { status, headers: fields, body: data })
}

/// `"name: value\r\n..."` lines (the way `http_client` takes extra headers) as HTTP/2 headers.
pub fn header_lines(text: &str) -> Vec<(String, String)> {
    text.split("\r\n").filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect()
}
