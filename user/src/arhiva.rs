//! Archives (P6-TUF-16, coada #14 of the TUF lab = O2): ZIP, TAR and gzip, read and written.
//! - ZIP (PKWARE APPNOTE.TXT, the public format note): the central directory, stored (0) and DEFLATE (8) entries, the
//!   CRC-32 checked; encrypted entries and ZIP64 are refused. Written with DEFLATE when it is smaller, stored otherwise.
//! - TAR (POSIX ustar, IEEE 1003.1): ustar names with a prefix, GNU long names ('L') and the `path` of pax headers
//!   ('x') when reading; links and devices are skipped. Written as ustar, a GNU long name for longer paths.
//! - gzip (RFC 1952) around a TAR (.tar.gz / .tgz).
//! - DEFLATE (RFC 1951): the decoder is `png::inflate`; the compressor here finds repeats with hash chains (LZ77) and
//!   writes one block with the fixed Huffman codes.
//! Written from the public specifications; no code from zlib, libarchive, Info-ZIP or other programs.
//! Included with `#[path]` together with `png.rs` (for `inflate`).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// One item of an archive: a file with its bytes, or a folder (`data` = None). Names use '/' and folders end without
/// it.
pub struct Item {
    pub name: String,
    pub data: Option<Vec<u8>>,
}

/// What a list of an archive shows: name, folder or not, size.
pub struct Listed {
    pub name: String,
    pub dir: bool,
    pub size: u64,
}

// ---- CRC-32 (the one of ZIP, gzip and PNG: reflected, polynomial 0xEDB88320) ----

pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    !data.iter().fold(!0u32, |c, &b| table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8))
}

// ---- DEFLATE compressor ----

