//! Operațiile pe text ale lui Python 3.12 (Unicode 15.0) de care are nevoie curățarea lui Kronos, scrise de noi după
//! standardul Unicode (UAX #15 pentru forma compusă NFC; regula sigmei finale din Unicode §3.13), cu datele scoase din
//! Python (`unicode_nfc.rs`, `unicode_clase.rs`):
//! [`nfc`] = `unicodedata.normalize("NFC", s)`, [`mici`] = `s.lower()`, [`e_litera`] = `c.isalpha()`,
//! [`e_spatiu`] = `c.isspace()`, [`strip`] = `s.strip()`, [`cuvinte`] = `s.split()`.

use alloc::string::String;
use alloc::vec::Vec;

use crate::unicode_clase::SPATIU;
use crate::unicode_nfc::{CASED, CCC, COMPUNE, DESC_BAZIN, DESC_IDX, IGNORABILE, LITERE, MICI};

fn in_intervale(t: &[(u32, u32)], c: u32) -> bool {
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

/// `c.isalpha()` din Python.
pub fn e_litera(c: char) -> bool {
    in_intervale(&LITERE, c as u32)
}

/// `c.isspace()` din Python.
pub fn e_spatiu(c: char) -> bool {
    in_intervale(&SPATIU, c as u32)
}

/// `s.strip()` din Python (fără argument).
pub fn strip(s: &str) -> &str {
    s.trim_matches(e_spatiu)
}

/// `s.split()` din Python (fără argument): bucățile dintre spații, fără cele goale.
pub fn cuvinte(s: &str) -> impl Iterator<Item = &str> {
    s.split(e_spatiu).filter(|x| !x.is_empty())
}

fn ccc(c: u32) -> u8 {
    if c < 0x300 {
        return 0;
    }
    match CCC.binary_search_by_key(&c, |&(x, _)| x) {
        Ok(i) => CCC[i].1,
        Err(_) => 0,
    }
}

const S_BAZA: u32 = 0xAC00;
const L_BAZA: u32 = 0x1100;
const V_BAZA: u32 = 0x1161;
const T_BAZA: u32 = 0x11A7;
const L_NR: u32 = 19;
const V_NR: u32 = 21;
const T_NR: u32 = 28;
const N_NR: u32 = V_NR * T_NR;
const S_NR: u32 = L_NR * N_NR;

fn descompune(c: u32, out: &mut Vec<u32>) {
    if (S_BAZA..S_BAZA + S_NR).contains(&c) {
        let i = c - S_BAZA;
        out.push(L_BAZA + i / N_NR);
        out.push(V_BAZA + (i % N_NR) / T_NR);
        if i % T_NR != 0 {
            out.push(T_BAZA + i % T_NR);
        }
        return;
    }
    if c >= 0xC0 {
        if let Ok(i) = DESC_IDX.binary_search_by_key(&c, |&(x, _, _)| x) {
            let (_, start, n) = DESC_IDX[i];
            out.extend_from_slice(&DESC_BAZIN[start as usize..start as usize + n as usize]);
            return;
        }
    }
    out.push(c);
}

fn compune(a: u32, b: u32) -> Option<u32> {
    if (L_BAZA..L_BAZA + L_NR).contains(&a) && (V_BAZA..V_BAZA + V_NR).contains(&b) {
        return Some(S_BAZA + ((a - L_BAZA) * V_NR + (b - V_BAZA)) * T_NR);
    }
    if (S_BAZA..S_BAZA + S_NR).contains(&a) && (a - S_BAZA) % T_NR == 0 && (T_BAZA + 1..T_BAZA + T_NR).contains(&b) {
        return Some(a + (b - T_BAZA));
    }
    COMPUNE.binary_search_by(|&(x, y, _)| (x, y).cmp(&(a, b))).ok().map(|i| COMPUNE[i].2)
}

/// `unicodedata.normalize("NFC", s)`.
pub fn nfc(s: &str) -> String {
    // drumul scurt: sub U+0300 totul e deja NFC (verificat de `proba/tabel_curatare.py` pe Python)
    if s.chars().all(|c| (c as u32) < 0x300) {
        return String::from(s);
    }
    let mut d: Vec<u32> = Vec::with_capacity(s.len());
    for c in s.chars() {
        descompune(c as u32, &mut d);
    }
    // ordinea canonică: semnele cu CCC > 0 de la rând, sortate stabil după CCC
    let mut i = 0;
    while i < d.len() {
        if ccc(d[i]) == 0 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < d.len() && ccc(d[j]) != 0 {
            j += 1;
        }
        let run = &mut d[i..j];
        for k in 1..run.len() {
            let mut m = k;
            while m > 0 && ccc(run[m - 1]) > ccc(run[m]) {
                run.swap(m - 1, m);
                m -= 1;
            }
        }
        i = j;
    }
    // compunerea canonică
    let mut out: Vec<u32> = Vec::with_capacity(d.len());
    let mut starter: Option<usize> = None;
    let mut ultima: u8 = 0; // CCC-ul ultimului caracter pus după starter (0 = niciunul)
    for &c in &d {
        let k = ccc(c);
        if let Some(si) = starter {
            let liber = out.len() == si + 1 || (ultima != 0 && ultima < k);
            if liber {
                if let Some(x) = compune(out[si], c) {
                    out[si] = x;
                    continue;
                }
            }
        }
        if k == 0 {
            starter = Some(out.len());
            ultima = 0;
        } else {
            ultima = k;
        }
        out.push(c);
    }
    out.into_iter().map(|c| char::from_u32(c).unwrap_or('\u{fffd}')).collect()
}

fn ignorabil(c: char) -> bool {
    in_intervale(&IGNORABILE, c as u32)
}

fn cased(c: char) -> bool {
    in_intervale(&CASED, c as u32)
}

/// `s.lower()` din Python: litera mică întreagă (unele caractere dau două) și sigma finală (`Σ` → `ς` la sfârșit de
/// cuvânt, ca `handle_capital_sigma` din Python).
pub fn mici(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let v: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in v.iter().enumerate() {
        if c == '\u{3a3}' {
            let inainte = v[..i].iter().rev().find(|&&x| !ignorabil(x));
            let mut finala = matches!(inainte, Some(&x) if cased(x));
            if finala {
                let dupa = v[i + 1..].iter().find(|&&x| !ignorabil(x));
                finala = match dupa {
                    None => true,
                    Some(&x) => !cased(x),
                };
            }
            out.push(if finala { '\u{3c2}' } else { '\u{3c3}' });
            continue;
        }
        if (c as u32) < 0x80 {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        match MICI.binary_search_by_key(&(c as u32), |&(x, _)| x) {
            Ok(k) => {
                for &x in MICI[k].1.iter().filter(|&&x| x != 0) {
                    out.push(char::from_u32(x).unwrap_or('\u{fffd}'));
                }
            }
            Err(_) => out.push(c),
        }
    }
    out
}
