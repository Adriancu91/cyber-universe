//! `data:` URLs (RFC 2397, and the WHATWG Fetch "data: URL processor"): a resource carried in its address,
//! as base64 or percent-encoded text. Written by us from those documents.

use alloc::{string::String, vec::Vec};

/// The media type (lower-cased, without parameters; `text/plain` when empty) and the bytes of a `data:` URL.
pub fn parse(url: &str) -> Option<(String, Vec<u8>)> {
    let rest = url.trim_start();
    if rest.len() < 5 || !rest[..5].eq_ignore_ascii_case("data:") {
        return None;
    }
    let (head, body) = rest[5..].split_once(',')?;
    let mut parts = head.split(';').map(str::trim);
    let mime = parts.next().unwrap_or("").to_ascii_lowercase();
    let base64 = head.split(';').map(str::trim).any(|p| p.eq_ignore_ascii_case("base64"));
    let body = body.split('#').next().unwrap_or("");
    let bytes = percent_decode(body);
    let bytes = if base64 { decode_base64(&bytes)? } else { bytes };
    Some((if mime.is_empty() { String::from("text/plain") } else { mime }, bytes))
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let hex = |c: u8| (c as char).to_digit(16);
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (b.get(i + 1).and_then(|c| hex(*c)), b.get(i + 2).and_then(|c| hex(*c)))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// Forgiving base64 (white space skipped, padding optional).
pub fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        })
    };
    let mut clean: Vec<u8> = input.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
    while clean.last() == Some(&b'=') {
        clean.pop();
    }
    if clean.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let mut acc = 0u32;
        for (k, &c) in chunk.iter().enumerate() {
            acc |= val(c)? << (18 - 6 * k);
        }
        out.push((acc >> 16) as u8);
        if chunk.len() > 2 {
            out.push((acc >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(acc as u8);
        }
    }
    Some(out)
}
