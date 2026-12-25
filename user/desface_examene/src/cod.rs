//! COD-1: `examene/cod/program/construieste.py` (+ `comun.aplica`, `PROMPT_MBPP`, `OPRIRI_*`), fără rularea testelor
//! autorilor (aceea rulează Python, în `ruleaza_teste.py` / `verifica_teste`). Ieșiri: `itemi_cod.jsonl`,
//! `generare_cod.jsonl`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::V;
use crate::py::{capete, Car};
use crate::{jsonl, py_str, rand, refuz, verifica_examen, Disc, Eroare, Jsonl, Rezultat, Scrie};

pub const FISIERE: [&str; 2] = ["cd1_humaneval.jsonl", "cd2_mbpp.jsonl"];
pub const DESFACUT: &str = "itemi_cod.jsonl";
pub const GENERARE: &str = "generare_cod.jsonl";
pub const OPRIRI_HUMANEVAL: [&str; 5] = ["\nclass", "\ndef", "\n#", "\nif", "\nprint"];
pub const OPRIRI_MBPP: [&str; 1] = ["[DONE]"];

fn e_cd1(it: &V) -> Result<bool, Eroare> {
    Ok(matches!(it.cheie("examen")?, V::Text(s) if s == "CD1"))
}

/// `prompt_de`.
pub fn prompt_de(it: &V) -> Result<String, Eroare> {
    if e_cd1(it)? {
        return Ok(String::from(it.cheie("prompt")?.text()?));
    }
    let text = py_str(it.cheie("text")?)?;
    let teste: Vec<&str> = it.cheie("teste")?.lista()?.iter().map(|t| t.text()).collect::<Result<_, _>>()?;
    Ok(format!(
        "You are an expert Python programmer, and here is your task: {} Your code should pass these tests:\n\n{}\n[BEGIN]\n",
        text,
        teste.join("\n")
    ))
}

/// `aplica(text, m)`: înlocuiește `m["vechi"]` cu `m["nou"]` la `m["poz"]` (indice Python, pe caractere); ValueError
/// dacă semnul vechi nu e acolo.
pub fn aplica(text: &str, m: &V) -> Result<String, Eroare> {
    let p = m.cheie("poz")?.intreg()?;
    let v = m.cheie("vechi")?.text()?;
    let c = Car::nou(text);
    let n = c.n();
    let lv = v.chars().count() as i64;
    let (a, b) = capete(Some(p), Some(p + lv), n);
    if c.felie(a, b) != v {
        return Err(Eroare::Python("ValueError"));
    }
    let nou = m.cheie("nou")?.text()?;
    let (_, pa) = capete(None, Some(p), n);
    let (pb, _) = capete(Some(p + lv), None, n);
    Ok(format!("{}{}{}", c.felie(0, pa), nou, c.felie(pb, n)))
}

/// `variante(it)`: soluția omului, apoi fiecare mutant.
pub fn variante(it: &V) -> Result<Vec<String>, Eroare> {
    let s = it.cheie("solutie")?.text()?;
    let mut r = alloc::vec![String::from(s)];
    for m in it.cheie("mutanti")?.lista()? {
        r.push(aplica(it.cheie("solutie")?.text()?, m)?);
    }
    Ok(r)
}

fn randuri(it: &V, iesire: &mut Jsonl) -> Result<(), Eroare> {
    let p = prompt_de(it)?;
    let id = py_str(it.cheie("id")?)?;
    for (j, s) in variante(it)?.into_iter().enumerate() {
        let conditie = if it.cheie("mutanti")?.adevarat() { "alegere" } else { "solutie" };
        iesire.rand(&rand([
            ("id", V::Text(format!("{}-v{}", id, j))),
            ("grup", it.cheie("id")?.clone()),
            ("examen", it.cheie("examen")?.clone()),
            ("format", V::t("brut")),
            ("conditie", V::t(conditie)),
            ("prompt", V::Text(p.clone())),
            ("raspuns", V::Text(s)),
            ("corect", V::Bool(j == 0)),
        ]))?;
    }
    Ok(())
}

fn sarcina(it: &V) -> Result<V, Eroare> {
    let id = it.cheie("id")?.clone();
    let examen = it.cheie("examen")?.clone();
    let prompt = prompt_de(it)?;
    let opriri: Vec<V> = if e_cd1(it)? {
        OPRIRI_HUMANEVAL.iter().map(|s| V::t(s)).collect()
    } else {
        OPRIRI_MBPP.iter().map(|s| V::t(s)).collect()
    };
    Ok(rand([("id", id), ("examen", examen), ("prompt", V::Text(prompt)), ("opriri", V::Lista(opriri))]))
}

/// `main()`. `verifica = false`: exact `construieste.py --fara-teste` (nicio sumă verificată). `verifica = true`: ce face
/// Python fără `--fara-teste`, **mai puțin rularea testelor** — sumele fișierelor din `MANIFEST.json` la început, sumele
/// celor două fișiere desfăcute la sfârșit, apoi „ok” (fără rândul „teste: …”, pe care îl scrie doar rularea testelor).
pub fn principal(disc: &dyn Disc, verifica: bool, scrie: &mut Scrie) -> Rezultat {
    let mut r = Rezultat { ecran: String::new(), fisiere: Vec::new(), iesire: Ok(0) };
    r.iesire = (|| {
        let man = if verifica && disc.citeste("MANIFEST.json").is_some() { Some(verifica_examen(disc)?) } else { None };
        let mut itemi = Vec::new();
        for f in FISIERE {
            itemi.extend(jsonl(disc, f)?);
        }
        let mut f = Jsonl::nou(DESFACUT, scrie);
        for it in &itemi {
            randuri(it, &mut f)?;
        }
        let g1 = f.gata();
        let mut f = Jsonl::nou(GENERARE, scrie);
        for it in &itemi {
            f.rand(&sarcina(it)?)?;
        }
        let g2 = f.gata();
        r.ecran.push_str(&format!("{}: {} rânduri; {}: {} sarcini\n", DESFACUT, g1.2, GENERARE, g2.2));
        r.fisiere.push(g1);
        r.fisiere.push(g2);
        if let Some(man) = man {
            for (nume, suma, _, _) in &r.fisiere {
                if !crate::egal_text(suma, man.cheie("desfacute")?.cheie(nume)?.cheie("sha256")?) {
                    return Err(refuz(format!("REFUZ: {} nu are suma din MANIFEST.json", nume)));
                }
            }
            r.ecran.push_str("ok\n");
        }
        Ok(0)
    })();
    r
}
