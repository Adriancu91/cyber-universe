//! Veriga 5 din `LANT-DATE.md`: amestecul de antrenare W2 (`date/ws/amestec/antrenare.txt` + `info.json`), ca
//! `scrie_amestecul` din `unelte/pregateste_amestec_ws.py` (Kronos), fără Python.
//!
//! Scris de noi, după ce face unealta (citită în `Adriancu91/cyberspace`, commit `7bad548`):
//! - mărimea totală = mărimea fișierului TinyStories / 0,45 (număr real);
//! - pentru fiecare sursă din `AMESTEC` (`unelte/antreneaza_tokenizer_ws.py`), în ordine: `dorit = int(total × parte ×
//!   parte_sursă)` (înmulțirile de la stânga); TinyStories intră întreg, celelalte prin [`inceputul`];
//! - la capăt se pune `\n` dacă lipsește și `<|endoftext|>\n` dacă textul (fără spațiile de la coadă) nu se termină cu el;
//! - `info.json`: `json.dumps(..., ensure_ascii=False, indent=1)`, cu `parte_reala = round(octeti / scris, 4)`.
//! Fișierele de intrare sunt date ca octeți (`None` = fișierul lipsește). Proba: `tests/amestec.rs`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::Json;
use crate::pyjson;

pub const SEPARATOR: &[u8] = b"<|endoftext|>";

/// O sursă a amestecului: (categoria, partea categoriei, numele sursei, partea ei din categorie).
pub type Sursa = (&'static str, f64, &'static str, f64);

/// `AMESTEC` din `unelte/antreneaza_tokenizer_ws.py` (rândurile 38–44), în ordinea dicționarului.
pub const AMESTEC: [Sursa; 10] = [
    ("engleza_simpla", 0.45, "date/tinystories_tot/antrenare.txt", 1.0),
    ("romana", 0.35, "wikipedia_ro", 0.30),
    ("romana", 0.35, "fineweb2_ro", 0.30),
    ("romana", 0.35, "fabule_ro", 0.20),
    ("romana", 0.35, "wikisource_ro", 0.10),
    ("romana", 0.35, "europarl_en_ro", 0.08),
    ("romana", 0.35, "tatoeba_en_ro", 0.02),
    ("cod", 0.15, "cod_stack", 0.90),
    ("cod", 0.15, "cod_instruct", 0.10),
    ("numere", 0.05, "numere", 1.0),
];

/// Categoriile, în ordinea din `AMESTEC`.
pub const CATEGORII: [&str; 4] = ["engleza_simpla", "romana", "cod", "numere"];

/// `cale_sursa(sursa)`: calea fișierului de antrenare al unei surse (relativă, ca în unealtă).
pub fn cale_sursa(sursa: &str) -> String {
    if sursa.ends_with(".txt") {
        String::from(sursa)
    } else {
        format!("date/ws/curat/{}/antrenare.txt", sursa)
    }
}

fn rfind(h: &[u8], ac: &[u8], capat: usize) -> Option<usize> {
    // `bytes.rfind(ac, 0, capat)`: potrivirea trebuie să fie întreagă în h[0:capat].
    let capat = capat.min(h.len());
    if ac.len() > capat {
        return None;
    }
    (0..=capat - ac.len()).rev().find(|&i| &h[i..i + ac.len()] == ac)
}

/// `inceputul(cale, octeti)`: începutul fișierului, cel mult `octeti`, tăiat după ultimul `<|endoftext|>\n` întreg
/// (sau, fără despărțitoare, după ultimul rând întreg).
pub fn inceputul(date: &[u8], octeti: usize) -> Vec<u8> {
    let date = &date[..date.len().min(octeti.saturating_add(1))];
    if date.len() <= octeti {
        return date.to_vec();
    }
    let mut ac = SEPARATOR.to_vec();
    ac.push(b'\n');
    if let Some(p) = rfind(date, &ac, octeti) {
        return date[..p + SEPARATOR.len() + 1].to_vec();
    }
    match rfind(date, b"\n", octeti) {
        Some(p) => date[..p + 1].to_vec(),
        None => Vec::new(),
    }
}

