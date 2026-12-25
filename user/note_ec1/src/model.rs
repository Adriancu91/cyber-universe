//! Interfața modelului și scrierea răspunsului (REGULI-NOTARE §2).

use crate::text::{gata_randul, intrebarea, taie};
use alloc::string::String;
use alloc::vec::Vec;

/// Ce trebuie să dea motorul (în OS: `kgr.rs` + `bpe.rs`).
pub trait Model {
    /// Tokenizerul (`tok.codifica`).
    fn codifica(&self, text: &str) -> Vec<u32>;
    /// `tok.decodeaza` (simbolurile speciale ca text, de exemplu `<|endoftext|>`).
    fn decodeaza(&self, ids: &[u32]) -> String;
    /// Contextul modelului (simboluri).
    fn context(&self) -> usize;
    /// Simbolul următor cu cel mai mare logit, după fereastra dată (cel mult `context` simboluri).
    fn urmatorul(&mut self, fereastra: &[u32]) -> u32;
    /// N1: modelul vede `fereastra[..len-1]` și prezice `fereastra[1..]`; întoarce suma `−ln p(țintă)` (nați) pe
    /// ultimele `n` ținte.
    fn nati(&mut self, fereastra: &[u32], n: usize) -> f64;
}

/// `completeaza_rand`: argmax, cel mult `max_simboluri`, oprit când primul rând e complet; textul simbolurilor noi.
pub fn completeaza_rand<M: Model>(model: &mut M, inceput: &str, max_simboluri: usize) -> String {
    let ctx = model.context();
    let simboluri = model.codifica(if inceput.is_empty() { " " } else { inceput });
    let mut noi: Vec<u32> = Vec::new();
    for _ in 0..max_simboluri {
        let mut toate = simboluri.clone();
        toate.extend_from_slice(&noi);
        let start = toate.len().saturating_sub(ctx);
        noi.push(model.urmatorul(&toate[start..]));
        if gata_randul(&model.decodeaza(&noi)) {
            break;
        }
    }
    model.decodeaza(&noi)
}

/// Răspunsul tăiat la o întrebare de examen N2 / N4 (`raspunde` din `examen_ec1.py`).
pub fn raspunde<M: Model>(model: &mut M, intrebare: &str) -> String {
    let scris = completeaza_rand(model, &intrebarea(intrebare, ""), crate::SIMBOLURI_CHAT);
    String::from(taie(&scris))
}
