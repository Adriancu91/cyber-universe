//! N2 (`examen_chat.noteaza`) și N4 (`examen_formulari.noteaza`), REGULI-NOTARE §6–§7.

use crate::numere::corect_calcul;
use crate::potrivire::{contine_norm, norm};
use crate::text::are_nu_scrie;
use crate::Eroare;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// O pereche de examen, doar câmpurile pe care le folosește notarea.
#[derive(Debug, Clone, Default)]
pub struct Pereche {
    pub id: String,
    /// N2: `a` / `b` / `c`; N4: `calcul` / `social`.
    pub parte: String,
    pub categorie: String,
    /// N2 partea `a`.
    pub cheie: Option<String>,
    /// N4 calcule.
    pub a: Option<i64>,
    pub b: Option<i64>,
    pub rezultat: Option<i64>,
    /// N3: `operatie` (adunare / scadere / …) și `formulare` (noua / generator).
    pub operatie: String,
    pub formulare: String,
    /// Textul întrebării (intră în raport și în fișierul celor 20 de răspunsuri).
    pub intrebare: String,
}

/// Un examen: perechile, în ordinea din fișier, și `cuvinte_cheie` (categorie → expresii).
#[derive(Debug, Clone, Default)]
pub struct Examen {
    pub perechi: Vec<Pereche>,
    pub cuvinte_cheie: BTreeMap<String, Vec<String>>,
}

impl Examen {
    fn cuvinte(&self, categorie: &str) -> Result<&Vec<String>, Eroare> {
        self.cuvinte_cheie
            .get(categorie)
            .ok_or_else(|| Eroare::CheieLipsa(format!("cuvinte_cheie[{}]", categorie)))
    }
}

fn oricare(r_norm: &str, expresii: &[String]) -> bool {
    expresii.iter().any(|k| contine_norm(r_norm, &norm(k)))
}

/// `examen_chat.corect`: `Some(bool)` pentru `a` / `b`, `None` pentru restul (nu se notează).
pub fn corect_chat(ex: &Examen, p: &Pereche, raspuns: &str) -> Result<Option<bool>, Eroare> {
    match p.parte.as_str() {
        "a" => {
            let cheie = p.cheie.as_deref().ok_or_else(|| Eroare::CheieLipsa(format!("{}: cheie", p.id)))?;
            Ok(Some(contine_norm(&norm(raspuns), &norm(cheie))))
        }
        "b" => Ok(Some(oricare(&norm(raspuns), ex.cuvinte(&p.categorie)?))),
        _ => Ok(None),
    }
}

/// `examen_formulari.corect`: calcul ca `examen_calcule.corect`, orice altceva ca partea (b) de la chat.
pub fn corect_formulari(ex: &Examen, p: &Pereche, raspuns: &str) -> Result<bool, Eroare> {
    if p.parte == "calcul" {
        let lipsa = |c: &str| Eroare::CheieLipsa(format!("{}: {}", p.id, c));
        let a = p.a.ok_or_else(|| lipsa("a"))?;
        let b = p.b.ok_or_else(|| lipsa("b"))?;
        let r = p.rezultat.ok_or_else(|| lipsa("rezultat"))?;
        return Ok(corect_calcul(a, b, r, raspuns));
    }
    Ok(oricare(&norm(raspuns), ex.cuvinte(&p.categorie)?))
}

fn pe_categorie(m: BTreeMap<String, (usize, usize)>) -> Vec<(String, String)> {
    m.into_iter().map(|(k, (c, t))| (k, format!("{}/{}", c, t))).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotaChat {
    pub a: usize,
    pub a_din: usize,
    pub b: usize,
    pub b_din: usize,
    pub total: usize,
    pub total_din: usize,
    /// (`<parte>_<categorie>`, `"<corecte>/<toate>"`), sortat.
    pub pe_categorie: Vec<(String, String)>,
    pub nu_scrie_pe_nedrept: usize,
}

/// N2. `raspuns(id)` = răspunsul tăiat al modelului; lipsă → `""`.
pub fn noteaza_chat<'a>(ex: &Examen, raspuns: impl Fn(&str) -> Option<&'a str>) -> Result<NotaChat, Eroare> {
    let (mut a, mut b) = (0, 0);
    let mut pe: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for p in &ex.perechi {
        let r = raspuns(&p.id).unwrap_or("");
        let Some(ok) = corect_chat(ex, p, r)? else { continue };
        let e = pe.entry(format!("{}_{}", p.parte, p.categorie)).or_insert((0, 0));
        e.1 += 1;
        if ok {
            e.0 += 1;
            if p.parte == "a" {
                a += 1;
            }
            if p.parte == "b" {
                b += 1;
            }
        }
    }
    let n_a = ex.perechi.iter().filter(|p| p.parte == "a").count();
    let n_b = ex.perechi.iter().filter(|p| p.parte == "b").count();
    let nu = ex
        .perechi
        .iter()
        .filter(|p| (p.parte == "a" || p.parte == "b") && are_nu_scrie(raspuns(&p.id).unwrap_or("")))
        .count();
    Ok(NotaChat {
        a,
        a_din: n_a,
        b,
        b_din: n_b,
        total: a + b,
        total_din: n_a + n_b,
        pe_categorie: pe_categorie(pe),
        nu_scrie_pe_nedrept: nu,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotaFormulari {
    pub total: usize,
    pub total_din: usize,
    pub calcule: usize,
    pub calcule_din: usize,
    pub sociale: usize,
    pub sociale_din: usize,
    pub pe_categorie: Vec<(String, String)>,
    pub nu_scrie_in_text: usize,
}

impl NotaFormulari {
    /// `procent = round(100 * total / total_din, 2)` (împărțirea lui Python pe întregi e rotunjită corect, ca în f64).
    pub fn procent(&self) -> f64 {
        crate::pyfmt::round_py((100 * self.total) as f64 / self.total_din as f64, 2)
    }
}

/// N4. `raspuns(id)` = răspunsul tăiat al modelului; lipsă → `""`.
pub fn noteaza_formulari<'a>(ex: &Examen, raspuns: impl Fn(&str) -> Option<&'a str>) -> Result<NotaFormulari, Eroare> {
    let (mut calc, mut soc) = (0, 0);
    let mut pe: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for p in &ex.perechi {
        let ok = corect_formulari(ex, p, raspuns(&p.id).unwrap_or(""))?;
        let e = pe.entry(format!("{}_{}", p.parte, p.categorie)).or_insert((0, 0));
        e.1 += 1;
        if ok {
            e.0 += 1;
            if p.parte == "calcul" {
                calc += 1;
            }
            if p.parte == "social" {
                soc += 1;
            }
        }
    }
    let nu = ex.perechi.iter().filter(|p| are_nu_scrie(raspuns(&p.id).unwrap_or(""))).count();
    Ok(NotaFormulari {
        total: calc + soc,
        total_din: ex.perechi.len(),
        calcule: calc,
        calcule_din: ex.perechi.iter().filter(|p| p.parte == "calcul").count(),
        sociale: soc,
        sociale_din: ex.perechi.iter().filter(|p| p.parte == "social").count(),
        pe_categorie: pe_categorie(pe),
        nu_scrie_in_text: nu,
    })
}
