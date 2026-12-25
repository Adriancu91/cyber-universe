//! Bucățile pe care cele patru programe le au la fel: intervalul Wilson, creditul la egalitate, verificarea răspunsurilor,
//! numărul variantei din id și antetul `"_"` al notei.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::pyfmt::{obiect, repr_float_py, repr_lista, round_py, Js};
use crate::radical::sqrt;
use crate::{Biti, Eroare, Item, Raspuns};

/// `wilson(k, n, z=1.96)`: intervalul de 95 % al unei proporții, capetele rotunjite la 4 zecimale.
pub fn wilson(k: f64, n: usize) -> Js {
    if n == 0 {
        return Js::Lista(alloc::vec![Js::Float(0.0), Js::Float(0.0)]);
    }
    let z = 1.96f64;
    let nf = n as f64;
    let p = k / nf;
    let c = (p + z * z / (2 * n) as f64) / (1.0 + z * z / nf);
    let d = z * sqrt(p * (1.0 - p) / nf + z * z / (4 * n * n) as f64) / (1.0 + z * z / nf);
    Js::Lista(alloc::vec![
        Js::Float(round_py(c - d, 4)),
        Js::Float(round_py(c + d, 4))
    ])
}

/// `credit(valori, corecte)`: câștigă toate variantele cu valoarea ≤ minim + 1e-12; creditul = câte dintre ele sunt
/// corecte / câte sunt. (La raționament Python scrie `1.0 / len` sau `0.0`: aceeași valoare, cu o singură corectă.)
pub fn credit(valori: &[f64], corecte: &[bool]) -> f64 {
    let mut m = valori[0];
    for &v in &valori[1..] {
        if v < m {
            m = v;
        }
    }
    let prag = m + 1e-12;
    let (mut castig, mut bune) = (0usize, 0usize);
    for (i, &v) in valori.iter().enumerate() {
        if v <= prag {
            castig += 1;
            if corecte[i] {
                bune += 1;
            }
        }
    }
    bune as f64 / castig as f64
}

/// Dicționarul răspunsurilor, ca în `main()`: un id de două ori → refuz.
pub fn indexeaza(raspunsuri: Vec<Raspuns>) -> Result<Biti, Eroare> {
    let mut b = Biti::new();
    for r in raspunsuri {
        if b.contains_key(&r.id) {
            return Err(Eroare::Refuz(format!(
                "REFUZ: id dublu în răspunsuri: {}",
                r.id
            )));
        }
        b.insert(r.id.clone(), r);
    }
    Ok(b)
}

/// Raționament, planificare, cod: aceleași id-uri în itemi și în răspunsuri (altfel cele mai mici 5 lipsă / în plus).
pub fn aceleasi_id(itemi: &[Item], biti: &Biti) -> Result<(), Eroare> {
    let ids: BTreeSet<&str> = itemi.iter().map(|r| r.id.as_str()).collect();
    let lipsa: Vec<&str> = ids
        .iter()
        .copied()
        .filter(|i| !biti.contains_key(*i))
        .take(5)
        .collect();
    let prisos: Vec<&str> = biti
        .keys()
        .map(String::as_str)
        .filter(|i| !ids.contains(i))
        .take(5)
        .collect();
    let toate_lipsa = ids.iter().any(|i| !biti.contains_key(*i));
    let toate_prisos = biti.keys().any(|i| !ids.contains(i.as_str()));
    if toate_lipsa || toate_prisos {
        return Err(Eroare::Refuz(format!(
            "REFUZ: id-urile nu se potrivesc (lipsă {}, în plus {})",
            repr_lista(&lipsa),
            repr_lista(&prisos)
        )));
    }
    Ok(())
}

/// Raționament, planificare, cod: octeții = lungimea răspunsului, biții finiți și ≥ 0.
pub fn verifica_rand(r: &Item, b: &Raspuns) -> Result<(), Eroare> {
    if b.octeti != r.octeti as i64 {
        return Err(Eroare::Refuz(format!(
            "REFUZ: {} are {} octeți, aștept {}",
            r.id, b.octeti, r.octeti
        )));
    }
    if !(b.biti.is_finite() && b.biti >= 0.0) {
        return Err(Eroare::Refuz(format!(
            "REFUZ: {} are biți nevalizi: {}",
            r.id,
            repr_float_py(b.biti)
        )));
    }
    Ok(())
}

/// `int(id.rsplit("-v", 1)[1])`: numărul variantei din id. Fără „-v” → `IndexError`; fără număr → `ValueError`.
/// (`int()` din Python primește și spații la capete, semn și „_” între cifre; cifrele ne-ASCII nu apar în id-uri.)
pub fn numar_varianta(id: &str) -> Result<i64, Eroare> {
    let coada = match id.rfind("-v") {
        Some(p) => &id[p + 2..],
        None => return Err(Eroare::Python("IndexError")),
    };
    intreg_py(coada).ok_or(Eroare::Python("ValueError"))
}

