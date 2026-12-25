//! Clasele de caractere ale lui Python (`re` pe `str`, `str.isspace`) și pașii 1–2 din `norm`, din tabelele generate.

use crate::tabele::{CIFRE, LITERE, NORM_EXCEPTII, SPATII, ZEROURI};
use alloc::vec::Vec;

/// Jetoanele lui `norm`: un octet < 0x80 e chiar caracterul ASCII; un caracter ne-ASCII devine clasa lui.
pub const J_CIFRA: u8 = 0x80;
pub const J_SPATIU: u8 = 0x81;
pub const J_LITERA: u8 = 0x82;
pub const J_ALT: u8 = 0x83;

fn in_intervale(t: &[(u32, u32)], c: u32) -> bool {
    // căutare binară după capătul de jos
    let mut lo = 0usize;
    let mut hi = t.len();
    while lo < hi {
        let m = (lo + hi) / 2;
        if t[m].1 < c {
            lo = m + 1;
        } else {
            hi = m;
        }
    }
    lo < t.len() && t[lo].0 <= c && c <= t[lo].1
}

/// `\s` / `str.isspace()` din Python (ASCII: `\t \n \v \f \r`, `\x1c`–`\x1f`, spațiul).
pub fn e_spatiu(c: char) -> bool {
    let u = c as u32;
    if u < 128 {
        matches!(u, 9..=13 | 28..=32)
    } else {
        in_intervale(SPATII, u)
    }
}

/// Valoarea unei cifre zecimale Unicode (`\d`), dacă e cifră.
pub fn cifra(c: char) -> Option<u32> {
    let u = c as u32;
    if c.is_ascii_digit() {
        return Some(u - '0' as u32);
    }
    if u < 128 || !in_intervale(CIFRE, u) {
        return None;
    }
    // cel mai mare zero ≤ u
    let i = ZEROURI.partition_point(|&z| z <= u);
    let z = ZEROURI[i - 1];
    Some(u - z)
}

/// `\w` din Python (litere, cifre, `_`, Unicode).
pub fn e_cuvant(c: char) -> bool {
    let u = c as u32;
    if u < 128 {
        c.is_ascii_alphanumeric() || c == '_'
    } else {
        in_intervale(CIFRE, u) || in_intervale(LITERE, u)
    }
}

/// Clasa unui caracter ne-ASCII, ca jeton.
pub fn clasa(c: char) -> u8 {
    let u = c as u32;
    if in_intervale(CIFRE, u) {
        J_CIFRA
    } else if in_intervale(SPATII, u) {
        J_SPATIU
    } else if in_intervale(LITERE, u) {
        J_LITERA
    } else {
        J_ALT
    }
}

/// Pașii 1–2 din `norm` pe un caracter: `lower()`, NFKD, fără semne combinante, ca jetoane.
pub fn jetoane_norm(c: char, iesire: &mut Vec<u8>) {
    let u = c as u32;
    if (0xAC00..=0xD7A3).contains(&u) {
        // silabele Hangul se descompun algoritmic în 2 sau 3 litere (jamo)
        let n = if (u - 0xAC00) % 28 != 0 { 3 } else { 2 };
        for _ in 0..n {
            iesire.push(J_LITERA);
        }
        return;
    }
    if let Ok(i) = NORM_EXCEPTII.binary_search_by_key(&u, |e| e.0) {
        iesire.extend_from_slice(NORM_EXCEPTII[i].1);
    } else if u < 128 {
        iesire.push(u as u8);
    } else {
        iesire.push(clasa(c));
    }
}

/// Pe jetoane: `\d`, `\s`, `\w`.
pub fn j_cifra(b: u8) -> bool {
    b.is_ascii_digit() || b == J_CIFRA
}
pub fn j_spatiu(b: u8) -> bool {
    matches!(b, 9..=13 | 28..=32) || b == J_SPATIU
}
pub fn j_cuvant(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == J_CIFRA || b == J_LITERA
}
