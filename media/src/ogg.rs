//! Ogg, written from RFC 3533: pages ("OggS", the segment table, the CRC-32 of each page), packets laced across
//! segments and pages, several logical streams by their serial number. A page whose CRC is wrong is left out, and
//! the next "OggS" is looked for.

use alloc::vec::Vec;

const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u32) << 24;
        let mut k = 0;
        while k < 8 {
            c = if c & 0x8000_0000 != 0 { c << 1 ^ 0x04C1_1DB7 } else { c << 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
static CRC: [u32; 256] = crc_table();

/// The CRC-32 of a page (polynomial 0x04C11DB7, starting at zero, nothing reflected).
pub fn crc(b: &[u8]) -> u32 {
    b.iter().fold(0, |c, &x| c << 8 ^ CRC[((c >> 24) as u8 ^ x) as usize])
}

/// One packet of a logical stream.
#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    pub data: Vec<u8>,
    /// The granule position of the page this packet ends on, when it is the last packet ending there.
    pub granule: Option<i64>,
    /// The stream ends with this page.
    pub last: bool,
}

pub fn is_ogg(b: &[u8]) -> bool {
    b.starts_with(b"OggS")
}

struct Page<'a> {
    flags: u8,
    granule: i64,
    serial: u32,
    lacing: &'a [u8],
    body: &'a [u8],
    len: usize,
}

fn page(b: &[u8]) -> Option<Page<'_>> {
    if b.get(..4)? != b"OggS" || *b.get(4)? != 0 {
        return None;
    }
    let n = *b.get(26)? as usize;
    let lacing = b.get(27..27 + n)?;
    let size: usize = lacing.iter().map(|&x| x as usize).sum();
    let len = 27 + n + size;
    let whole = b.get(..len)?;
    let want = u32::from_le_bytes(whole[22..26].try_into().ok()?);
    let mut copy = whole.to_vec();
    copy[22..26].fill(0);
    if crc(&copy) != want {
        return None;
    }
    Some(Page {
        flags: whole[5],
        granule: i64::from_le_bytes(whole[6..14].try_into().ok()?),
        serial: u32::from_le_bytes(whole[14..18].try_into().ok()?),
        lacing,
        body: &whole[27 + n..],
        len,
    })
}

/// The packets of the first logical stream whose first packet `wanted` says yes to. At most `most` bytes of
/// packets are kept.
pub fn stream(b: &[u8], wanted: impl Fn(&[u8]) -> bool, most: usize) -> Option<Vec<Packet>> {
    let mut at = 0;
    let mut serial = None;
    let mut out: Vec<Packet> = Vec::new();
    let mut part: Vec<u8> = Vec::new();
    let mut kept = 0usize;
    while at < b.len() {
        let Some(p) = page(&b[at..]) else {
            at += 1;
            match b.get(at..).and_then(|r| r.windows(4).position(|w| w == b"OggS")) {
                Some(k) => at += k,
                None => break,
            }
            continue;
        };
        at += p.len;
        let Some(s) = serial else {
            // The stream is known by its first packet, alone on its first page ("beginning of stream").
            if p.flags & 2 != 0 {
                let first = p.lacing.iter().position(|&x| x < 255).map(|k| p.lacing[..=k].iter().map(|&x| x as usize).sum::<usize>());
                if first.is_some_and(|n| wanted(&p.body[..n])) {
                    serial = Some(p.serial);
                    // Read this page again as a page of the stream.
                    at -= p.len;
                }
            }
            continue;
        };
        if p.serial != s {
            continue;
        }
        let mut from = 0;
        let mut ended = false;
        for &l in p.lacing {
            let to = from + l as usize;
            if kept + (to - from) > most {
                return Some(out);
            }
            kept += to - from;
            part.extend_from_slice(&p.body[from..to]);
            from = to;
            if l < 255 {
                ended = true;
                out.push(Packet { data: core::mem::take(&mut part), granule: None, last: false });
            }
        }
        if ended {
            if let Some(last) = out.last_mut() {
                last.granule = Some(p.granule);
                last.last = p.flags & 4 != 0;
            }
        }
        if p.flags & 4 != 0 {
            break;
        }
    }
    serial.map(|_| out)
}
