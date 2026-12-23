//! P6-TUF-125: HPACK, the header compression of HTTP/2 (RFC 7541). The decoder is whole: integers with a prefix (§5.1),
//! strings plain or Huffman-coded (§5.2, Appendix B), the static and the dynamic table (§2.3, §4), every
//! representation (§6), table size updates (§6.3). The encoder writes only literals that are never added to a table
//! (§6.2.2), with the name taken from the static table when it is there: a browser's few headers need no more.
//! `alloc` only, so the same file is tested on the host.

use crate::hpack_tabel::{HUFFMAN, STATIC};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, PartialEq)]
pub enum Error {
    Truncated,
    BadIndex,
    BadHuffman,
    TooBig,
    BadSizeUpdate,
}

/// §5.1: an integer with an N-bit prefix (the first byte's other bits already read by the caller).
fn integer(data: &[u8], at: &mut usize, prefix: u8) -> Result<usize, Error> {
    let max = (1usize << prefix) - 1;
    let first = *data.get(*at).ok_or(Error::Truncated)? as usize & max;
    *at += 1;
    if first < max {
        return Ok(first);
    }
    let mut v = max;
    let mut shift = 0;
    loop {
        let b = *data.get(*at).ok_or(Error::Truncated)?;
        *at += 1;
        if shift > 28 {
            return Err(Error::TooBig);
        }
        v += ((b & 0x7f) as usize) << shift;
        shift += 7;
        if b & 0x80 == 0 {
            return Ok(v);
        }
    }
}

/// Appendix B, decoded bit by bit: the code is canonical, so at each length the codes of that length are a run of
/// consecutive numbers (`first[len]` .. + `count[len]`), in the order of `symbols`.
struct Canon {
    first: [u32; 31],
    count: [u16; 31],
    start: [u16; 31],
    symbols: [u16; 257],
}

fn canon() -> Canon {
    let mut c = Canon { first: [0; 31], count: [0; 31], start: [0; 31], symbols: [0; 257] };
    let mut order: Vec<u16> = (0..257).collect();
    order.sort_by_key(|&s| (HUFFMAN[s as usize].1, HUFFMAN[s as usize].0));
    for (i, &s) in order.iter().enumerate() {
        c.symbols[i] = s;
        let (code, len) = HUFFMAN[s as usize];
        let l = len as usize;
        if c.count[l] == 0 {
            c.first[l] = code;
            c.start[l] = i as u16;
        }
        c.count[l] += 1;
    }
    c
}

pub fn huffman_decode(data: &[u8]) -> Result<Vec<u8>, Error> {
    let c = canon();
    let mut out = Vec::with_capacity(data.len() * 8 / 5);
    let (mut code, mut len) = (0u32, 0usize);
    for &b in data {
        for i in (0..8).rev() {
            code = code << 1 | u32::from(b >> i & 1);
            len += 1;
            if len > 30 {
                return Err(Error::BadHuffman);
            }
            if c.count[len] > 0 && code >= c.first[len] && code - c.first[len] < u32::from(c.count[len]) {
                let s = c.symbols[(u32::from(c.start[len]) + code - c.first[len]) as usize];
                if s == 256 {
                    return Err(Error::BadHuffman); // EOS inside a string (§5.2)
                }
                out.push(s as u8);
                code = 0;
                len = 0;
            }
        }
    }
    // The padding: fewer than 8 bits, all ones (the start of EOS).
    if len > 7 || code != (1 << len) - 1 {
        return Err(Error::BadHuffman);
    }
    Ok(out)
}

pub fn huffman_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u64, 0u32);
    for &b in data {
        let (code, len) = HUFFMAN[b as usize];
        acc = acc << len | u64::from(code);
        bits += u32::from(len);
        while bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    if bits > 0 {
        out.push((acc << (8 - bits)) as u8 | (0xff >> bits));
    }
    out
}

fn string(data: &[u8], at: &mut usize, max: usize) -> Result<Vec<u8>, Error> {
    let huff = *data.get(*at).ok_or(Error::Truncated)? & 0x80 != 0;
    let n = integer(data, at, 7)?;
    if n > max {
        return Err(Error::TooBig);
    }
    let raw = data.get(*at..*at + n).ok_or(Error::Truncated)?;
    *at += n;
    if huff { huffman_decode(raw) } else { Ok(raw.to_vec()) }
}

