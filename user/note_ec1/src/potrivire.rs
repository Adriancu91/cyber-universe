//! `norm` și `contine` (REGULI-NOTARE §4): cheia apare ca cuvinte întregi, fără diacritice, fără majuscule, fără semne,
//! cu numerele „1.204” / „1 204” lipite și „2,5” ca un singur cuvânt.

use crate::unicode::{j_cifra, j_cuvant, j_spatiu, jetoane_norm};
use alloc::string::String;
use alloc::vec::Vec;

pub fn norm(s: &str) -> String {
    // pașii 1–2: lower + NFKD + fără semne combinante, ca jetoane
    let mut t: Vec<u8> = Vec::with_capacity(s.len());
    for c in s.chars() {
        jetoane_norm(c, &mut t);
    }
    // pasul 3: `(?<=\d)[.\s](?=\d{3}\b)` → scos (lookaround-urile văd textul de dinainte de pas)
    let n = t.len();
    let mut t1: Vec<u8> = Vec::with_capacity(n);
    for i in 0..n {
        let b = t[i];
        let scos = (b == b'.' || j_spatiu(b))
            && i > 0
            && j_cifra(t[i - 1])
            && i + 3 < n
            && j_cifra(t[i + 1])
            && j_cifra(t[i + 2])
            && j_cifra(t[i + 3])
            && (i + 4 == n || !j_cuvant(t[i + 4]));
        if !scos {
            t1.push(b);
        }
    }
    // pasul 4: `(?<=\d),(?=\d)` → `_`
    let n1 = t1.len();
    let mut t2: Vec<u8> = Vec::with_capacity(n1);
    for i in 0..n1 {
        let b = t1[i];
        if b == b',' && i > 0 && j_cifra(t1[i - 1]) && i + 1 < n1 && j_cifra(t1[i + 1]) {
            t2.push(b'_');
        } else {
            t2.push(b);
        }
    }
    // pasul 5: `[^a-z0-9_ ]+` → spațiu, apoi cuvintele lipite cu câte un spațiu
    let mut r = String::with_capacity(t2.len());
    let mut in_cuvant = false;
    for &b in &t2 {
        if b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' {
            if !in_cuvant && !r.is_empty() {
                r.push(' ');
            }
            r.push(b as char);
            in_cuvant = true;
        } else {
            in_cuvant = false;
        }
    }
    r
}

/// `contine(raspuns, bucata)`: `norm(bucata)` nevid și apare ca cuvinte întregi în `norm(raspuns)`.
pub fn contine(raspuns: &str, bucata: &str) -> bool {
    let b = norm(bucata);
    if b.is_empty() {
        return false;
    }
    let r = norm(raspuns);
    contine_norm(&r, &b)
}

/// Ca `contine`, pe texte deja normalizate (util când același răspuns se compară cu mai multe chei).
pub fn contine_norm(r: &str, b: &str) -> bool {
    if b.is_empty() {
        return false;
    }
    // " b " în " r ": b la început, la sfârșit sau între spații
    let rb = r.as_bytes();
    let bb = b.as_bytes();
    if bb.len() > rb.len() {
        return false;
    }
    let mut i = 0;
    while i + bb.len() <= rb.len() {
        if &rb[i..i + bb.len()] == bb
            && (i == 0 || rb[i - 1] == b' ')
            && (i + bb.len() == rb.len() || rb[i + bb.len()] == b' ')
        {
            return true;
        }
        i += 1;
    }
    false
}
