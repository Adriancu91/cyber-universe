//! RAT-1 (`examene/rationament/program/noteaza.py`, funcția `noteaza`): R1, R2 (rezolvare, calcule, variante), R3.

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
        "R1" => "acc_norm",
        "R2" => "bpb_calcule",
        "R2-variante" => "acc_brut",
        "R3-easy" => "acc_norm",
        "R3-challenge" => "acc_norm",
        _ => return None,
    })
}

struct Var {
    nr: i64,
    corect: bool,
    biti: f64,
    octeti: i64,
}

/// Nota RAT-1 (obiectul `nota` din Python, înainte de antet). `excluse` = grupurile scoase la scurgeri.
pub fn noteaza(itemi: &[Item], biti: &Biti, excluse: &BTreeSet<String>) -> Result<Js, Eroare> {
    aceleasi_id(itemi, biti)?;
    let mut alegeri: BTreeMap<(String, String), Vec<(&Item, f64, i64)>> = BTreeMap::new();
    // biți, octeți, rânduri
    let mut rez = (0.0f64, 0i64, 0usize);
    let mut calc = (0.0f64, 0i64, 0usize);
    for r in itemi {
        let b = &biti[&r.id];
        verifica_rand(r, b)?;
        if excluse.contains(&r.grup) {
            continue;
        }
        let s = match r.conditie.as_str() {
            "rezolvare" => Some(&mut rez),
            "calcul" => Some(&mut calc),
            _ => None,
        };
        if let Some(s) = s {
            s.0 += b.biti;
            s.1 += b.octeti;
            s.2 += 1;
        } else {
            let parte = if r.examen == "R2" {
                String::from("R2-variante")
            } else {
                r.examen.clone()
            };
            alegeri
                .entry((parte, r.grup.clone()))
                .or_default()
                .push((r, b.biti, b.octeti));
        }
    }
    let mut pe_parte: BTreeMap<String, Parte> = BTreeMap::new();
    for ((parte, g), lista) in &alegeri {
        let mut var = Vec::with_capacity(lista.len());
        for (r, bt, oc) in lista {
            var.push(Var {
                nr: numar_varianta(&r.id)?,
                corect: r.corect,
                biti: *bt,
                octeti: *oc,
            });
        }
        var.sort_by_key(|v| v.nr); // sortare stabilă, ca `list.sort`
        let k = var.iter().filter(|v| v.corect).count();
        if k != 1 {
            return Err(Eroare::Refuz(format!(
                "REFUZ: grupul {} are {} variante corecte",
                g, k
            )));
        }
        let corecte: Vec<bool> = var.iter().map(|v| v.corect).collect();
        let mut norm = Vec::with_capacity(var.len());
        for v in &var {
            norm.push(pe_octet(v.biti, v.octeti)?);
        }
        let brut: Vec<f64> = var.iter().map(|v| v.biti).collect();
        let s = pe_parte.entry(parte.clone()).or_default();
        s.n += 1;
        s.acc_norm += credit(&norm, &corecte);
        s.acc_brut += credit(&brut, &corecte);
        s.sansa += 1.0 / var.len() as f64;
    }
    let mut nota: Vec<(String, Js)> = Vec::new();
    for (parte, s) in &pe_parte {
        let pr = principala(parte).ok_or(Eroare::Python("KeyError"))?;
        nota.push((parte.clone(), s.nota(pr, false)));
    }
    let r2 = Js::Obiect(alloc::vec![
        (String::from("n"), Js::int(rez.2)),
        (String::from("bpb_rezolvare"), bpb_sau_nul(rez.0, rez.1)),
        (String::from("octeti_rezolvare"), Js::Int(rez.1 as i128)),
        (String::from("calcule"), Js::int(calc.2)),
        (String::from("bpb_calcule"), bpb_sau_nul(calc.0, calc.1)),
        (String::from("octeti_calcule"), Js::Int(calc.1 as i128)),
        (String::from("principala"), Js::text("bpb_calcule")),
    ]);
    nota.retain(|(k, _)| k != "R2");
    nota.push((String::from("R2"), r2));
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
