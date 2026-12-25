//! Bucățile de Python de care au nevoie programele `construieste.py`: clasele `\s`, `\d`, `\w` ale modulului `re`
//! (pe tabelele Unicode 15.0 din `clase.rs`), `str.strip()` / `rstrip()`, `repr(str)` și tăierea `s[a:b]` pe caractere.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use crate::clase::{CIFRE, CUVANT, NEPRINTABILE, SPATII};

fn in_tabel(t: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    t.binary_search_by(|&(a, b)| {
        if b < c {
            core::cmp::Ordering::Less
        } else if a > c {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    })
    .is_ok()
}

/// `\s` (= `str.isspace()`).
pub fn spatiu(c: char) -> bool {
    if c.is_ascii() {
        matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\x1f')
    } else {
        in_tabel(SPATII, c)
    }
}

/// `\d` (cifrele zecimale Unicode).
pub fn cifra(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_digit()
    } else {
        in_tabel(CIFRE, c)
    }
}

/// `\w`.
pub fn cuvant(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric() || c == '_'
    } else {
        in_tabel(CUVANT, c)
    }
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(spatiu)
}

pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(spatiu)
}

/// `repr(s)`.
pub fn repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut r = String::new();
    r.push(q);
    for c in s.chars() {
        match c {
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"),
            '\t' => r.push_str("\\t"),
            c if c == q => {
                r.push('\\');
                r.push(c);
            }
            c if (c.is_ascii() && !(' '..='~').contains(&c)) || (!c.is_ascii() && in_tabel(NEPRINTABILE, c)) => {
                let n = c as u32;
                let _ = if n < 0x100 {
                    write!(r, "\\x{:02x}", n)
                } else if n < 0x10000 {
                    write!(r, "\\u{:04x}", n)
                } else {
                    write!(r, "\\U{:08x}", n)
                };
            }
            c => r.push(c),
        }
    }
    r.push(q);
    r
}

/// Capetele lui `s[a:b]` (indici Python, pot fi negativi) pentru o lungime `n`, ca `slice.indices`.
pub fn capete(a: Option<i64>, b: Option<i64>, n: usize) -> (usize, usize) {
    let n = n as i64;
    let norm = |x: i64| -> i64 {
        if x < 0 {
            core::cmp::max(x + n, 0)
        } else {
            core::cmp::min(x, n)
        }
    };
    let a = a.map(norm).unwrap_or(0);
    let b = b.map(norm).unwrap_or(n);
    (a as usize, core::cmp::max(a, b) as usize)
}

/// Un text ca listă de caractere, cu locul fiecăruia în octeți (tăierile Python sunt pe caractere).
pub struct Car<'a> {
    pub s: &'a str,
    /// `o[i]` = octetul la care începe caracterul i; `o[n]` = lungimea.
    pub o: Vec<usize>,
}

impl<'a> Car<'a> {
    pub fn nou(s: &'a str) -> Car<'a> {
        let mut o: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
        o.push(s.len());
        Car { s, o }
    }
    pub fn n(&self) -> usize {
        self.o.len() - 1
    }
    /// `s[a:b]` pe indici deja normalizați.
    pub fn felie(&self, a: usize, b: usize) -> &'a str {
        &self.s[self.o[a]..self.o[b]]
    }
    pub fn c(&self, i: usize) -> char {
        self.s[self.o[i]..].chars().next().unwrap()
    }
}
