//! N3: examenul de calcule (`examen_calcule.noteaza`, /200), REGULI-NOTARE §10.

use crate::note::{Examen, Pereche};
use crate::numere::{corect_calcul, numere_din};
use crate::text::are_nu_scrie;
use crate::Eroare;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// `examen_calcule.corect(p, raspuns)`: a, b și rezultatul trebuie să existe în pereche.
pub fn corect_n3(p: &Pereche, raspuns: &str) -> Result<bool, Eroare> {
    let lipsa = |c: &str| Eroare::CheieLipsa(format!("{}: {}", p.id, c));
    let a = p.a.ok_or_else(|| lipsa("a"))?;
    let b = p.b.ok_or_else(|| lipsa("b"))?;
    let r = p.rezultat.ok_or_else(|| lipsa("rezultat"))?;
    Ok(corect_calcul(a, b, r, raspuns))
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotaCalcule {
    pub total: usize,
    pub total_din: usize,
    /// (`operatie`, `"<corecte>/<toate>"`), în ordinea primei apariții (ca dicționarul din Python, nesortat).
    pub pe_operatie: Vec<(String, String)>,
    /// (`formulare`, `"<corecte>/<toate>"`), în ordinea primei apariții.
    pub pe_formulare: Vec<(String, String)>,
    pub nu_scrie_in_text: usize,
    pub fara_niciun_numar: usize,
}

fn numara(v: &mut Vec<(String, usize, usize)>, k: &str, ok: bool) {
    let i = match v.iter().position(|e| e.0 == k) {
        Some(i) => i,
        None => {
            v.push((String::from(k), 0, 0));
            v.len() - 1
        }
    };
    v[i].2 += 1;
    if ok {
        v[i].1 += 1;
    }
}

fn ca_text(v: Vec<(String, usize, usize)>) -> Vec<(String, String)> {
    v.into_iter().map(|(k, c, t)| (k, format!("{}/{}", c, t))).collect()
}

/// N3. `raspuns(id)` = răspunsul tăiat al modelului; lipsă → `""`. `total` = suma pe operații.
pub fn noteaza_calcule<'a>(ex: &Examen, raspuns: impl Fn(&str) -> Option<&'a str>) -> Result<NotaCalcule, Eroare> {
    let mut pe_op: Vec<(String, usize, usize)> = Vec::new();
    let mut pe_f: Vec<(String, usize, usize)> = Vec::new();
    for p in &ex.perechi {
        let ok = corect_n3(p, raspuns(&p.id).unwrap_or(""))?;
        numara(&mut pe_op, &p.operatie, ok);
        numara(&mut pe_f, &p.formulare, ok);
    }
    let total = pe_op.iter().map(|e| e.1).sum();
    let r = |p: &Pereche| raspuns(&p.id).unwrap_or("");
    Ok(NotaCalcule {
        total,
        total_din: ex.perechi.len(),
        pe_operatie: ca_text(pe_op),
        pe_formulare: ca_text(pe_f),
        nu_scrie_in_text: ex.perechi.iter().filter(|p| are_nu_scrie(r(p))).count(),
        fara_niciun_numar: ex.perechi.iter().filter(|p| numere_din(r(p)).is_empty()).count(),
    })
}
