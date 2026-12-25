//! `construieste_r4` — veriga 4 a lanțului de notare (`NOTARE-IN-OS.md`): `examene/r4/program/construieste.py`
//! (versiunea 1.9) fără Python. Din `MANIFEST_R4_SURSE.json` și PDF-urile aduse face, **identic la octet** cu
//! programul Python: `text/<sha256>.txt`, `itemi_r4.jsonl`, `previzualizare.txt`, `raport_construire.json`,
//! `MANIFEST.json`, `SHA256SUMS`, plus ce scrie pe ecran, refuzurile (`REFUZ: …`) și excepțiile Python.
//!
//! Textul PDF-ului îl dă `pdf_text_r4` (cititorul „propriu”), sau oricare alt cititor dat de cel care cheamă
//! (`construieste` primește cititorul ca funcție). Tiparele `re` merg prin `rex` (motorul echipei, din
//! `e25-pachete`). `no_std + alloc`, fără dependențe în afara crate-urilor noastre (`note_r4`, `pdf_text_r4`).
//!
//! Limitele (se opresc cu [`Eroare::Nesuportat`], nu ghicesc): al doilea cititor e doar „propriu” (`pdftotext` și
//! `pypdf` sunt programe străine) și doar când dă aceleași grupuri (altfel raportul cere `difflib`); o excepție Python
//! în cititorul PDF (mesajul ei nu se reproduce); câmpurile manifestului de alt tip decât îl scrie `aduce.py`.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod construieste;
pub mod rex;
pub mod taiere;
#[allow(dead_code)]
mod unicode_clase;
mod unicode_mici;

use alloc::string::String;

/// De ce se oprește programul, la fel ca `construieste.py`.
#[derive(Debug, Clone, PartialEq)]
pub enum Eroare {
    /// `raise SystemExit("REFUZ: …")` (pe ecranul de erori, codul de ieșire 1).
    Refuz(String),
    /// O excepție Python necontrolată (`KeyError`, `TypeError`, `FileNotFoundError`, `JSONDecodeError` …).
    Python(&'static str),
    /// O limită a crate-ului (Python ar fi mers altfel); vezi începutul fișierului.
    Nesuportat(String),
}

impl From<note_r4::Eroare> for Eroare {
    fn from(e: note_r4::Eroare) -> Eroare {
        match e {
            note_r4::Eroare::Refuz(s) => Eroare::Refuz(s),
            note_r4::Eroare::Python(n) => Eroare::Python(n),
        }
    }
}

pub fn nesuportat(m: &str) -> Eroare {
    Eroare::Nesuportat(String::from(m))
}

/// Ce dă un cititor de PDF.
#[derive(Debug, Clone, PartialEq)]
pub enum Citire {
    /// textul
    Text(String),
    /// `PdfNecitit(mesaj)`: fișierul nu intră (se scrie în raport)
    Necitit(String),
    /// cititorul nu poate reproduce ce ar da Python (o limită)
    Nesuportat(String),
}

/// Cititorul „propriu” (`pdftext.citeste_pdf`), prin `pdf_text_r4`, așa cum îl cheamă `text_pdf(cale, "propriu")`.
pub fn cititor_propriu(d: &[u8]) -> Citire {
    match pdf_text_r4::citeste_pdf(d) {
        Ok(t) => Citire::Text(t),
        Err(pdf_text_r4::Eroare::Necitit(m)) => Citire::Necitit(m),
        // `text_pdf` face din orice altă excepție un `PdfNecitit("propriu: Nume: mesaj")`; mesajul nu îl avem
        Err(pdf_text_r4::Eroare::Python(n)) => Citire::Nesuportat(alloc::format!("excepția {} în cititorul PDF", n)),
        Err(pdf_text_r4::Eroare::Nesuportat(m)) => Citire::Nesuportat(m),
    }
}