fn intreg_py(s: &str) -> Option<i64> {
    let s = s.trim_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
    let (neg, cifre) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let b = cifre.as_bytes();
    if b.is_empty() || b[0] == b'_' || b[b.len() - 1] == b'_' {
        return None;
    }
    let mut v: i64 = 0;
    let mut sub = false;
    for &c in b {
        if c == b'_' {
            if sub {
                return None;
            }
            sub = true;
            continue;
        }
        sub = false;
        if !c.is_ascii_digit() {
            return None;
        }
        v = v.checked_mul(10)?.checked_add((c - b'0') as i64)?;
    }
    Some(if neg { -v } else { v })
}

/// `biti / octeti` din Python (float / int): la 0 octeți → `ZeroDivisionError`.
pub fn pe_octet(biti: f64, octeti: i64) -> Result<f64, Eroare> {
    if octeti == 0 {
        return Err(Eroare::Python("ZeroDivisionError"));
    }
    Ok(biti / octeti as f64)
}

/// Sumele unei părți cu alegere (`pe_parte[parte]` din Python).
#[derive(Debug, Clone, Copy, Default)]
pub struct Parte {
    pub n: usize,
    pub acc_norm: f64,
    pub acc_brut: f64,
    pub sansa: f64,
}

impl Parte {
    pub fn valoare(&self, cheie: &str) -> f64 {
        match cheie {
            "acc_norm" => self.acc_norm,
            "acc_brut" => self.acc_brut,
            _ => self.sansa,
        }
    }

    /// Obiectul notei unei părți; `peste_sansa` doar la planificare și cod.
    pub fn nota(&self, principala: &'static str, cu_peste: bool) -> Js {
        let n = self.n as f64;
        let k = self.valoare(principala);
        let mut o = alloc::vec![
            (String::from("n"), Js::int(self.n)),
            (
                String::from("acc_norm"),
                Js::Float(round_py(self.acc_norm / n, 4))
            ),
            (
                String::from("acc_brut"),
                Js::Float(round_py(self.acc_brut / n, 4))
            ),
            (
                String::from("sansa"),
                Js::Float(round_py(self.sansa / n, 4))
            ),
        ];
        if cu_peste {
            o.push((
                String::from("peste_sansa"),
                Js::Float(round_py((k - self.sansa) / n, 4)),
            ));
        }
        o.push((String::from("interval_95_principala"), wilson(k, self.n)));
        o.push((String::from("principala"), Js::text(principala)));
        Js::Obiect(o)
    }
}

/// `round(b / o, 6) if o else None`.
pub fn bpb_sau_nul(biti: f64, octeti: i64) -> Js {
    if octeti == 0 {
        Js::Nul
    } else {
        Js::Float(round_py(biti / octeti as f64, 6))
    }
}

/// Antetul `"_"` pe care `main()` îl pune la raționament, planificare și cod (din `MANIFEST.json` și linia de comandă):
/// `examen` = `man["nume"]`, `sha256_itemi` = `man["desfacute"][DESFACUT]["sha256"]`, `excluse` = câte grupuri distincte
/// are lista de scurgeri, `raspunsuri` = numele fișierului de biți (fără dosar).
#[derive(Debug, Clone)]
pub struct Antet {
    pub examen: String,
    pub sha256_itemi: String,
    pub excluse: usize,
    pub raspunsuri: String,
}

impl Antet {
    pub fn js(&self) -> Js {
        obiect([
            ("examen", Js::text(&self.examen)),
            ("sha256_itemi", Js::text(&self.sha256_itemi)),
            ("excluse", Js::int(self.excluse)),
            ("raspunsuri", Js::text(&self.raspunsuri)),
        ])
    }
}

/// `json.dumps(nota, ensure_ascii=False, indent=1, sort_keys=True) + "\n"`, cu antetul `"_"` adăugat (dacă e dat).
pub fn scrie_sortat(mut nota: Js, antet: Option<&Antet>) -> String {
    if let (Some(a), Js::Obiect(o)) = (antet, &mut nota) {
        o.retain(|(k, _)| k != "_");
        o.push((String::from("_"), a.js()));
    }
    nota.sorteaza();
    let mut s = crate::pyfmt::dumps(&nota, 1);
    s.push('\n');
    s
}

/// Lista de scurgeri (`json["excluse"]`) ca mulțime, cum o face `set(...)`.
pub fn multime(excluse: &[String]) -> BTreeSet<String> {
    excluse.iter().cloned().collect()
}
