//! COD-1 (`examene/cod/program/noteaza.py`, funcția `noteaza`): `bpb_solutie` (biți pe octet pe soluțiile omului) și
//! alegerea între soluția omului (`-v0`) și mutanții ei. Rularea testelor (`ruleaza_teste.py`) NU e aici.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::comun::{
    aceleasi_id, bpb_sau_nul, credit, numar_varianta, pe_octet, verifica_rand, Antet, Parte,
};
use crate::pyfmt::Js;
use crate::{Biti, Eroare, Item};

/// `PRINCIPALA` (fixată înainte de orice notare).
pub fn principala(parte: &str) -> Option<&'static str> {
    Some(match parte {
        "CD-alegere" | "CD1-alegere" | "CD2-alegere" => "acc_norm",
        "CD-solutie" | "CD1-solutie" | "CD2-solutie" => "bpb_solutie",
        _ => return None,
    })
}

/// Nota COD-1 (obiectul `nota` din Python, înainte de antet). `excluse` = problemele scoase (`grup`).
pub fn noteaza(itemi: &[Item], biti: &Biti, excluse: &BTreeSet<String>) -> Result<Js, Eroare> {
    aceleasi_id(itemi, biti)?;
    let mut grupuri: BTreeMap<&str, Vec<(&Item, f64, i64)>> = BTreeMap::new();
    let mut sol: BTreeMap<String, (f64, i64, usize)> = BTreeMap::new();
    for r in itemi {
        let b = &biti[&r.id];
        verifica_rand(r, b)?;
        if excluse.contains(&r.grup) {
            continue;
        }
        if r.corect {
            for parte in [String::from("CD-solutie"), format!("{}-solutie", r.examen)] {
                let s = sol.entry(parte).or_default();
                s.0 += b.biti;
                s.1 += b.octeti;
                s.2 += 1;
            }
        }
        if r.conditie == "alegere" {
            grupuri
                .entry(r.grup.as_str())
                .or_default()
                .push((r, b.biti, b.octeti));
        }
    }
    let mut pe_parte: BTreeMap<String, Parte> = BTreeMap::new();
    for (g, lista) in &grupuri {
        let mut var: Vec<(i64, &Item, f64, i64)> = Vec::with_capacity(lista.len());
        for (r, bt, oc) in lista {
            var.push((numar_varianta(&r.id)?, *r, *bt, *oc));
        }
        var.sort_by_key(|v| v.0);
        let corecte: Vec<bool> = var.iter().map(|v| v.1.corect).collect();
        let doar_v0 = !corecte.is_empty() && corecte[0] && corecte[1..].iter().all(|c| !c);
        if !doar_v0 || var.len() < 2 {
            return Err(Eroare::Refuz(format!(
                "REFUZ: grupul {} nu are exact o variantă corectă (v0) și măcar una greșită",
                g
            )));
        }
        for parte in [
            String::from("CD-alegere"),
            format!("{}-alegere", var[0].1.examen),
        ] {
            let mut norm = Vec::with_capacity(var.len());
            for v in &var {
                norm.push(pe_octet(v.2, v.3)?);
            }
            let brut: Vec<f64> = var.iter().map(|v| v.2).collect();
            let s = pe_parte.entry(parte).or_default();
            s.n += 1;
            s.acc_norm += credit(&norm, &corecte);
            s.acc_brut += credit(&brut, &corecte);
            s.sansa += 1.0 / var.len() as f64;
        }
    }
    let mut nota: Vec<(String, Js)> = Vec::new();
    for (parte, s) in &pe_parte {
        let pr = principala(parte).ok_or(Eroare::Python("KeyError"))?;
        nota.push((parte.clone(), s.nota(pr, true)));
    }
    for (parte, (bt, oc, n)) in &sol {
        let pr = principala(parte).ok_or(Eroare::Python("KeyError"))?;
        nota.retain(|(k, _)| k != parte);
        nota.push((
            parte.clone(),
            Js::Obiect(alloc::vec![
                (String::from("n"), Js::int(*n)),
                (String::from("bpb_solutie"), bpb_sau_nul(*bt, *oc)),
                (String::from("octeti"), Js::Int(*oc as i128)),
                (String::from("principala"), Js::text(pr)),
            ]),
        ));
    }
    Ok(Js::Obiect(nota))
}

/// Textul lui `nota.json` (cu antetul `"_"`), identic la octet cu ce scrie `noteaza.py`.
pub fn nota_json(
    itemi: &[Item],
    biti: &Biti,
    excluse: &[String],
    antet: &Antet,
) -> Result<String, Eroare> {
    let ex = crate::comun::multime(excluse);
    let nota = noteaza(itemi, biti, &ex)?;
    let mut a = antet.clone();
    a.excluse = ex.len();
    Ok(crate::comun::scrie_sortat(nota, Some(&a)))
}
