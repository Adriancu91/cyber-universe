//! Contextul lung (`examene/context/program/noteaza.py`, funcțiile `incarca` și `noteaza`): C1 (Belebele cu pasajul
//! aproape / departe), C2 (biți pe octet la 1.000 / 4.000 / 10.000 de octeți de context), C3 (nume reapărute departe).
//! Aici nota se scrie **fără** `sort_keys` și fără antet: ordinea cheilor e cea în care le pune Python.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::pyfmt::{dumps, repr_float_py, repr_lista, round_py, Js};
use crate::radical::sqrt;
use crate::{Biti, Eroare, Item};

/// `LUNGIMI_C1` și `CONTEXTE_C2` din `comun.py`.
pub const LUNGIMI_C1: [u32; 2] = [4_000, 10_000];
pub const CONTEXTE_C2: [u32; 3] = [1_000, 4_000, 10_000];

/// `incarca`: verificările după citire (id necunoscut, id lipsă, octeți, biți), în ordinea lor din Python.
/// (Id-ul dublu din răspunsuri îl prinde `comun::indexeaza`, cu același mesaj.)
pub fn verifica(itemi: &[Item], biti: &Biti) -> Result<(), Eroare> {
    let stiute: BTreeSet<&str> = itemi.iter().map(|i| i.id.as_str()).collect();
    let necunoscute: Vec<&str> = biti
        .keys()
        .map(String::as_str)
        .filter(|k| !stiute.contains(k))
        .collect();
    if !necunoscute.is_empty() {
        let primele: Vec<&str> = necunoscute.into_iter().take(3).collect();
        return Err(Eroare::Refuz(format!(
            "REFUZ: id-uri necunoscute: {}",
            repr_lista(&primele)
        )));
    }
    for i in itemi {
        let r = match biti.get(&i.id) {
            Some(r) => r,
            None => return Err(Eroare::Refuz(format!("REFUZ: lipsește id-ul {}", i.id))),
        };
        if r.octeti != i.octeti as i64 {
            return Err(Eroare::Refuz(format!(
                "REFUZ: {}: octeti={}, răspunsul are {}",
                i.id, r.octeti, i.octeti
            )));
        }
        if !r.biti.is_finite() || r.biti < 0.0 {
            return Err(Eroare::Refuz(format!(
                "REFUZ: {}: biti={}",
                i.id,
                repr_float_py(r.biti)
            )));
        }
    }
    Ok(())
}

/// `baza_grup`: la C1 grupul fără ultima bucată (`c1-0001-scurt` → `c1-0001`), la C2/C3 grupul întreg.
pub fn baza_grup(i: &Item) -> &str {
    if i.examen == "C1" {
        match i.grup.rfind('-') {
            Some(p) => &i.grup[..p],
            None => &i.grup,
        }
    } else {
        &i.grup
    }
}

fn camp<'a>(o: &'a [(String, Js)], k: &str) -> Option<&'a Js> {
    o.iter().find(|e| e.0 == k).map(|e| &e.1)
}

fn numar(o: &Js, k: &str) -> f64 {
    match o {
        Js::Obiect(v) => match camp(v, k) {
            Some(Js::Float(f)) => *f,
            _ => 0.0,
        },
        _ => 0.0,
    }
}

