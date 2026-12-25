//! RAT-1: `examene/rationament/program/construieste.py` (+ `comun.prompt_intrebare`). Fișierul desfăcut: `itemi_rat.jsonl`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{egal_int, V};
use crate::py::{cifra, repr, spatiu, Car};
use crate::{jsonl, py_str, rand, refuz, verifica_examen, Disc, Eroare, Jsonl, Rezultat, Scrie};

pub const FISIERE: [&str; 4] = ["r1_piqa_ron.jsonl", "r2_gsm8k.jsonl", "r3_arc_easy.jsonl", "r3_arc_challenge.jsonl"];
pub const DESFACUT: &str = "itemi_rat.jsonl";

/// `calcule_din`: pentru fiecare potrivire a lui `=(\s*\$?)(-?\d[\d,]*(?:\.\d+)?)`, (indicele — în caractere — de
/// după „=”, textul grupurilor 1 + 2).
pub fn calcule_din(rezolvare: &str) -> Vec<(usize, String)> {
    let t = Car::nou(rezolvare);
    let n = t.n();
    let mut rez = Vec::new();
    let mut pos = 0;
    while pos < n {
        if t.c(pos) != '=' {
            pos += 1;
            continue;
        }
        let i = pos;
        let mut j = i + 1;
        while j < n && spatiu(t.c(j)) {
            j += 1;
        }
        if j < n && t.c(j) == '$' {
            j += 1;
        }
        let mut k = j;
        if k < n && t.c(k) == '-' {
            k += 1;
        }
        if k < n && cifra(t.c(k)) {
            k += 1;
            while k < n && (cifra(t.c(k)) || t.c(k) == ',') {
                k += 1;
            }
            if k + 1 < n && t.c(k) == '.' && cifra(t.c(k + 1)) {
                k += 2;
                while k < n && cifra(t.c(k)) {
                    k += 1;
                }
            }
            rez.push((i + 1, String::from(t.felie(i + 1, k))));
            pos = k;
        } else {
            pos = i + 1;
        }
    }
    rez
}

pub(crate) fn repr_v(v: &V) -> Result<String, Eroare> {
    match v {
        V::Text(s) => Ok(repr(s)),
        V::Int(_) | V::Bool(_) | V::Nul => py_str(v),
        _ => Err(Eroare::Python("nesuportat: repr")),
    }
}

fn prompt_intrebare(intrebare: &V) -> Result<String, Eroare> {
    Ok(format!("Întrebare: {}\nRăspuns:", py_str(intrebare)?))
}

fn sp(v: &V) -> Result<V, Eroare> {
    Ok(V::Text(format!(" {}", v.text()?)))
}

fn randuri(disc: &dyn Disc, iesire: &mut Jsonl) -> Result<(), Eroare> {
    for nume in FISIERE {
        for it in jsonl(disc, nume)? {
            let g = it.cheie("id")?;
            let ex = it.cheie("examen")?;
            let gs = py_str(g)?;
            let exs = match ex {
                V::Text(s) => s.as_str(),
                _ => "",
            };
            match exs {
                "R1" => {
                    for (k, v) in it.cheie("variante")?.lista()?.iter().enumerate() {
                        let prompt = it.cheie("prompt")?.clone();
                        let raspuns = sp(v)?;
                        let corect = egal_int(k as i64, it.cheie("corect")?);
                        iesire.rand(&rand([
                            ("id", V::Text(format!("{}-v{}", gs, k))),
                            ("grup", g.clone()),
                            ("examen", V::t("R1")),
                            ("conditie", V::t("varianta")),
                            ("format", V::t("brut")),
                            ("prompt", prompt),
                            ("raspuns", raspuns),
                            ("corect", V::Bool(corect)),
                        ]))?;
                    }
                }
                "R2" => {
                    let p = prompt_intrebare(it.cheie("intrebare")?)?;
                    let rez = it.cheie("rezolvare")?;
                    iesire.rand(&rand([
                        ("id", V::Text(format!("{}-rez", gs))),
                        ("grup", g.clone()),
                        ("examen", V::t("R2")),
                        ("conditie", V::t("rezolvare")),
                        ("format", V::t("intrebare")),
                        ("prompt", V::Text(p.clone())),
                        ("raspuns", sp(rez)?),
                        ("corect", V::Bool(true)),
                    ]))?;
                    for (k, v) in it.cheie("variante")?.lista()?.iter().enumerate() {
                        let raspuns = sp(v)?;
                        let corect = egal_int(k as i64, it.cheie("corect")?);
                        iesire.rand(&rand([
                            ("id", V::Text(format!("{}-v{}", gs, k))),
                            ("grup", g.clone()),
                            ("examen", V::t("R2")),
                            ("conditie", V::t("varianta")),
                            ("format", V::t("intrebare")),
                            ("prompt", V::Text(p.clone())),
                            ("raspuns", raspuns),
                            ("corect", V::Bool(corect)),
                        ]))?;
                    }
                    let rs = it.cheie("rezolvare")?.text()?;
                    let car = Car::nou(rs);
                    for (k, (unde, rezultat)) in calcule_din(rs).into_iter().enumerate() {
                        iesire.rand(&rand([
                            ("id", V::Text(format!("{}-c{}", gs, k))),
                            ("grup", g.clone()),
                            ("examen", V::t("R2")),
                            ("conditie", V::t("calcul")),
                            ("format", V::t("intrebare")),
                            ("prompt", V::Text(format!("{} {}", p, car.felie(0, unde)))),
                            ("raspuns", V::Text(rezultat)),
                            ("corect", V::Bool(true)),
                        ]))?;
                    }
                }
                "R3" => {
                    let p = prompt_intrebare(it.cheie("intrebare")?)?;
                    for (k, v) in it.cheie("variante")?.lista()?.iter().enumerate() {
                        let examen = format!("R3-{}", py_str(it.cheie("parte")?)?);
                        let raspuns = sp(v)?;
                        let corect = egal_int(k as i64, it.cheie("corect")?);
                        iesire.rand(&rand([
                            ("id", V::Text(format!("{}-v{}", gs, k))),
                            ("grup", g.clone()),
                            ("examen", V::Text(examen)),
                            ("conditie", V::t("varianta")),
                            ("format", V::t("intrebare")),
                            ("prompt", V::Text(p.clone())),
                            ("raspuns", raspuns),
                            ("corect", V::Bool(corect)),
                        ]))?;
                    }
                }
                _ => return Err(refuz(format!("REFUZ: examen necunoscut {} în {}", repr_v(ex)?, nume))),
            }
        }
    }
    Ok(())
}

/// `main()` cu `--examen <disc> --iesire …` (și `--fara-verificare` dacă `fara_verificare`).
pub fn principal(disc: &dyn Disc, fara_verificare: bool, scrie: &mut Scrie) -> Rezultat {
    let mut r = Rezultat { ecran: String::new(), fisiere: Vec::new(), iesire: Ok(0) };
    r.iesire = (|| {
        let man = if fara_verificare { None } else { Some(verifica_examen(disc)?) };
        let mut f = Jsonl::nou(DESFACUT, scrie);
        randuri(disc, &mut f)?;
        let (nume, suma, n, o) = f.gata();
        r.ecran.push_str(&format!("{}: {} rânduri, sha256 {}\n", DESFACUT, n, suma));
        r.fisiere.push((nume, suma.clone(), n, o));
        crate::verifica_desfacut(man.as_ref(), DESFACUT, &suma, n, &mut r.ecran)?;
        Ok(0)
    })();
    r
}
