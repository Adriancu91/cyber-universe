//! N1 `conv_bpb`: biți pe octet doar pe răspunsuri (REGULI-NOTARE §5).

use crate::model::Model;
use crate::text::strip;
use crate::Eroare;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// O înregistrare din `conv_tinut_deoparte.jsonl` (câmpurile folosite).
#[derive(Debug, Clone, Default)]
pub struct InregistrareN1 {
    pub id: String,
    pub fel: String,
    pub prompt: String,
    pub raspuns: String,
}

/// Partea notată: `" " + raspuns.strip()`.
pub fn partea_notata(raspuns: &str) -> String {
    format!(" {}", strip(raspuns))
}

/// `simboluri_notate`: fereastra (cel mult `context + 1` simboluri, tăiată din stânga) și câte de la coadă sunt ale
/// răspunsului. `codifica` = tokenizerul modelului.
pub fn simboluri_notate(
    codifica: impl Fn(&str) -> Vec<u32>,
    p: &InregistrareN1,
    context: usize,
) -> Result<(Vec<u32>, usize), Eroare> {
    let a = codifica(&partea_notata(&p.raspuns));
    if a.len() > context {
        return Err(Eroare::RaspunsPreaLung { id: p.id.clone(), simboluri: a.len() });
    }
    let mut ids = codifica(&p.prompt);
    let n = a.len();
    ids.extend(a);
    let start = ids.len().saturating_sub(context + 1);
    Ok((ids.split_off(start), n))
}

/// Adunarea lui Python 3.12+ (`sum()` pe numere cu virgulă: compensarea Neumaier).
pub fn suma_python(valori: impl IntoIterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for x in valori {
        let t = s + x;
        if abs(s) >= abs(x) {
            c += (s - t) + x;
        } else {
            c += (x - t) + s;
        }
        s = t;
    }
    if c != 0.0 && c.is_finite() {
        s += c;
    }
    s
}

fn abs(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & !(1u64 << 63))
}

/// Biții și octeții adunați pe fel, în ordinea primei apariții (ca dicționarul din Python).
#[derive(Debug, Clone, Default)]
pub struct Acumulator {
    pe_fel: Vec<(String, f64, usize)>,
    inregistrari: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotaN1 {
    pub conv_bpb: f64,
    pub octeti: usize,
    pub inregistrari: usize,
    /// (fel, conv_bpb, octeți), în ordinea primei apariții.
    pub pe_fel: Vec<(String, f64, usize)>,
}

impl Acumulator {
    /// O înregistrare: nații primiți de la model (suma −ln p pe simbolurile răspunsului) și octeții părții notate.
    pub fn adauga_nati(&mut self, fel: &str, nati: f64, octeti: usize) {
        self.adauga_biti(fel, nati / core::f64::consts::LN_2, octeti)
    }

    pub fn adauga_biti(&mut self, fel: &str, biti: f64, octeti: usize) {
        self.inregistrari += 1;
        if let Some(e) = self.pe_fel.iter_mut().find(|e| e.0 == fel) {
            e.1 += biti;
            e.2 += octeti;
        } else {
            self.pe_fel.push((String::from(fel), biti, octeti));
        }
    }

    pub fn nota(&self) -> NotaN1 {
        let biti = suma_python(self.pe_fel.iter().map(|e| e.1));
        let octeti: usize = self.pe_fel.iter().map(|e| e.2).sum();
        NotaN1 {
            conv_bpb: biti / octeti as f64,
            octeti,
            inregistrari: self.inregistrari,
            pe_fel: self.pe_fel.iter().map(|e| (e.0.clone(), e.1 / e.2 as f64, e.2)).collect(),
        }
    }
}

/// N1 pe un set: pentru fiecare înregistrare, fereastra → modelul dă nații → biți; apoi biți / octeți.
pub fn conv_bpb<M: Model>(model: &mut M, perechi: &[InregistrareN1]) -> Result<NotaN1, Eroare> {
    let mut acc = Acumulator::default();
    let ctx = model.context();
    for p in perechi {
        let (ids, n) = simboluri_notate(|s| model.codifica(s), p, ctx)?;
        // ținte = ids[1..]; se notează ultimele n (mai puține doar dacă promptul e gol, ca `y[-n:]` în Python)
        let n_tinte = n.min(ids.len().saturating_sub(1));
        let nati = model.nati(&ids, n_tinte);
        acc.adauga_nati(&p.fel, nati, partea_notata(&p.raspuns).len());
    }
    Ok(acc.nota())
}
