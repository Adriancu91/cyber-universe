//! PLAN-1 (`examene/planificare/program/noteaza.py`, funcția `noteaza`): PL1 (următorul pas, ordinea, pașii) și PL2
//! (drumul în lumea blocurilor, primul pas).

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
        "PL1-urmator" => "acc_norm",
        "PL1-ordine" => "acc_brut",
        "PL1-pasi" => "bpb_pasi",
        "PL2-drum" => "acc_norm",
        "PL2-start" => "acc_norm",
        _ => return None,
    })
}

/// `item_de(id)`: primele două bucăți despărțite de „-” (`pl1-0007-u3-v1` → `pl1-0007`).
pub fn item_de(id: &str) -> &str {
    let mut it = id.match_indices('-');
    match (it.next(), it.next()) {
        (Some(_), Some((p, _))) => &id[..p],
        _ => id,
    }
}

/// Nota PLAN-1 (obiectul `nota` din Python, înainte de antet). `excluse` = itemii scoși (`pl1-NNNN` / `pl2-NNNN`).
pub fn noteaza(itemi: &[Item], biti: &Biti, excluse: &BTreeSet<String>) -> Result<Js, Eroare> {
    aceleasi_id(itemi, biti)?;
    let mut alegeri: BTreeMap<(&'static str, String), Vec<(&Item, f64, i64)>> = BTreeMap::new();
    let mut pasi = (0.0f64, 0i64, 0usize);
    for r in itemi {
        let b = &biti[&r.id];
        verifica_rand(r, b)?;
        if excluse.contains(item_de(&r.id)) {
            continue;
        }
        let v = (r, b.biti, b.octeti);
        match r.conditie.as_str() {
            "pas" => {
                pasi.0 += b.biti;
                pasi.1 += b.octeti;
                pasi.2 += 1;
            }
            "urmator" => alegeri
                .entry(("PL1-urmator", r.grup.clone()))
                .or_default()
                .push(v),
            "ordine" => alegeri
                .entry(("PL1-ordine", r.grup.clone()))
                .or_default()
                .push(v),
            _ => {
                alegeri
                    .entry(("PL2-drum", r.grup.clone()))
                    .or_default()
                    .push(v);
                if r.start {
                    alegeri
                        .entry(("PL2-start", r.grup.clone()))
                        .or_default()
                        .push(v);
                }
            }
        }
    }
    let mut pe_parte: BTreeMap<&'static str, Parte> = BTreeMap::new();
    for ((parte, g), lista) in &alegeri {
        let mut var: Vec<(i64, bool, f64, i64)> = Vec::with_capacity(lista.len());
        for (r, bt, oc) in lista {
            var.push((numar_varianta(&r.id)?, r.corect, *bt, *oc));
        }
        var.sort_by_key(|v| v.0);
        let corecte: Vec<bool> = var.iter().map(|v| v.1).collect();
        let k = corecte.iter().filter(|c| **c).count();
        if !(0 < k && k < var.len()) || (parte.starts_with("PL1") && k != 1) {
            return Err(Eroare::Refuz(format!(
                "REFUZ: grupul {} are {} variante corecte din {}",
                g,
                k,
                var.len()
            )));
        }
        let mut norm = Vec::with_capacity(var.len());
        for v in &var {
            norm.push(pe_octet(v.2, v.3)?);
        }
        let brut: Vec<f64> = var.iter().map(|v| v.2).collect();
        let s = pe_parte.entry(parte).or_default();
        s.n += 1;
        s.acc_norm += credit(&norm, &corecte);
        s.acc_brut += credit(&brut, &corecte);
        s.sansa += k as f64 / var.len() as f64;
    }
    let mut nota: Vec<(String, Js)> = Vec::new();
    for (parte, s) in &pe_parte {
        let pr = principala(parte).ok_or(Eroare::Python("KeyError"))?;
        nota.push((String::from(*parte), s.nota(pr, true)));
    }
    nota.push((
        String::from("PL1-pasi"),
        Js::Obiect(alloc::vec![
            (String::from("n"), Js::int(pasi.2)),
            (String::from("bpb_pasi"), bpb_sau_nul(pasi.0, pasi.1)),
            (String::from("octeti"), Js::Int(pasi.1 as i128)),
            (String::from("principala"), Js::text("bpb_pasi")),
        ]),
    ));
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
