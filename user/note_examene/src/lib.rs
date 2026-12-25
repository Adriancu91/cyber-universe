//! `note_examene` — notarea celor patru examene noi ale lui Kronos (RAT-1 raționament, PLAN-1 planificare, context lung,
//! COD-1 cod) din biții dați de model, scrisă de noi după regulile citite din programele Python
//! `examene/<examen>/program/noteaza.py` (vezi `REGULI-EXAMENE.md`, alături). Crate-ul nu rulează modelul: primește,
//! pentru fiecare rând al fișierului desfăcut (`itemi_*.jsonl`), biții răspunsului și octeții lui, exact ca `biti.jsonl`.
//!
//! Ieșirea (`nota.json`) e **identică la octet** cu cea scrisă de Python (cheile, ordinea, rotunjirile, `repr(float)`),
//! iar refuzurile au același text ca mesajul `REFUZ: …` al programelor. `no_std + alloc`, fără dependențe.
//! La cod: doar `bpb_solutie` și alegerea între soluția omului și mutanți; rularea testelor NU e aici.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod cod;
pub mod comun;
pub mod context;
pub mod planificare;
pub mod pyfmt;
pub mod radical;
pub mod rationament;

use alloc::collections::BTreeMap;
use alloc::string::String;

pub use comun::{credit, indexeaza, wilson, Antet};

/// Un rând din fișierul desfăcut al examenului (`itemi_rat.jsonl`, `itemi_plan.jsonl`, `itemi_c1.jsonl` +
/// `itemi_c2.jsonl`, `itemi_cod.jsonl`), doar câmpurile de care are nevoie notarea. Promptul și textul răspunsului nu
/// intră: din răspuns contează doar lungimea lui UTF-8 (`octeti = raspuns.len()` în Rust).
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub grup: String,
    pub examen: String,
    pub conditie: String,
    /// `corect` (la C2/C3 din context lipsește: `false`).
    pub corect: bool,
    /// `start` (doar PL2 din planificare; în rest `false`).
    pub start: bool,
    /// `varianta` (doar C1 din context: 0–3; în rest 0).
    pub varianta: i64,
    /// Lungimea UTF-8 a câmpului `raspuns`.
    pub octeti: usize,
}

/// Un rând din `biti.jsonl`: `{"id": …, "biti": …, "octeti": …}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Raspuns {
    pub id: String,
    pub biti: f64,
    pub octeti: i64,
}

/// Răspunsurile după id (dicționarul `biti` din Python).
pub type Biti = BTreeMap<String, Raspuns>;

/// De ce se oprește notarea, la fel ca programul Python.
#[derive(Debug, Clone, PartialEq)]
pub enum Eroare {
    /// Un refuz al programului: textul e exact mesajul lui („REFUZ: …”).
    Refuz(String),
    /// Python s-ar opri cu o excepție necontrolată (nu un refuz): numele ei („ZeroDivisionError”, „KeyError”,
    /// „ValueError”, „IndexError”). Cu itemii adevărați nu se întâmplă; e aici ca să nu dăm o notă unde Python nu dă.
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
