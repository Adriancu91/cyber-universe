//! FLAC (P6-TUF-24 step 3), written from the public specification (RFC 9639): STREAMINFO, frames with fixed or variable
//! block size, the four subframe kinds (constant, verbatim, fixed predictors 0..4, LPC up to order 32), Rice residuals
//! with both parameter widths and escapes, wasted bits, the stereo decorrelations (left/side, side/right, mid/side), and
//! the header CRC-8 and frame CRC-16 checks. Samples come out exactly as encoded (`Pcm`, at the stream's bit depth).

use crate::wav::Pcm;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

struct Bits<'a> {
    d: &'a [u8],
    pos: usize, // in bits
}

impl<'a> Bits<'a> {
    fn bit(&mut self) -> Result<u32, String> {
        let byte = *self.d.get(self.pos >> 3).ok_or("fisierul FLAC se termina in mijlocul unui cadru")?;
        let b = byte >> (7 - (self.pos & 7)) & 1;
        self.pos += 1;
        Ok(b as u32)
    }
    /// `n` bits (n <= 64), first bit highest.
    fn read(&mut self, n: u32) -> Result<u64, String> {
        let mut v = 0u64;
        let mut n = n;
        // Whole bytes when aligned, bit by bit otherwise.
        while n > 0 {
            if self.pos & 7 == 0 && n >= 8 {
                let byte = *self.d.get(self.pos >> 3).ok_or("fisierul FLAC se termina in mijlocul unui cadru")?;
                v = v << 8 | byte as u64;
                self.pos += 8;
                n -= 8;
            } else {
                v = v << 1 | self.bit()? as u64;
                n -= 1;
            }
        }
        Ok(v)
    }
    fn signed(&mut self, n: u32) -> Result<i64, String> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.read(n)?;
        Ok(((v << (64 - n)) as i64) >> (64 - n))
    }
    /// Zeros before the next one.
    fn unary(&mut self) -> Result<u32, String> {
        let mut n = 0;
        loop {
            let byte_at = self.pos >> 3;
            // Fast path: a whole zero byte when aligned.
            if self.pos & 7 == 0 && self.d.get(byte_at) == Some(&0) {
                self.pos += 8;
                n += 8;
            } else if self.bit()? == 1 {
                return Ok(n);
            } else {
                n += 1;
            }
            if n > 1 << 20 {
                return Err(String::from("cod Rice prea lung: fisier stricat"));
            }
        }
    }
    fn align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }
}

fn crc8(d: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in d {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 { c << 1 ^ 0x07 } else { c << 1 };
        }
    }
    c
}

fn crc16(d: &[u8]) -> u16 {
    let mut c = 0u16;
    for &b in d {
        c ^= (b as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { c << 1 ^ 0x8005 } else { c << 1 };
        }
    }
    c
}

struct Info {
    rate: u32,
    channels: u16,
    bits: u16,
    total: u64,
}

fn residual(b: &mut Bits, block: usize, order: usize, out: &mut Vec<i64>) -> Result<(), String> {
    let (pbits, escape) = match b.read(2)? {
        0 => (4, 0xF),
        1 => (5, 0x1F),
        m => return Err(format!("metoda de rest {} necunoscuta", m)),
    };
    let porder = b.read(4)? as u32;
    let parts = 1usize << porder;
    if block % parts != 0 || block / parts < order && porder > 0 || block < order {
        return Err(String::from("impartirea restului nu se potriveste cu blocul"));
    }
    for p in 0..parts {
        let mut n = block / parts;
        if p == 0 {
            n -= order;
        }
        let k = b.read(pbits)? as u32;
        if k == escape {
            let raw = b.read(5)? as u32;
            for _ in 0..n {
                out.push(b.signed(raw)?);
            }
        } else {
            for _ in 0..n {
                let q = b.unary()? as u64;
                let v = q << k | b.read(k)?;
                out.push((v >> 1) as i64 ^ -((v & 1) as i64));
            }
        }
    }
    Ok(())
}

