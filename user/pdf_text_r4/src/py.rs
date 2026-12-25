//! Bucățile din Python de care are nevoie `pdftext.py`: `float()` / `int()` pe texte, `round(x, 1)`, `str.isspace()`,
//! `str.strip()`, decodarea cp1252 cu înlocuire. Scrise de noi după documentația Python 3.12 și măsurate (vectorii).

use alloc::string::String;
use alloc::vec::Vec;

use crate::tabele::{CP1252, SPATII};

pub fn isspace(c: char) -> bool {
    SPATII.binary_search(&(c as u32)).is_ok()
}

/// `str.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(isspace)
}

/// `bytes([c]).decode("cp1252", errors="replace")`.
pub fn cp1252(c: u8) -> char {
    if (0x80..0xa0).contains(&c) {
        CP1252[(c - 0x80) as usize]
    } else {
        c as char
    }
}

/// Cifrele unui număr Python (`digitpart`: cifre cu câte un `_` între ele); `None` dacă nu e așa.
fn cifre(s: &[u8]) -> Option<Vec<u8>> {
    if s.is_empty() || s[0] == b'_' || *s.last().unwrap() == b'_' {
        return None;
    }
    let mut o = Vec::new();
    let mut sub = false;
    for &c in s {
        if c == b'_' {
            if sub {
                return None;
            }
            sub = true;
        } else if c.is_ascii_digit() {
            o.push(c);
            sub = false;
        } else {
            return None;
        }
    }
    Some(o)
}

/// `int(text)` în baza 10 (după ce s-au scos spațiile de la capete): semn, cifre cu `_`; `None` = `ValueError`
/// (sau prea mare pentru 128 de biți: atunci `Some(Err(()))`).
pub fn int_text(s: &[u8]) -> Option<Result<i128, ()>> {
    let (neg, rest) = match s.first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let c = cifre(rest)?;
    let mut v: i128 = 0;
    for d in c {
        v = match v.checked_mul(10).and_then(|x| x.checked_add((d - b'0') as i128)) {
            Some(x) => x,
            None => return Some(Err(())),
        };
    }
    Some(Ok(if neg { -v } else { v }))
}

/// `float(text)` (după ce s-au scos spațiile de la capete): `[semn] (zecimal | inf | infinity | nan)`, cu `_` între cifre;
/// `None` = `ValueError`.
pub fn float_text(s: &[u8]) -> Option<f64> {
    let (neg, rest) = match s.first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let mic: Vec<u8> = rest.iter().map(|c| c.to_ascii_lowercase()).collect();
    let v = if mic == b"inf" || mic == b"infinity" {
        f64::INFINITY
    } else if mic == b"nan" {
        f64::NAN
    } else {
        let (mant, exp) = match rest.iter().position(|&c| c == b'e' || c == b'E') {
            Some(i) => (&rest[..i], Some(&rest[i + 1..])),
            None => (rest, None),
        };
        let (int, frac) = match mant.iter().position(|&c| c == b'.') {
            Some(i) => (&mant[..i], Some(&mant[i + 1..])),
            None => (mant, None),
        };
        let ci = if int.is_empty() { Vec::new() } else { cifre(int)? };
        let cf = match frac {
            Some(f) if !f.is_empty() => cifre(f)?,
            _ => Vec::new(),
        };
        if ci.is_empty() && cf.is_empty() {
            return None;
        }
        let mut t = String::new();
        t.push_str(core::str::from_utf8(&ci).ok()?);
        if t.is_empty() {
            t.push('0');
        }
        t.push('.');
        t.push_str(core::str::from_utf8(&cf).ok()?);
        t.push('0');
        if let Some(e) = exp {
            let (en, er) = match e.first() {
                Some(b'-') => (true, &e[1..]),
                Some(b'+') => (false, &e[1..]),
                _ => (false, e),
            };
            let ce = cifre(er)?;
            t.push('e');
            if en {
                t.push('-');
            }
            t.push_str(core::str::from_utf8(&ce).ok()?);
        }
        t.parse::<f64>().ok()?
    };
    Some(if neg { -v } else { v })
}

/// `round(x, 1)` din Python: rotunjirea corectă a valorii exacte a lui x la o zecimală, jumătatea la par.
pub fn round1(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let biti = x.to_bits();
    let neg = biti >> 63 == 1;
    let e = ((biti >> 52) & 0x7ff) as i32;
    let f = biti & ((1u64 << 52) - 1);
    let (m, e) = if e == 0 { (f, -1074) } else { (f | (1u64 << 52), e - 1075) };
    // x = m · 2^e; vrem round(m · 10 · 2^e) cu jumătatea la par
    if e >= 0 {
        return x; // un întreg (cel puțin 2^52): are deja o zecimală exactă
    }
    let m10 = (m as u128) * 10;
    let sh = (-e) as u32;
    let q: u128 = if sh >= 120 { 0 } else { m10 >> sh };
    let rest: u128 = if sh >= 120 { m10 } else { m10 - (q << sh) };
    let jum_dublu = if sh >= 120 { u128::MAX } else { 1u128 << sh }; // 2 · rest comparat cu 2^sh
    let r2 = rest.saturating_mul(2);
    let q = if r2 > jum_dublu || (r2 == jum_dublu && q & 1 == 1) { q + 1 } else { q };
    if q >= (1u128 << 53) {
        return x;
    }
    let v = (q as f64) / 10.0;
    if neg { -v } else { v }
}