/// The decoder of one connection: its dynamic table lives as long as the connection.
pub struct Decoder {
    table: VecDeque<(Vec<u8>, Vec<u8>)>,
    size: usize,
    /// What the table may hold now (changed by size updates) and at most (our SETTINGS_HEADER_TABLE_SIZE).
    max: usize,
    limit: usize,
}

fn entry_size(n: &[u8], v: &[u8]) -> usize {
    n.len() + v.len() + 32
}

impl Decoder {
    pub fn new(limit: usize) -> Decoder {
        Decoder { table: VecDeque::new(), size: 0, max: limit, limit }
    }

    fn evict(&mut self) {
        while self.size > self.max {
            let (n, v) = self.table.pop_back().expect("size > 0 means entries");
            self.size -= entry_size(&n, &v);
        }
    }

    fn add(&mut self, n: Vec<u8>, v: Vec<u8>) {
        let s = entry_size(&n, &v);
        self.size += s;
        self.table.push_front((n, v));
        // An entry larger than the table empties it (§4.4).
        self.evict();
    }

    fn get(&self, i: usize) -> Result<(Vec<u8>, Vec<u8>), Error> {
        match i {
            0 => Err(Error::BadIndex),
            1..=61 => {
                let (n, v) = STATIC[i - 1];
                Ok((n.as_bytes().to_vec(), v.as_bytes().to_vec()))
            }
            _ => self.table.get(i - 62).cloned().ok_or(Error::BadIndex),
        }
    }

    /// One header block (after the frames that carry it are put together): the headers in order, names as sent
    /// (lower case in HTTP/2). `max` bounds the decoded size.
    pub fn decode(&mut self, block: &[u8], max: usize) -> Result<Vec<(String, String)>, Error> {
        let mut out = Vec::new();
        let mut at = 0;
        let mut total = 0;
        let mut first = true;
        while at < block.len() {
            let b = block[at];
            let (name, value) = if b & 0x80 != 0 {
                self.get(integer(block, &mut at, 7)?)?
            } else if b & 0xe0 == 0x20 {
                // §4.2: size updates only at the start of a block.
                let size = integer(block, &mut at, 5)?;
                if !first || size > self.limit {
                    return Err(Error::BadSizeUpdate);
                }
                self.max = size;
                self.evict();
                continue;
            } else {
                let indexing = b & 0xc0 == 0x40;
                let index = integer(block, &mut at, if indexing { 6 } else { 4 })?;
                let name = if index == 0 { string(block, &mut at, max)? } else { self.get(index)?.0 };
                let value = string(block, &mut at, max)?;
                if indexing {
                    self.add(name.clone(), value.clone());
                }
                (name, value)
            };
            first = false;
            total += name.len() + value.len() + 32;
            if total > max {
                return Err(Error::TooBig);
            }
            out.push((String::from_utf8_lossy(&name).into_owned(), String::from_utf8_lossy(&value).into_owned()));
        }
        Ok(out)
    }
}

fn put_integer(out: &mut Vec<u8>, first: u8, prefix: u8, mut v: usize) {
    let max = (1usize << prefix) - 1;
    if v < max {
        out.push(first | v as u8);
        return;
    }
    out.push(first | max as u8);
    v -= max;
    while v >= 0x80 {
        out.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    put_integer(out, 0, 7, s.len());
    out.extend_from_slice(s);
}

/// Encodes headers (names already in lower case): an exact static entry is indexed (§6.1), any other a literal never
/// indexed (§6.2.3: nothing of ours stays in the server's table), with the static name when there is one.
pub fn encode(headers: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(n, v) in headers {
        if let Some(i) = STATIC.iter().position(|&(sn, sv)| sn == n && sv == v && !v.is_empty()) {
            put_integer(&mut out, 0x80, 7, i + 1);
            continue;
        }
        match STATIC.iter().position(|&(sn, _)| sn == n) {
            Some(i) => put_integer(&mut out, 0x10, 4, i + 1),
            None => {
                out.push(0x10);
                put_string(&mut out, n.as_bytes());
            }
        }
        put_string(&mut out, v.as_bytes());
    }
    out
}