fn subframe(b: &mut Bits, block: usize, bps: u32) -> Result<Vec<i64>, String> {
    if b.bit()? != 0 {
        return Err(String::from("subcadru stricat (bitul de umplutura nu e 0)"));
    }
    let kind = b.read(6)? as u32;
    let mut wasted = 0;
    if b.bit()? == 1 {
        wasted = b.unary()? + 1;
    }
    if wasted >= bps {
        return Err(String::from("subcadru cu prea multi biti pierduti"));
    }
    let bps = bps - wasted;
    let mut s: Vec<i64> = Vec::with_capacity(block);
    match kind {
        0 => {
            let v = b.signed(bps)?;
            s.resize(block, v);
        }
        1 => {
            for _ in 0..block {
                s.push(b.signed(bps)?);
            }
        }
        8..=12 => {
            let order = (kind - 8) as usize;
            if order > block {
                return Err(String::from("ordinul predictorului e mai mare decat blocul"));
            }
            for _ in 0..order {
                s.push(b.signed(bps)?);
            }
            let mut res = Vec::with_capacity(block);
            residual(b, block, order, &mut res)?;
            for r in res {
                let i = s.len();
                let p = match order {
                    0 => 0,
                    1 => s[i - 1],
                    2 => 2 * s[i - 1] - s[i - 2],
                    3 => 3 * s[i - 1] - 3 * s[i - 2] + s[i - 3],
                    _ => 4 * s[i - 1] - 6 * s[i - 2] + 4 * s[i - 3] - s[i - 4],
                };
                s.push(p + r);
            }
        }
        32..=63 => {
            let order = (kind - 31) as usize;
            if order > block {
                return Err(String::from("ordinul LPC e mai mare decat blocul"));
            }
            for _ in 0..order {
                s.push(b.signed(bps)?);
            }
            let precision = b.read(4)? as u32 + 1;
            if precision == 16 {
                return Err(String::from("precizie LPC nevalida"));
            }
            let shift = b.signed(5)?;
            if shift < 0 {
                return Err(String::from("deplasare LPC negativa"));
            }
            let mut coefs = Vec::with_capacity(order);
            for _ in 0..order {
                coefs.push(b.signed(precision)?);
            }
            let mut res = Vec::with_capacity(block);
            residual(b, block, order, &mut res)?;
            for r in res {
                let i = s.len();
                let mut acc: i128 = 0;
                for (j, &c) in coefs.iter().enumerate() {
                    acc += c as i128 * s[i - 1 - j] as i128;
                }
                s.push((acc >> shift) as i64 + r);
            }
        }
        k => return Err(format!("subcadru de tipul {} necunoscut", k)),
    }
    if wasted > 0 {
        for v in s.iter_mut() {
            *v <<= wasted;
        }
    }
    Ok(s)
}