/// Nota contextului (obiectul `nota` din Python). `excluse` = grupurile de scurgeri (`baza_grup`).
pub fn noteaza(itemi: &[Item], biti: &Biti, excluse: &BTreeSet<String>) -> Result<Js, Eroare> {
    let itemi: Vec<&Item> = itemi
        .iter()
        .filter(|i| !excluse.contains(baza_grup(i)))
        .collect();
    // C1: grupurile, apoi pe fiecare condiție lista „a ales corect” (0 / 1).
    let mut grupuri: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for i in &itemi {
        if i.examen == "C1" {
            grupuri.entry(i.grup.as_str()).or_default().push(i);
        }
    }
    let mut pe_cond: BTreeMap<&str, (usize, usize)> = BTreeMap::new(); // (corecte, câte)
    for rand in grupuri.values_mut() {
        rand.sort_by_key(|i| i.varianta);
        let mut ales = 0usize;
        let mut cel_mai_mic = f64::INFINITY;
        for (v, i) in rand.iter().enumerate() {
            let r = &biti[&i.id];
            let bpb = r.biti / core::cmp::max(1, r.octeti) as f64;
            if v == 0 || bpb < cel_mai_mic {
                ales = v;
                cel_mai_mic = bpb;
            }
        }
        let c = pe_cond.entry(rand[0].conditie.as_str()).or_default();
        c.0 += rand[ales].corect as usize;
        c.1 += 1;
    }
    let mut c1: Vec<(String, Js)> = Vec::new();
    for (cond, (bune, n)) in &pe_cond {
        let p = *bune as f64 / *n as f64;
        c1.push((
            String::from(*cond),
            Js::Obiect(alloc::vec![
                (String::from("corecte"), Js::Float(round_py(p, 4))),
                (String::from("n"), Js::int(*n)),
                (
                    String::from("eroare_standard"),
                    Js::Float(round_py(sqrt(p * (1.0 - p) / *n as f64), 4))
                ),
            ]),
        ));
    }
    for k in LUNGIMI_C1 {
        let a = camp(&c1, &format!("aproape_{}", k)).cloned();
        let d = camp(&c1, &format!("departe_{}", k)).cloned();
        if let (Some(a), Some(d)) = (a, d) {
            let v = round_py(numar(&a, "corecte") - numar(&d, "corecte"), 4);
            c1.push((format!("pierdere_{}", k), Js::Float(v)));
        }
    }
    let mut parti: Vec<(String, Js)> = alloc::vec![(String::from("C1"), Js::Obiect(c1))];
    for ex in ["C2", "C3"] {
        let mut suma: BTreeMap<&str, (f64, i64)> = BTreeMap::new();
        for i in &itemi {
            if i.examen == ex {
                let r = &biti[&i.id];
                let s = suma.entry(i.conditie.as_str()).or_default();
                s.0 += r.biti;
                s.1 += r.octeti;
            }
        }
        let mut o: Vec<(String, Js)> = Vec::new();
        for (cond, (b, oc)) in &suma {
            if *oc == 0 {
                return Err(Eroare::Python("ZeroDivisionError"));
            }
            o.push((
                String::from(*cond),
                Js::Obiect(alloc::vec![
                    (String::from("bpb"), Js::Float(round_py(*b / *oc as f64, 4))),
                    (String::from("octeti"), Js::Int(*oc as i128)),
                ]),
            ));
        }
        let baza = camp(&o, &format!("k{}", CONTEXTE_C2[0])).cloned();
        if let Some(baza) = baza {
            for k in &CONTEXTE_C2[1..] {
                if let Some(x) = camp(&o, &format!("k{}", k)).cloned() {
                    let v = round_py(numar(&baza, "bpb") - numar(&x, "bpb"), 4);
                    o.push((format!("castig_{}", k), Js::Float(v)));
                }
            }
        }
        parti.push((String::from(ex), Js::Obiect(o)));
    }
    parti.push((String::from("grupuri_scoase"), Js::int(excluse.len())));
    Ok(Js::Obiect(parti))
}

/// Textul lui `nota.json`, identic la octet cu ce scrie `noteaza.py` (`json.dumps(nota, ensure_ascii=False, indent=1)`
/// + „\n”). Întâi verificările lui `incarca`, apoi nota.
pub fn nota_json(itemi: &[Item], biti: &Biti, excluse: &[String]) -> Result<String, Eroare> {
    verifica(itemi, biti)?;
    let ex = crate::comun::multime(excluse);
    let nota = noteaza(itemi, biti, &ex)?;
    let mut s = dumps(&nota, 1);
    s.push('\n');
    Ok(s)
}
