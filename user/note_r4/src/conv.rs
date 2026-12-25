//! Conversiile lui Python pe valorile citite din JSON: `int(x)`, `float(x)`, `str(x)` (f-string), `repr(x)`, cheile de
//! dicționar (doar texte) și trecerea unei valori citite într-una de scris (`pyfmt::Js`). Scrise după documentația
//! Python (`int`, `float`, PEP 515 pentru `_` între cifre).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::V;
use crate::litere::ZECIMALE;
use crate::pyfmt::{repr_float_py, Js};
use crate::Eroare;

const TIP: Eroare = Eroare::Python("TypeError");
/// Spațiile pe care le sar `int()` / `float()` la capete (după pasul `ascii`).
const SPATII_ASCII: &[char] = &[' ', '\t', '\n', '\x0b', '\x0c', '\r'];
const VAL: Eroare = Eroare::Python("ValueError");

fn in_tabel(t: &[(u32, u32)], c: u32) -> Option<u32> {
    let i = t.partition_point(|&(_, b)| b < c);
    t.get(i).filter(|&&(a, _)| a <= c).map(|&(a, _)| a)
}

/// Pasul comun al lui `int(str)` și `float(str)`: ASCII-ul (sub 127) rămâne cum e; spațiile Unicode → ' ', cifrele
/// zecimale Unicode → ASCII, orice alt caracter → '?' (care nu se mai potrivește nicăieri).
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| {
            if (c as u32) < 127 {
                c
            } else if crate::py::spatiu(c) {
                ' '
            } else if let Some(a) = in_tabel(ZECIMALE, c as u32) {
                (b'0' + ((c as u32 - a) % 10) as u8) as char
            } else {
                '?'
            }
        })
        .collect()
}

/// `_` doar între două cifre (PEP 515); întoarce textul fără `_`, sau `None` dacă regula e încălcată.
fn fara_liniute(s: &str) -> Option<String> {
    let b = s.as_bytes();
    for (i, &c) in b.iter().enumerate() {
        if c == b'_' {
            let inainte = i > 0 && b[i - 1].is_ascii_digit();
            let dupa = b.get(i + 1).is_some_and(|x| x.is_ascii_digit());
            if !inainte || !dupa {
                return None;
            }
        }
    }
    Some(s.chars().filter(|&c| c != '_').collect())
}

/// `int(s)` pentru un text (baza 10).
pub fn int_din_text(s: &str) -> Result<i128, Eroare> {
    let a = ascii(s);
    let t = a.trim_matches(SPATII_ASCII);
    let (semn, cifre) = match t.as_bytes().first() {
        Some(b'-') => (-1i128, &t[1..]),
        Some(b'+') => (1, &t[1..]),
        _ => (1, t),
    };
    if cifre.is_empty() || !cifre.as_bytes()[0].is_ascii_digit() {
        return Err(VAL);
    }
    if !cifre.bytes().all(|c| c.is_ascii_digit() || c == b'_') {
        return Err(VAL);
    }
    let curat = fara_liniute(cifre).ok_or(VAL)?;
    let mut n: i128 = 0;
    for c in curat.bytes() {
        n = n
            .checked_mul(10)
            .and_then(|x| x.checked_add((c - b'0') as i128))
            .ok_or(Eroare::Python("nesuportat: întreg peste 127 de biți"))?;
    }
    Ok(semn * n)
}

/// `float(s)` pentru un text.
pub fn float_din_text(s: &str) -> Result<f64, Eroare> {
    let a = ascii(s);
    let t = a.trim_matches(SPATII_ASCII);
    if t.is_empty() {
        return Err(VAL);
    }
    let curat = if t.contains('_') { fara_liniute(t).ok_or(VAL)? } else { String::from(t) };
    // Gramatica lui Python și a lui `f64::from_str` din Rust e aceeași aici: semn, „inf” / „infinity” / „nan” (orice
    // majuscule), sau cifre cu punct și exponent; Rust rotunjește corect, ca Python.
    if curat.bytes().any(|c| !(c.is_ascii_alphanumeric() || c == b'.' || c == b'+' || c == b'-')) {
        return Err(VAL);
    }
    curat.parse::<f64>().map_err(|_| VAL)
}

/// `int(x)`.
pub fn int_py(v: &V) -> Result<i128, Eroare> {
    match v {
        V::Int(n) => Ok(*n as i128),
        V::Bool(b) => Ok(*b as i128),
        V::Real(x) => {
            if x.is_nan() {
                Err(VAL)
            } else if x.is_infinite() {
                Err(Eroare::Python("OverflowError"))
            } else if x.abs() >= 1.7e38 {
                Err(Eroare::Python("nesuportat: întreg peste 127 de biți"))
            } else {
                Ok(*x as i128) // `as` taie spre zero, ca `int()`
            }
        }
        V::Text(s) => int_din_text(s),
        _ => Err(TIP),
    }
}

/// `float(x)`.
pub fn float_py(v: &V) -> Result<f64, Eroare> {
    match v {
        V::Int(n) => Ok(*n as f64),
        V::Bool(b) => Ok(*b as i64 as f64),
        V::Real(x) => Ok(*x),
        V::Text(s) => float_din_text(s),
        _ => Err(TIP),
    }
}

/// `str(x)` (ce pune un f-string `{x}`), pentru valorile simple.
pub fn str_py(v: &V) -> Result<String, Eroare> {
    match v {
        V::Text(s) => Ok(s.clone()),
        V::Int(n) => Ok(format!("{}", n)),
        V::Real(x) => Ok(repr_float_py(*x)),
        V::Bool(true) => Ok(String::from("True")),
        V::Bool(false) => Ok(String::from("False")),
        V::Nul => Ok(String::from("None")),
        _ => Err(Eroare::Python("nesuportat: str() pe listă sau dicționar")),
    }
}

/// `repr(x)` (ce pune `{x!r}`), pentru valorile simple.
pub fn repr_py(v: &V) -> Result<String, Eroare> {
    match v {
        V::Text(s) => Ok(crate::py::repr(s)),
        _ => str_py(v),
    }
}

/// O cheie de dicționar / element de mulțime: aici doar texte (id-urile, grupurile și părțile R4 sunt texte).
/// Listele și dicționarele dau `TypeError` (nu se pot pune într-o mulțime), restul e o limită a crate-ului.
pub fn cheie(v: &V) -> Result<&str, Eroare> {
    match v {
        V::Text(s) => Ok(s),
        V::Lista(_) | V::Obiect(_) => Err(TIP),
        _ => Err(Eroare::Python("nesuportat: cheie care nu e text")),
    }
}

/// O valoare citită, pusă în ieșire așa cum o scrie `json.dumps` (cheile se sortează la scriere, dacă e cazul).
pub fn js(v: &V) -> Js {
    match v {
        V::Nul => Js::Nul,
        V::Bool(b) => Js::Bool(*b),
        V::Int(n) => Js::Int(*n as i128),
        V::Real(x) => Js::Float(*x),
        V::Text(s) => Js::Text(s.clone()),
        V::Lista(l) => Js::Lista(l.iter().map(js).collect()),
        V::Obiect(o) => Js::Obiect(o.iter().map(|(k, x)| (k.clone(), js(x))).collect::<Vec<_>>()),
    }
}