/// Decodes one frame at `at`; appends its interleaved samples; returns where the next frame starts.
fn frame(d: &[u8], at: usize, info: &Info, out: &mut Vec<i32>) -> Result<usize, String> {
    let mut b = Bits { d, pos: at * 8 };
    if b.read(14)? != 0x3FFE {
        return Err(format!("cadru fara semnul de inceput la octetul {}", at));
    }
    b.read(1)?;
    let _variable = b.read(1)?;
    let bs_code = b.read(4)?;
    let rate_code = b.read(4)?;
    let chan = b.read(4)? as u32;
    let size_code = b.read(3)?;
    b.read(1)?;
    // The frame or sample number, coded like UTF-8 (only skipped).
    let first = b.read(8)? as u8;
    let extra = first.leading_ones();
    if extra == 1 || extra > 7 {
        return Err(String::from("numarul cadrului e stricat"));
    }
    for _ in 1..extra.max(1) {
        if b.read(8)? & 0xC0 != 0x80 {
            return Err(String::from("numarul cadrului e stricat"));
        }
    }
    let block = match bs_code {
        1 => 192,
        2..=5 => 576 << (bs_code - 2),
        6 => b.read(8)? as usize + 1,
        7 => b.read(16)? as usize + 1,
        8..=15 => 256 << (bs_code - 8),
        _ => return Err(String::from("marimea blocului e rezervata")),
    };
    match rate_code {
        12 => {
            b.read(8)?;
        }
        13 | 14 => {
            b.read(16)?;
        }
        15 => return Err(String::from("frecventa cadrului e nevalida")),
        _ => {}
    }
    let bps = match size_code {
        0 => info.bits as u32,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        7 => 32,
        _ => return Err(String::from("marimea esantionului e rezervata")),
    };
    let head_end = b.pos / 8;
    let crc = b.read(8)? as u8;
    if crc8(&d[at..head_end]) != crc {
        return Err(format!("antetul cadrului de la octetul {} e stricat (CRC-8)", at));
    }
    let channels = match chan {
        0..=7 => chan as usize + 1,
        8..=10 => 2,
        _ => return Err(String::from("asezarea canalelor e rezervata")),
    };
    if channels != info.channels as usize {
        return Err(String::from("cadrul are alt numar de canale decat fisierul"));
    }
    let mut chs: Vec<Vec<i64>> = Vec::with_capacity(channels);
    for c in 0..channels {
        // The side channel has one bit more.
        let extra = match (chan, c) {
            (8, 1) | (9, 0) | (10, 1) => 1,
            _ => 0,
        };
        chs.push(subframe(&mut b, block, bps + extra)?);
    }
    b.align();
    let end = b.pos / 8;
    let crc = b.read(16)? as u16;
    if crc16(&d[at..end]) != crc {
        return Err(format!("cadrul de la octetul {} e stricat (CRC-16)", at));
    }
    match chan {
        8 => {
            for i in 0..block {
                chs[1][i] = chs[0][i] - chs[1][i];
            }
        }
        9 => {
            for i in 0..block {
                chs[0][i] += chs[1][i];
            }
        }
        10 => {
            for i in 0..block {
                let side = chs[1][i];
                let mid = chs[0][i] << 1 | (side & 1);
                chs[0][i] = (mid + side) >> 1;
                chs[1][i] = (mid - side) >> 1;
            }
        }
        _ => {}
    }
    for i in 0..block {
        for ch in &chs {
            out.push(ch[i] as i32);
        }
    }
    Ok(b.pos / 8)
}

/// Reads a whole FLAC file.
pub fn parse(d: &[u8]) -> Result<Pcm, String> {
    // An ID3v2 tag in front is allowed.
    let mut at = 0;
    if d.len() > 10 && &d[0..3] == b"ID3" {
        at = 10 + ((d[6] as usize & 0x7F) << 21 | (d[7] as usize & 0x7F) << 14 | (d[8] as usize & 0x7F) << 7 | d[9] as usize & 0x7F);
    }
    if d.get(at..at + 4) != Some(b"fLaC") {
        return Err(String::from("nu e un fisier FLAC (lipseste fLaC)"));
    }
    at += 4;
    let mut info = None;
    loop {
        let h = d.get(at..at + 4).ok_or("metadatele FLAC se termina brusc")?;
        let (last, kind, len) = (h[0] & 0x80 != 0, h[0] & 0x7F, (h[1] as usize) << 16 | (h[2] as usize) << 8 | h[3] as usize);
        let body = d.get(at + 4..at + 4 + len).ok_or("metadatele FLAC se termina brusc")?;
        if kind == 0 && len >= 34 {
            let mut b = Bits { d: body, pos: 0 };
            b.read(16 + 16 + 24 + 24)?;
            let rate = b.read(20)? as u32;
            let channels = b.read(3)? as u16 + 1;
            let bits = b.read(5)? as u16 + 1;
            let total = b.read(36)?;
            info = Some(Info { rate, channels, bits, total });
        }
        at += 4 + len;
        if last {
            break;
        }
    }
    let info = info.ok_or("fisierul FLAC nu are STREAMINFO")?;
    if info.rate == 0 || info.bits < 4 {
        return Err(format!("FLAC cu {} Hz si {} biti: nu are sens", info.rate, info.bits));
    }
    let mut samples = Vec::with_capacity((info.total as usize).min(1 << 28) * info.channels as usize);
    while at + 2 <= d.len() && d[at] == 0xFF && d[at + 1] & 0xFE == 0xF8 {
        at = frame(d, at, &info, &mut samples)?;
    }
    if info.total > 0 && samples.len() as u64 != info.total * info.channels as u64 {
        return Err(format!(
            "fisierul FLAC are {} cadre de sunet, STREAMINFO spune {}",
            samples.len() / info.channels as usize,
            info.total
        ));
    }
    Ok(Pcm { rate: info.rate, channels: info.channels, bits: info.bits, kind: format!("FLAC {} biti", info.bits), samples })
}
