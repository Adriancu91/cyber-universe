//! Decompression for the test runner (RFC 1950, 1951, 1952): gzip and deflate answers.

use std::collections::HashMap;

struct Bits<'a> {
    b: &'a [u8],
    at: usize,
    hold: u32,
    n: u32,
}

impl Bits<'_> {
    fn bits(&mut self, n: u32) -> Option<u32> {
        while self.n < n {
            self.hold |= (*self.b.get(self.at)? as u32) << self.n;
            self.at += 1;
            self.n += 8;
        }
        let v = self.hold & ((1u32 << n) - 1);
        self.hold >>= n;
        self.n -= n;
        Some(v)
    }
}

/// The codes of an alphabet, made from their lengths as RFC 1951 3.2.2 says: (length, code) → symbol.
struct Code(HashMap<(u32, u32), u16>);

impl Code {
    fn new(lengths: &[u8]) -> Code {
        let mut codes = HashMap::new();
        let mut next = 0u32;
        for l in 1..=15u8 {
            next <<= 1;
            for (s, _) in lengths.iter().enumerate().filter(|x| *x.1 == l) {
                codes.insert((l as u32, next), s as u16);
                next += 1;
            }
        }
        Code(codes)
    }
    fn read(&self, b: &mut Bits) -> Option<u16> {
        let mut code = 0;
        for l in 1..=15 {
            code = code << 1 | b.bits(1)?;
            if let Some(s) = self.0.get(&(l, code)) {
                return Some(*s);
            }
        }
        None
    }
}

fn inflate(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    const LEN: [(u16, u32); 29] = [
        (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5),
        (163, 5), (195, 5), (227, 5), (258, 0),
    ];
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut b = Bits { b: data, at: 0, hold: 0, n: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = b.bits(1)?;
        let (lit, dist) = match b.bits(2)? {
            0 => {
                (b.hold, b.n) = (0, 0);
                let len = u16::from_le_bytes([*data.get(b.at)?, *data.get(b.at + 1)?]) as usize;
                out.extend(data.get(b.at + 4..b.at + 4 + len)?);
                b.at += 4 + len;
                if last == 1 {
                    break;
                }
                continue;
            }
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                (Code::new(&l), Code::new(&[5; 30]))
            }
            2 => {
                let (nl, nd, nc) = (b.bits(5)? as usize + 257, b.bits(5)? as usize + 1, b.bits(4)? as usize + 4);
                let mut c = [0u8; 19];
                for o in &ORDER[..nc] {
                    c[*o] = b.bits(3)? as u8;
                }
                let c = Code::new(&c);
                let mut l: Vec<u8> = Vec::new();
                while l.len() < nl + nd {
                    let (v, n) = match c.read(&mut b)? {
                        16 => (*l.last()?, 3 + b.bits(2)?),
                        17 => (0, 3 + b.bits(3)?),
                        18 => (0, 11 + b.bits(7)?),
                        s => (s as u8, 1),
                    };
                    l.extend(std::iter::repeat_n(v, n as usize));
                }
                (Code::new(&l[..nl]), Code::new(&l[nl..nl + nd]))
            }
            _ => return None,
        };
        loop {
            let s = lit.read(&mut b)? as usize;
            if s < 256 {
                out.push(s as u8);
                continue;
            }
            if s == 256 {
                break;
            }
            let (base, extra) = *LEN.get(s - 257)?;
            let n = base as usize + b.bits(extra)? as usize;
            let d = dist.read(&mut b)? as u32;
            let back = if d < 4 { d + 1 } else { ((2 + (d & 1)) << (d / 2 - 1)) + 1 + b.bits(d / 2 - 1)? } as usize;
            let from = out.len().checked_sub(back)?;
            for i in from..from + n {
                out.push(out[i]);
            }
        }
        if last == 1 {
            break;
        }
    }
    Some((out, b.at))
}

pub fn unpack(kind: &str, data: &[u8]) -> Option<Vec<u8>> {
    if kind == "br" {
        let mut u = cyber_pagina::brotli::Unbrotli::new();
        let (mut out, mut good) = u.add(data);
        while good && u.more && out.len() < 64 << 20 {
            let (more, g) = u.add(&[]);
            out.extend(more);
            good = g;
        }
        return Some(out).filter(|_| good && u.ended());
    }
    if kind == "zstd" {
        let mut u = cyber_pagina::zstd::Unzstd::new();
        let (mut out, mut good) = u.add(data);
        while good && u.more && out.len() < 64 << 20 {
            let (more, g) = u.add(&[]);
            out.extend(more);
            good = g;
        }
        return Some(out).filter(|_| good && u.ended());
    }
    if kind == "deflate" {
        let zlib = data.len() > 2 && data[0] & 15 == 8 && u16::from_be_bytes([data[0], data[1]]) % 31 == 0;
        return inflate(if zlib { &data[2..] } else { data }).map(|x| x.0);
    }
    if data.get(..3)? != [0x1f, 0x8b, 8] {
        return None;
    }
    let flags = *data.get(3)?;
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]) as usize;
    }
    for f in [8, 16] {
        if flags & f != 0 {
            at += data.get(at..)?.iter().position(|b| *b == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    inflate(data.get(at..)?).map(|x| x.0)
}
