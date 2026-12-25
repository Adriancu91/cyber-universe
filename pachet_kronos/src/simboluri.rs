//! Veriga 7 din `LANT-DATE.md`: amestecul → simbolurile lui, ca `unelte/pregateste_amestec_ws.py` (`main`,
//! `bucati_intre_texte`, `simboluri_in_paralel`) și `module/model_continuu.py` (`amprenta`, `cale_simboluri`), fără
//! Python. Fișierul `.pt` (formatul PyTorch) nu se scrie: veriga 8 ([`crate::bucati`]) scrie bucățile direct din simboluri.
//!
//! Scris de noi, după ce face unealta (citită în `Adriancu91/cyberspace`, commit `7bad548`):
//! - textul se citește cu `read_text` (UTF-8 strict; `\r\n` și `\r` → `\n`);
//! - se taie în bucăți de ~8.000.000 de **caractere**, fiecare tăietură imediat după primul `<|endoftext|>` aflat de la
//!   `start + marime` încolo (indici în caractere, ca `str.find`);
//! - fiecare bucată se codifică separat, iar simbolurile se pun cap la cap (int16, octeți little-endian);
//! - numele din cache: `simboluri_<primele 16 cifre hex ale SHA-1(text UTF-8 + octeții fișierului tokenizerului)>.pt`.
//! Proba: `tests/simboluri.rs`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::sha1::Sha1;
use crate::tinystories::citeste_text;
use crate::tokenizer::Tokenizer;

pub const SEPARATOR: &str = "<|endoftext|>";
/// `bucati_intre_texte(text, marime=8_000_000)`
pub const MARIME_BUCATA: usize = 8_000_000;

/// `Path.read_text(encoding="utf-8")`.
pub fn read_text(b: &[u8]) -> Result<String, String> {
    citeste_text(b)
}

/// `amprenta(*bucati)`: primele 16 cifre hex ale SHA-1 peste bucăți puse cap la cap.
pub fn amprenta(bucati: &[&[u8]]) -> String {
    let mut h = Sha1::new();
    for b in bucati {
        h.actualizeaza(b);
    }
    let s: String = h.termina().iter().map(|x| format!("{:02x}", x)).collect();
    String::from(&s[..16])
}

/// `cale_simboluri(text, director, cale_tokenizer)`, doar numele fișierului.
pub fn nume_cache(text: &str, octeti_tokenizer: &[u8]) -> String {
    format!("simboluri_{}.pt", amprenta(&[text.as_bytes(), octeti_tokenizer]))
}

/// `bucati_intre_texte(text, marime)`: bucățile (felii ale textului), cu `marime` în caractere.
pub fn bucati_intre_texte(text: &str, marime: usize) -> Vec<&str> {
    // poziția în octeți a fiecărui caracter (și a capătului), ca indicii lui Python să se poată folosi direct
    let mut poz: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let n = poz.len();
    poz.push(text.len());
    let sep: Vec<char> = SEPARATOR.chars().collect();
    let mut bucati = Vec::new();
    let mut start = 0usize; // în caractere
    while start < n {
        let mut capat = n;
        if start + marime < n {
            // text.find(SEPARATOR, start + marime): căutare de la poziția în caractere
            let de_la = poz[start + marime];
            if let Some(p) = text[de_la..].find(SEPARATOR) {
                let p_octeti = de_la + p;
                let p_car = poz.partition_point(|&x| x < p_octeti);
                capat = p_car + sep.len();
            }
        }
        bucati.push(&text[poz[start]..poz[capat]]);
        start = capat;
    }
    bucati
}

/// Simbolurile textului, bucată cu bucată, puse cap la cap (`simboluri_in_paralel`).
pub fn simboluri(tok: &Tokenizer, text: &str, marime: usize) -> Vec<u32> {
    let mut v = Vec::new();
    for b in bucati_intre_texte(text, marime) {
        v.extend(tok.codifica(b));
    }
    v
}

/// Simbolurile ca int16 little-endian (`array("h", ...).tobytes()` pe x86), refuzate dacă nu încap.
pub fn ca_int16(s: &[u32]) -> Result<Vec<u8>, String> {
    let mut b = Vec::with_capacity(2 * s.len());
    for &x in s {
        if x > i16::MAX as u32 {
            return Err(format!("simbolul {} nu încape în int16", x));
        }
        b.extend_from_slice(&(x as i16).to_le_bytes());
    }
    Ok(b)
}
