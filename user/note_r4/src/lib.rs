//! `note_r4` — nota examenului R4 (subiectele oficiale de Evaluare Națională și Bacalaureat) fără Python: programele
//! `examene/r4/program/noteaza.py` și `scurgeri.py` (din runda R5 și cu fișierele .parquet, `parquet.rs`), cu bucățile din `comun.py` de care
//! au nevoie, scrise de noi în Rust după regulile citite din cod. Ieșirea (fișierul notei, fișierul scurgerilor, ce se
//! scrie pe ecran, refuzurile și numele excepțiilor) e **identică la octet** cu programele Python, pe vectorii din
//! `vectori/r4*.json` (și `vectori/r4_parquet_*.json`).
//!
//! `no_std + alloc`, fără dependențe. Fișierele le dă cel care cheamă (octeți); programul `note_r4` (cu `std`) e doar
//! pentru disc. Ce NU e aici: ceasul din rândurile de ecran ale lui scurgeri (îl pune cel care cheamă); în .parquet,
//! arhivările gzip / zstd / brotli / lz4 și codările DELTA_* (se opresc cu „nesuportat: .parquet …”).

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod clase;
pub mod comun;
pub mod conv;
pub mod data;
pub mod json;
pub mod litere;
pub mod noteaza;
pub mod parquet;
pub mod py;
pub mod pyfmt;
pub mod radical;
pub mod scurgeri;
pub mod sha256;
pub mod tabele_comun;
pub mod text;

use alloc::string::String;

/// De ce se oprește un program, la fel ca programul Python.
#[derive(Debug, Clone, PartialEq)]
pub enum Eroare {
    /// `raise SystemExit("REFUZ: …")`: textul e exact mesajul (Python îl scrie pe stderr, codul de ieșire 1).
    Refuz(String),
    /// O excepție Python necontrolată (numele ei: `KeyError`, `ValueError`, `ZeroDivisionError`…). Un nume care începe
    /// cu „nesuportat” e o limită a crate-ului (Python ar fi mers mai departe), nu o excepție Python.
    Python(&'static str),
}

impl Eroare {
    pub fn mesaj(&self) -> String {
        match self {
            Eroare::Refuz(s) => s.clone(),
            Eroare::Python(n) => String::from(*n),
        }
    }
}

pub(crate) fn refuz(s: String) -> Eroare {
    Eroare::Refuz(s)
}
