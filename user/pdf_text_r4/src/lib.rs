//! `pdf_text_r4` — textul unui PDF la fel ca `citeste_pdf` din `examene/r4/program/pdftext.py` (cititorul „propriu”
//! al examenului R4), fără Python: aceleași litere, aceleași spații, aceleași rânduri (`\n`) și pagini (`\f`), aceleași
//! fișiere refuzate (cu același mesaj `PdfNecitit`) și aceeași excepție Python acolo unde Python se oprește.
//!
//! Scris de noi după regulile citite din cod (`LEGARE-PDF.md`) și după standardele publice (PDF 1.7 / ISO 32000-1 pentru
//! sintaxă, RFC 1950/1951 pentru Flate, RFC 1321 pentru MD5); tabelele de glife, Symbol, cp1252 și spațiile sunt scrise de
//! `unelte/gen_pdf_tabele.py` din `pdftext.py` și din Python. `no_std + alloc`, fără dependențe.
//! Limitele (se opresc cu `Eroare::Nesuportat`, nu ghicesc): vezi `LIMITE` mai jos și `PDF-TEXT-R4.md`.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod doc;
pub mod font;
pub mod inflate;
pub mod md5;
pub mod obiect;
pub mod py;
pub mod tabele;
pub mod text;

use alloc::string::String;

/// De ce nu iese text.
#[derive(Clone, Debug, PartialEq)]
pub enum Eroare {
    /// `PdfNecitit(mesaj)` din Python (fișierul nu intră; mesajul e același).
    Necitit(String),
    /// O altă excepție Python care oprește `citeste_pdf` (numele clasei: `TypeError`, `KeyError`, `error` pentru
    /// `zlib.error` …).
    Python(&'static str),
    /// O limită a crate-ului: Python ar fi dat ceva (text sau excepție) pe care nu-l reproducem.
    Nesuportat(String),
}

impl Eroare {
    /// Excepțiile pe care interpretorul de conținut le înghite la un operator (`except (TypeError, ValueError,
    /// IndexError, PdfNecitit, zlib.error)`).
    pub fn inghitita(&self) -> bool {
        match self {
            Eroare::Necitit(_) => true,
            Eroare::Python(n) => matches!(*n, "TypeError" | "ValueError" | "IndexError" | "error"),
            Eroare::Nesuportat(_) => false,
        }
    }
}

pub type Rez<T> = Result<T, Eroare>;

pub fn necitit(m: &str) -> Eroare {
    Eroare::Necitit(String::from(m))
}

pub fn nesuportat(m: &str) -> Eroare {
    Eroare::Nesuportat(String::from(m))
}

/// `citeste_pdf(cale)`: textul paginilor, unite cu `\f`.
pub fn citeste_pdf(d: &[u8]) -> Rez<String> {
    if !d.starts_with(b"%PDF") {
        return Err(necitit("nu e PDF"));
    }
    let doc = doc::Document::nou(d)?;
    let pagini = doc.pagini()?;
    if pagini.is_empty() {
        return Err(necitit("nicio pagină găsită"));
    }
    let mut o = String::new();
    for (k, p) in pagini.iter().enumerate() {
        if k > 0 {
            o.push('\x0c');
        }
        o.push_str(&text::text_pagina(&doc, p)?);
    }
    Ok(o)
}
