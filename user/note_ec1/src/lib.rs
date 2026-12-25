//! `note_ec1` — logica notelor de conversație ale lui Kronos (examenul EC-1: N1–N5 și fișierele de rezultat), scrisă de noi după regulile
//! citite din unealta Python a lui Kronos (vezi `REGULI-NOTARE.md`, alături). Modelul stă în spatele trăsăturii
//! [`Model`]: crate-ul construiește textul dat modelului, taie răspunsul, potrivește cheile, numără și face biții pe octet
//! din nații primiți de la model.
//!
//! `no_std + alloc`, fără dependențe. Tabelele Unicode (`tabele.rs`) sunt generate din Python 3.12.10 (Unicode 15.0),
//! versiunea lui Kronos.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod aleator;
pub mod model;
pub mod n1;
pub mod n3;
pub mod n5;
pub mod note;
pub mod numere;
pub mod potrivire;
pub mod pyfmt;
pub mod raport;
#[allow(clippy::all)]
mod tabele;
pub mod text;
pub mod unicode;

pub use model::{completeaza_rand, raspunde, Model};
pub use n1::{conv_bpb, simboluri_notate, Acumulator, InregistrareN1, NotaN1};
pub use note::{noteaza_chat, noteaza_formulari, Examen, NotaChat, NotaFormulari, Pereche};
pub use numere::{corect_calcul, numere_din, Numar};
pub use potrivire::{contine, norm};
pub use text::{gata_randul, intrebarea, strip, taie};
pub use n3::{noteaza_calcule, NotaCalcule};
pub use n5::{noteaza_r1, Cunoscute, NotaR1, PerecheR1};
pub use raport::{alege_20, cale_douazeci, raport_json, rezultate, tabel_20, Antet, Fel, Note, Rezultat, Secunde};

/// Câte simboluri scrie modelul la N5 (`SIMBOLURI_R1` din `examen_ec1.py`; promptul e câmpul `prompt` al setului R1).
pub const SIMBOLURI_R1: usize = 64;

/// Versiunea Unicode a tabelelor (trebuie să fie cea a lui Python-ului care rulează EC-1 în Windows).
pub const VERSIUNE_UNICODE: &str = tabele::VERSIUNE_UNICODE;

/// Câte simboluri scrie modelul la N2 / N4 (`SIMBOLURI_CHAT` din `examen_ec1.py`).
pub const SIMBOLURI_CHAT: usize = 80;

/// Erorile: aceleași cazuri în care unealta Python se oprește.
#[derive(Debug, Clone, PartialEq)]
pub enum Eroare {
    /// O cheie lipsă din examen (`KeyError` în Python): ce lipsește și unde.
    CheieLipsa(alloc::string::String),
    /// N1: răspunsul singur are mai multe simboluri decât contextul (`ValueError` în Python).
    RaspunsPreaLung { id: alloc::string::String, simboluri: usize },
}