/// `bytes.rstrip()`: fără spațiile ASCII de la coadă (spațiu, `\t`, `\n`, `\r`, `\x0b`, `\x0c`).
fn rstrip(b: &[u8]) -> &[u8] {
    let mut n = b.len();
    while n > 0 && matches!(b[n - 1], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        n -= 1;
    }
    &b[..n]
}

/// `round(x, n)` din Python pentru 0 ≤ n ≤ 17: rotunjirea exactă a valorii binare la n zecimale (la egalitate, spre
/// cifra pară), citită înapoi ca număr real. `{:.n}` din Rust face aceeași rotunjire exactă.
pub fn round_python(x: f64, n: usize) -> f64 {
    let s = format!("{:.*}", n, x);
    s.parse::<f64>().unwrap_or(x)
}

/// Ce iese: textul amestecului și `info.json`.
pub struct Amestec {
    pub antrenare: Vec<u8>,
    pub info_json: String,
}

/// `scrie_amestecul`. `fisiere(cale)` dă octeții fișierului de la calea relativă (`cale_sursa`), sau `None` dacă lipsește.
/// TinyStories trebuie să existe (unealta îi citește mărimea fără să verifice).
pub fn scrie_amestecul(fisiere: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Amestec, String> {
    let baza = fisiere(&cale_sursa(AMESTEC[0].2)).ok_or_else(|| String::from("lipsește TinyStories (baza amestecului)"))?;
    let total = baza.len() as f64 / AMESTEC[0].1;
    let mut iesire: Vec<u8> = Vec::new();
    // (sursa, categoria, octeti, câmpurile în ordine)
    let mut surse: Vec<(&str, &str, u64, Vec<(&str, Json)>)> = Vec::new();
    for (categorie, parte, sursa, parte_sursa) in AMESTEC.iter() {
        let cale = cale_sursa(sursa);
        let continut = match fisiere(&cale) {
            None => {
                surse.push((sursa, categorie, 0, Vec::from([("categorie", Json::text(categorie)),
                    ("octeti", Json::Int(0)), ("lipseste", Json::Bool(true))])));
                continue;
            }
            Some(c) => c,
        };
        let dorit_f = total * parte * parte_sursa;
        if !(dorit_f >= 0.0 && dorit_f < 9.2e18) {
            return Err(format!("{}: mărimea dorită nu se poate scrie ca întreg", sursa));
        }
        let dorit = dorit_f as u64; // `int(...)` taie spre zero
        let mut date = if *categorie == "engleza_simpla" {
            continut.clone()
        } else {
            inceputul(&continut, dorit as usize)
        };
        if date.last() != Some(&b'\n') {
            date.push(b'\n');
        }
        if !rstrip(&date).ends_with(SEPARATOR) {
            date.extend_from_slice(SEPARATOR);
            date.push(b'\n');
        }
        iesire.extend_from_slice(&date);
        let n = date.len() as u64;
        surse.push((sursa, categorie, n, Vec::from([("categorie", Json::text(categorie)), ("octeti", Json::Int(n as i64)),
            ("octeti_doriti", Json::Int(dorit as i64)), ("toata_sursa", Json::Bool(n >= continut.len() as u64))])));
    }
    let scris: u64 = surse.iter().map(|s| s.2).sum();
    if scris == 0 {
        return Err(String::from("amestecul e gol"));
    }
    let mut obiect_surse = Vec::new();
    for (sursa, _, n, mut campuri) in surse.iter().cloned() {
        campuri.push(("parte_reala", Json::Real(round_python(n as f64 / scris as f64, 4))));
        obiect_surse.push((String::from(sursa), Json::obiect(campuri)));
    }
    let mut parti = Vec::new();
    for c in CATEGORII.iter() {
        let s: u64 = surse.iter().filter(|s| s.1 == *c).map(|s| s.2).sum();
        parti.push((String::from(*c), Json::Real(round_python(s as f64 / scris as f64, 4))));
    }
    let info = Json::Obiect(Vec::from([
        (String::from("surse"), Json::Obiect(obiect_surse)),
        (String::from("octeti"), Json::Int(scris as i64)),
        (String::from("parti_pe_categorii"), Json::Obiect(parti)),
    ]));
    Ok(Amestec { antrenare: iesire, info_json: pyjson::scrie(&info) })
}