const LEN_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] =
    [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const WINDOW: usize = 32 * 1024;
const HASH_BITS: u32 = 15;
const CHAIN: usize = 48;

/// Bits written from the least significant end (RFC 1951 section 3.1.1).
struct BitOut {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl BitOut {
    fn put(&mut self, bits: u32, count: u32) {
        self.acc |= (bits as u64) << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// A Huffman code is sent from its most significant bit.
    fn code(&mut self, code: u32, len: u32) {
        let mut rev = 0;
        for i in 0..len {
            rev |= ((code >> i) & 1) << (len - 1 - i);
        }
        self.put(rev, len);
    }

    /// The fixed literal / length code (section 3.2.6).
    fn literal(&mut self, v: u32) {
        match v {
            0..=143 => self.code(0x30 + v, 8),
            144..=255 => self.code(0x190 + v - 144, 9),
            256..=279 => self.code(v - 256, 7),
            _ => self.code(0xC0 + v - 280, 8),
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

fn hash3(d: &[u8], i: usize) -> usize {
    let v = (d[i] as u32) << 16 | (d[i + 1] as u32) << 8 | d[i + 2] as u32;
    (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

/// Raw DEFLATE data of `data` (one final block with the fixed codes).
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut o = BitOut { out: Vec::with_capacity(data.len() / 2 + 64), acc: 0, n: 0 };
    o.put(1, 1); // BFINAL
    o.put(1, 2); // BTYPE = 01, fixed Huffman codes
    let n = data.len();
    let mut head = vec![-1i64; 1 << HASH_BITS];
    let mut prev = vec![-1i64; WINDOW];
    let insert = |head: &mut Vec<i64>, prev: &mut Vec<i64>, i: usize| {
        if i + 3 <= n {
            let h = hash3(data, i);
            prev[i % WINDOW] = head[h];
            head[h] = i as i64;
        }
    };
    let mut i = 0;
    while i < n {
        let (mut best, mut best_dist) = (0usize, 0usize);
        if i + 3 <= n {
            let mut cand = head[hash3(data, i)];
            let max = (n - i).min(258);
            for _ in 0..CHAIN {
                if cand < 0 || i - cand as usize > WINDOW {
                    break;
                }
                let c = cand as usize;
                let mut l = 0;
                while l < max && data[c + l] == data[i + l] {
                    l += 1;
                }
                if l > best {
                    best = l;
                    best_dist = i - c;
                    if l == max {
                        break;
                    }
                }
                let p = prev[c % WINDOW];
                if p >= cand {
                    break; // an older position was overwritten by a newer one: the chain ends
                }
                cand = p;
            }
        }
        if best >= 3 {
            let li = LEN_BASE.iter().rposition(|&b| b as usize <= best).unwrap_or(0);
            o.literal(257 + li as u32);
            o.put((best - LEN_BASE[li] as usize) as u32, LEN_EXTRA[li] as u32);
            let di = DIST_BASE.iter().rposition(|&b| b as usize <= best_dist).unwrap_or(0);
            o.code(di as u32, 5);
            o.put((best_dist - DIST_BASE[di] as usize) as u32, DIST_EXTRA[di] as u32);
            for k in i..i + best {
                insert(&mut head, &mut prev, k);
            }
            i += best;
        } else {
            o.literal(data[i] as u32);
            insert(&mut head, &mut prev, i);
            i += 1;
        }
    }
    o.literal(256);
    o.finish()
}

// ---- little helpers ----

fn le16(d: &[u8], at: usize) -> Result<usize, String> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or_else(|| String::from("arhiva taiata"))
}

fn le32(d: &[u8], at: usize) -> Result<usize, String> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or_else(|| String::from("arhiva taiata"))
}

fn push16(v: &mut Vec<u8>, x: usize) {
    v.extend_from_slice(&(x as u16).to_le_bytes());
}

fn push32(v: &mut Vec<u8>, x: usize) {
    v.extend_from_slice(&(x as u32).to_le_bytes());
}

/// A name from an archive made safe to unpack under a folder: '\' becomes '/', "." parts dropped; None for absolute
/// paths, drive letters and ".." (an archive must not write outside its folder). Characters FAT cannot hold become '_'.
pub fn safe_name(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let mut parts = Vec::new();
    for p in name.split('/') {
        match p {
            "" | "." => {}
            ".." => return None,
            _ => parts.push(p.chars().map(|c| if "<>:\"|?*".contains(c) || (c as u32) < 32 { '_' } else { c }).collect::<String>()),
        }
    }
    if parts.is_empty() { None } else { Some(parts.join("/")) }
}

// ---- ZIP ----

pub fn is_zip(d: &[u8]) -> bool {
    d.starts_with(b"PK\x03\x04") || d.starts_with(b"PK\x05\x06")
}

struct ZipEntry {
    name: String,
    method: usize,
    flags: usize,
    crc: u32,
    csize: usize,
    size: usize,
    offset: usize,
}

fn zip_entries(d: &[u8]) -> Result<Vec<ZipEntry>, String> {
    // The end of central directory record: within the last 64 KiB + 22 bytes (the comment may follow it).
    let from = d.len().saturating_sub(65_535 + 22);
    let end = (from..d.len().saturating_sub(21)).rev().find(|&i| d[i..].starts_with(b"PK\x05\x06")).ok_or_else(|| String::from("ZIP fara director central"))?;
    let count = le16(d, end + 10)?;
    let mut at = le32(d, end + 16)?;
    if count == 0xFFFF || at == 0xFFFF_FFFF {
        return Err(String::from("ZIP64 (arhiva peste 4 GiB): nu e suportat"));
    }
    let mut out = Vec::new();
    for _ in 0..count {
        if !d.get(at..).is_some_and(|s| s.starts_with(b"PK\x01\x02")) {
            return Err(String::from("ZIP stricat: director central"));
        }
        let (flags, method) = (le16(d, at + 8)?, le16(d, at + 10)?);
        let crc = le32(d, at + 16)? as u32;
        let (csize, size) = (le32(d, at + 20)?, le32(d, at + 24)?);
        let (nlen, xlen, clen) = (le16(d, at + 28)?, le16(d, at + 30)?, le16(d, at + 32)?);
        let offset = le32(d, at + 42)?;
        let raw = d.get(at + 46..at + 46 + nlen).ok_or_else(|| String::from("ZIP taiat"))?;
        // Bit 11: the name is UTF-8; otherwise code page 437, read as UTF-8 too (ASCII names are the same).
        let name = String::from_utf8_lossy(raw).into_owned();
        if csize == 0xFFFF_FFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF {
            return Err(String::from("ZIP64 (fisier peste 4 GiB): nu e suportat"));
        }
        out.push(ZipEntry { name, method, flags, crc, csize, size, offset });
        at += 46 + nlen + xlen + clen;
    }
    Ok(out)
}

fn zip_data(d: &[u8], e: &ZipEntry) -> Result<Vec<u8>, String> {
    if e.flags & 1 != 0 {
        return Err(format!("{}: criptat (parola): nu e suportat", e.name));
    }
    if !d.get(e.offset..).is_some_and(|s| s.starts_with(b"PK\x03\x04")) {
        return Err(format!("{}: antet local lipsa", e.name));
    }
    let start = e.offset + 30 + le16(d, e.offset + 26)? + le16(d, e.offset + 28)?;
    let raw = d.get(start..start + e.csize).ok_or_else(|| format!("{}: date taiate", e.name))?;
    let data = match e.method {
        0 => raw.to_vec(),
        8 => crate::png::inflate(raw, e.size).map_err(|m| format!("{}: {}", e.name, m))?,
        m => return Err(format!("{}: metoda de compresie {} nu e suportata (doar 0 si 8)", e.name, m)),
    };
    if data.len() != e.size || crc32(&data) != e.crc {
        return Err(format!("{}: suma de control gresita (arhiva stricata)", e.name));
    }
    Ok(data)
}

/// DOS time and date of now (ZIP's own format), or 1 Jan 1980 without a clock.
fn dos_now() -> (usize, usize) {
    match cyber_user::time() {
        Some(t) => (
            (t.hour as usize) << 11 | (t.minute as usize) << 5 | (t.second as usize) / 2,
            ((t.year as usize).saturating_sub(1980)) << 9 | (t.month as usize) << 5 | t.day as usize,
        ),
        None => (0, 1 << 5 | 1),
    }
}

pub fn zip_make(items: &[Item]) -> Result<Vec<u8>, String> {
    if items.len() >= 0xFFFF {
        return Err(String::from("prea multe intrari pentru ZIP (peste 65 534)"));
    }
    let (time, date) = dos_now();
    let mut out = Vec::new();
    let mut central = Vec::new();
    for it in items {
        let name = match it.data {
            Some(_) => it.name.clone(),
            None => format!("{}/", it.name),
        };
        let raw = it.data.as_deref().unwrap_or(&[]);
        if raw.len() >= 0xFFFF_FFFF || out.len() >= 0xFFFF_FFFF {
            return Err(String::from("arhiva ZIP ar trece de 4 GiB (ZIP64 nu e suportat)"));
        }
        let crc = crc32(raw);
        let packed = if raw.is_empty() { Vec::new() } else { deflate(raw) };
        let (method, body) = if !raw.is_empty() && packed.len() < raw.len() { (8, packed.as_slice()) } else { (0, raw) };
        let flags = if name.is_ascii() { 0 } else { 0x0800 };
        let offset = out.len();
        out.extend_from_slice(b"PK\x03\x04");
        push16(&mut out, 20);
        push16(&mut out, flags);
        push16(&mut out, method);
        push16(&mut out, time);
        push16(&mut out, date);
        push32(&mut out, crc as usize);
        push32(&mut out, body.len());
        push32(&mut out, raw.len());
        push16(&mut out, name.len());
        push16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(body);
        central.extend_from_slice(b"PK\x01\x02");
        push16(&mut central, 20);
        push16(&mut central, 20);
        push16(&mut central, flags);
        push16(&mut central, method);
        push16(&mut central, time);
        push16(&mut central, date);
        push32(&mut central, crc as usize);
        push32(&mut central, body.len());
        push32(&mut central, raw.len());
        push16(&mut central, name.len());
        push16(&mut central, 0);
        push16(&mut central, 0);
        push16(&mut central, 0);
        push16(&mut central, 0);
        push32(&mut central, if it.data.is_none() { 0x10 } else { 0 });
        push32(&mut central, offset);
        central.extend_from_slice(name.as_bytes());
    }
    let cd_offset = out.len();
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    push16(&mut out, 0);
    push16(&mut out, 0);
    push16(&mut out, items.len());
    push16(&mut out, items.len());
    push32(&mut out, central.len());
    push32(&mut out, cd_offset);
    push16(&mut out, 0);
    Ok(out)
}

// ---- TAR ----

fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

fn octal(b: &[u8]) -> Result<usize, String> {
    if b.first().is_some_and(|&c| c & 0x80 != 0) {
        return Err(String::from("TAR cu marimi binare (peste 8 GiB): nu e suportat"));
    }
    let s = cstr(b);
    let s = s.trim_matches(|c: char| c == ' ' || c == '\0');
    if s.is_empty() {
        return Ok(0);
    }
    usize::from_str_radix(s, 8).map_err(|_| String::from("TAR stricat: numar octal gresit"))
}

pub fn is_tar(d: &[u8]) -> bool {
    d.len() >= 512 && (d.get(257..262) == Some(b"ustar") || tar_checksum_ok(&d[..512]))
}

fn tar_checksum_ok(h: &[u8]) -> bool {
    let sum: usize = h.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { 32 } else { b as usize }).sum();
    octal(&h[148..156]).is_ok_and(|c| c == sum) && h.iter().any(|&b| b != 0)
}

/// The TAR's files and folders: (item, skipped kinds); links and devices are counted, not returned.
pub fn tar_read(d: &[u8], with_data: bool) -> Result<(Vec<(Listed, Option<Vec<u8>>)>, usize), String> {
    let mut out = Vec::new();
    let (mut pos, mut skipped) = (0usize, 0usize);
    let mut long_name: Option<String> = None;
    while pos + 512 <= d.len() {
        let h = &d[pos..pos + 512];
        if h.iter().all(|&b| b == 0) {
            break;
        }
        if !tar_checksum_ok(h) {
            return Err(format!("TAR stricat: antet gresit la octetul {}", pos));
        }
        let size = octal(&h[124..136])?;
        let body = pos + 512;
        let next = body + size.div_ceil(512) * 512;
        let content = d.get(body..body + size).ok_or_else(|| String::from("TAR taiat"))?;
        let mut name = cstr(&h[0..100]);
        if &h[257..262] == b"ustar" {
            let prefix = cstr(&h[345..500]);
            if !prefix.is_empty() {
                name = format!("{}/{}", prefix, name);
            }
        }
        if let Some(n) = long_name.take() {
            name = n;
        }
        match h[156] {
            b'L' => long_name = Some(cstr(content)),
            b'x' => {
                // pax records: "<length> <key>=<value>\n"; only `path` is used.
                let text = String::from_utf8_lossy(content);
                for rec in text.split('\n') {
                    if let Some((_, kv)) = rec.split_once(' ') {
                        if let Some(p) = kv.strip_prefix("path=") {
                            long_name = Some(String::from(p));
                        }
                    }
                }
            }
            b'g' => {}
            b'5' => out.push((Listed { name: String::from(name.trim_end_matches('/')), dir: true, size: 0 }, None)),
            b'0' | 0 | b'7' => out.push((Listed { name, dir: false, size: size as u64 }, with_data.then(|| content.to_vec()))),
            _ => skipped += 1,
        }
        pos = next;
    }
    Ok((out, skipped))
}

fn tar_header(name: &str, size: usize, kind: u8, mtime: usize) -> [u8; 512] {
    let mut h = [0u8; 512];
    let put = |h: &mut [u8; 512], at: usize, s: &[u8]| h[at..at + s.len()].copy_from_slice(s);
    let (mut prefix, mut short) = ("", name);
    if name.len() > 100 {
        // ustar: split at a '/' so the prefix fits 155 bytes and the rest 100.
        if let Some(i) = name.char_indices().filter(|&(i, c)| c == '/' && i <= 155 && name.len() - i - 1 <= 100).map(|(i, _)| i).last() {
            prefix = &name[..i];
            short = &name[i + 1..];
        } else {
            short = &name[..100]; // the GNU long name before this header holds the whole name
        }
    }
    put(&mut h, 0, short.as_bytes());
    put(&mut h, 100, if kind == b'5' { b"0000755\0" } else { b"0000644\0" });
    put(&mut h, 108, b"0000000\0");
    put(&mut h, 116, b"0000000\0");
    put(&mut h, 124, format!("{:011o}\0", size).as_bytes());
    put(&mut h, 136, format!("{:011o}\0", mtime).as_bytes());
    put(&mut h, 148, b"        ");
    h[156] = kind;
    put(&mut h, 257, b"ustar\0");
    put(&mut h, 263, b"00");
    put(&mut h, 265, b"cyber");
    put(&mut h, 297, b"cyber");
    put(&mut h, 345, prefix.as_bytes());
    let sum: usize = h.iter().map(|&b| b as usize).sum();
    put(&mut h, 148, format!("{:06o}\0 ", sum).as_bytes());
    h
}

/// Seconds since 1970 for the headers (from the computer's clock; 0 without one).
fn unix_now() -> usize {
    let Some(t) = cyber_user::time() else { return 0 };
    let (y, m, d) = (t.year as i64, t.month as i64, t.day as i64);
    // Days from 1970-01-01 to the date (the civil-from-days formula, proleptic Gregorian).
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    (days * 86_400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64).max(0) as usize
}

pub fn tar_make(items: &[Item]) -> Vec<u8> {
    let mtime = unix_now();
    let mut out = Vec::new();
    for it in items {
        let name = match it.data {
            Some(_) => it.name.clone(),
            None => format!("{}/", it.name),
        };
        let needs_long = name.len() > 100 && !name.char_indices().any(|(i, c)| c == '/' && i <= 155 && name.len() - i - 1 <= 100);
        if needs_long {
            let mut long = name.clone().into_bytes();
            long.push(0);
            out.extend_from_slice(&tar_header("././@LongLink", long.len(), b'L', 0));
            out.extend_from_slice(&long);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        let (kind, data) = match &it.data {
            Some(d) => (b'0', d.as_slice()),
            None => (b'5', &[][..]),
        };
        out.extend_from_slice(&tar_header(&name, data.len(), kind, mtime));
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0); // the two zero blocks at the end
    out
}

// ---- gzip ----

pub fn is_gzip(d: &[u8]) -> bool {
    d.starts_with(&[0x1F, 0x8B, 0x08])
}

pub fn gunzip(d: &[u8]) -> Result<Vec<u8>, String> {
    if !is_gzip(d) || d.len() < 18 {
        return Err(String::from("nu e gzip"));
    }
    let flags = d[3];
    let mut pos = 10;
    if flags & 4 != 0 {
        pos += 2 + le16(d, pos)?;
    }
    for bit in [8u8, 16] {
        if flags & bit != 0 {
            pos += d.get(pos..).and_then(|s| s.iter().position(|&c| c == 0)).ok_or_else(|| String::from("gzip taiat"))? + 1;
        }
    }
    if flags & 2 != 0 {
        pos += 2;
    }
    let (crc, size) = (le32(d, d.len() - 8)? as u32, le32(d, d.len() - 4)?);
    let body = d.get(pos..d.len() - 8).ok_or_else(|| String::from("gzip taiat"))?;
    let out = crate::png::inflate(body, size.max(1) * 2 + 1024 * 1024).map_err(String::from)?;
    if out.len() as u32 != size as u32 || crc32(&out) != crc {
        return Err(String::from("gzip: suma de control gresita"));
    }
    Ok(out)
}

pub fn gzip(d: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1F, 0x8B, 0x08, 0, 0, 0, 0, 0, 0, 3];
    out.extend_from_slice(&deflate(d));
    push32(&mut out, crc32(d) as usize);
    push32(&mut out, d.len());
    out
}

// ---- one view over the three ----

pub enum Kind {
    Zip,
    Tar,
    TarGz,
}

pub fn kind_of(d: &[u8]) -> Option<Kind> {
    if is_zip(d) {
        Some(Kind::Zip)
    } else if is_gzip(d) {
        Some(Kind::TarGz)
    } else if is_tar(d) {
        Some(Kind::Tar)
    } else {
        None
    }
}

/// Everything in the archive (with the bytes when `with_data`), and how many items were skipped (links, devices).
pub fn read(d: &[u8], with_data: bool) -> Result<(Vec<(Listed, Option<Vec<u8>>)>, usize), String> {
    match kind_of(d) {
        Some(Kind::Zip) => {
            let mut out = Vec::new();
            for e in zip_entries(d)? {
                let dir = e.name.ends_with('/');
                let data = if with_data && !dir { Some(zip_data(d, &e)?) } else { None };
                out.push((Listed { name: String::from(e.name.trim_end_matches('/')), dir, size: e.size as u64 }, data));
            }
            Ok((out, 0))
        }
        Some(Kind::TarGz) => {
            let tar = gunzip(d)?;
            tar_read(&tar, with_data)
        }
        Some(Kind::Tar) => tar_read(d, with_data),
        None => Err(String::from("nu e o arhiva ZIP, TAR sau TAR.GZ")),
    }
}
