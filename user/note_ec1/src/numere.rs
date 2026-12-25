//! Numerele din răspuns și „corect” la calcule (`examen_calcule.numere_din` / `corect`, REGULI-NOTARE §7).

use crate::unicode::cifra;
use alloc::string::String;
use alloc::vec::Vec;

/// Un număr găsit în răspuns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Numar {
    /// Întreg; `None` = mai mare decât încape în u128 (nu poate fi egal cu a, b sau rezultatul).
    Intreg(Option<u128>),
    /// Cu virgulă: `float("<întreg>.<zecimale>")`.
    Zecimal(f64),
}

impl Numar {
    /// Egalitatea lui Python între un număr din răspuns și un întreg (`2.0 == 2` e adevărat). `k` are |k| ≤ 2^53.
    pub fn egal(&self, k: i64) -> bool {
        match *self {
            Numar::Intreg(Some(v)) => k >= 0 && v == k as u128,
            Numar::Intreg(None) => false,
            Numar::Zecimal(f) => f == k as f64,
        }
    }
}

fn e_cifra(c: char) -> bool {
    cifra(c).is_some()
}

/// `(?<![\d.,])(\d{1,3}(?:\.\d{3})+|\d+)(,\d+)?(?!\d)`, căutat de la stânga, potrivirile una după alta.
/// Întoarce (început, sfârșit al întregului, sfârșit al zecimalelor sau None) în indici de caractere.
fn potriviri(ch: &[char]) -> Vec<(usize, usize, Option<usize>)> {
    let n = ch.len();
    let d = |i: usize| i < n && e_cifra(ch[i]);
    let mut r = Vec::new();
    let mut i = 0;
    while i < n {
        if !d(i) || (i > 0 && (d(i - 1) || ch[i - 1] == '.' || ch[i - 1] == ',')) {
            i += 1;
            continue;
        }
        let mut run = 0;
        while d(i + run) {
            run += 1;
        }
        // grupa de zecimale `,\d+` după poziția e, dacă există: sfârșitul ei
        let virgula = |e: usize| -> Option<usize> {
            if e < n && ch[e] == ',' && d(e + 1) {
                let mut f = e + 1;
                while d(f) {
                    f += 1;
                }
                Some(f)
            } else {
                None
            }
        };
        let mut gasit: Option<(usize, Option<usize>)> = None;
        // varianta 1: 1–3 cifre și grupe `.ddd` (doar lungimea întreagă a șirului de cifre poate fi urmată de `.`)
        if run <= 3 {
            let mut capete = Vec::new();
            let mut p = i + run;
            while p < n && ch[p] == '.' && d(p + 1) && d(p + 2) && d(p + 3) {
                p += 4;
                capete.push(p);
            }
            for &e in capete.iter().rev() {
                if let Some(f) = virgula(e) {
                    gasit = Some((e, Some(f)));
                    break;
                }
                if !d(e) {
                    gasit = Some((e, None));
                    break;
                }
            }
        }
        // varianta 2: un șir de cifre (lacom; după el nu mai e cifră)
        if gasit.is_none() {
            let e = i + run;
            gasit = Some((e, virgula(e)));
        }
        let (e, f) = gasit.unwrap();
        r.push((i, e, f));
        i = f.unwrap_or(e);
    }
    r
}

/// `numere_din(raspuns)`: „1.000” / „1000” → 1000; „2,5” → 2.5.
pub fn numere_din(raspuns: &str) -> Vec<Numar> {
    let ch: Vec<char> = raspuns.chars().collect();
    let mut r = Vec::new();
    for (i, e, f) in potriviri(&ch) {
        // cifrele întregului, fără puncte și fără zerourile din față (ca `str(int(...))`)
        let mut cifre = String::new();
        for &c in &ch[i..e] {
            if let Some(v) = cifra(c) {
                if !(cifre.is_empty() && v == 0) {
                    cifre.push((b'0' + v as u8) as char);
                }
            }
        }
        if cifre.is_empty() {
            cifre.push('0');
        }
        match f {
            None => {
                let mut v: Option<u128> = Some(0);
                for b in cifre.bytes() {
                    v = v.and_then(|x| x.checked_mul(10)).and_then(|x| x.checked_add((b - b'0') as u128));
                }
                r.push(Numar::Intreg(v));
            }
            Some(f) => {
                let mut s = cifre;
                s.push('.');
                for &c in &ch[e + 1..f] {
                    s.push((b'0' + cifra(c).unwrap() as u8) as char);
                }
                r.push(Numar::Zecimal(s.parse::<f64>().unwrap_or(f64::INFINITY)));
            }
        }
    }
    r
}

/// `examen_calcule.corect(p, raspuns)` cu p = {a, b, rezultat}.
pub fn corect_calcul(a: i64, b: i64, rezultat: i64, raspuns: &str) -> bool {
    let numere = numere_din(raspuns);
    let voie = [a, b, rezultat];
    if !numere.iter().any(|n| n.egal(rezultat)) || numere.iter().any(|n| !voie.iter().any(|&k| n.egal(k))) {
        return false;
    }
    let doar_rezultatul = numere.len() == 1 && numere[0].egal(rezultat);
    if !doar_rezultatul {
        let mut rest = numere.clone();
        for o in [a, b] {
            if let Some(poz) = rest.iter().position(|n| n.egal(o)) {
                rest.remove(poz);
            }
        }
        if rest.is_empty() || rest.iter().any(|n| !n.egal(rezultat)) {
            return false;
        }
    }
    for bucata in raspuns.split('=').skip(1) {
        let dupa = numere_din(bucata);
        if dupa.is_empty() || !dupa[0].egal(rezultat) {
            return false;
        }
    }
    true
}
