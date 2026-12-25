//! PLAN-1: `examene/planificare/program/construieste.py`, cu `comun` (antetul rețetei, pașii numerotați, lumea cu blocuri:
//! citirea enunțului, acțiunile, căutarea în lățime) și `aduna.decizii`. Fișierul desfăcut: `itemi_plan.jsonl`.

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{egal, egal_int, V};
use crate::py::{cuvant, repr, strip, Car};
use crate::rationament::repr_v;
use crate::{jsonl, py_str, rand, refuz, verifica_examen, Disc, Eroare, Jsonl, Rezultat, Scrie};

pub const FISIERE: [&str; 2] = ["pl1_retete.jsonl", "pl2_blocuri.jsonl"];
pub const DESFACUT: &str = "itemi_plan.jsonl";
const CULORI: [&str; 12] =
    ["red", "blue", "orange", "yellow", "white", "magenta", "black", "cyan", "green", "violet", "silver", "gold"];
const VAL: Eroare = Eroare::Python("ValueError");

// ---------------------------------------------------------------- PL1: rețete

fn texte(v: &V) -> Result<Vec<String>, Eroare> {
    v.lista()?.iter().map(py_str).collect()
}

/// `antet_reteta`.
pub fn antet_reteta(it: &V) -> Result<String, Eroare> {
    let ingr: Vec<String> =
        it.cheie("ingrediente")?.lista()?.iter().map(|i| py_str(i).map(|s| format!("* {}", s))).collect::<Result<_, _>>()?;
    Ok(format!("{}\n\nIngredients\n{}\n\nProcedure\n", py_str(it.cheie("titlu")?)?, ingr.join("\n")))
}

/// `pasi_numerotati(pasi)` (de la 1).
pub fn pasi_numerotati(pasi: &[&str]) -> String {
    let mut r = String::new();
    for (k, p) in pasi.iter().enumerate() {
        r.push_str(&format!("{}. {}\n", k + 1, p));
    }
    r
}

fn lista_int(v: &V) -> Result<Vec<i64>, Eroare> {
    v.lista()?.iter().map(|x| x.intreg()).collect()
}

fn randuri_pl1(it: &V, iesire: &mut Jsonl) -> Result<(), Eroare> {
    let g = py_str(it.cheie("id")?)?;
    let pasi_v = it.cheie("pasi")?;
    let antet = antet_reteta(it)?;
    let pasi: Vec<String> = pasi_v.lista()?.iter().map(|p| p.text().map(String::from)).collect::<Result<_, _>>()?;
    let pr: Vec<&str> = pasi.iter().map(|s| s.as_str()).collect();
    let n = pasi.len();
    for k in 0..n {
        let p = format!("{}{}{}. ", antet, pasi_numerotati(&pr[..k]), k + 1);
        iesire.rand(&rand([
            ("id", V::Text(format!("{}-p{}", g, k + 1))),
            ("grup", V::Text(format!("{}-p{}", g, k + 1))),
            ("examen", V::t("PL1")),
            ("conditie", V::t("pas")),
            ("format", V::t("brut")),
            ("prompt", V::Text(p.clone())),
            ("raspuns", V::Text(format!("{}\n", pasi[k]))),
            ("corect", V::Bool(true)),
        ]))?;
        if k + 1 < n {
            let urm = it.cheie("urmator")?.lista()?;
            let var = lista_int(urm.get(k).ok_or(Eroare::Python("IndexError"))?)?;
            let prima = *var.first().ok_or(Eroare::Python("IndexError"))?;
            let unice: BTreeSet<i64> = var.iter().copied().collect();
            if prima != k as i64 || unice.len() != var.len() || var[1..].iter().any(|&j| !(k as i64) .lt(&j) || j >= n as i64)
            {
                return Err(refuz(format!("REFUZ: {} are variante greșite la pasul {}", g, k + 1)));
            }
            for (j, &idx) in var.iter().enumerate() {
                iesire.rand(&rand([
                    ("id", V::Text(format!("{}-u{}-v{}", g, k + 1, j))),
                    ("grup", V::Text(format!("{}-u{}", g, k + 1))),
                    ("examen", V::t("PL1")),
                    ("conditie", V::t("urmator")),
                    ("format", V::t("brut")),
                    ("prompt", V::Text(p.clone())),
                    ("raspuns", V::Text(format!("{}\n", pasi[idx as usize]))),
                    ("corect", V::Bool(j == 0)),
                ]))?;
            }
        }
    }
    let ordine = it.cheie("ordine")?.lista()?;
    let prima = ordine.first().ok_or(Eroare::Python("IndexError"))?;
    let natural = V::Lista((0..n as i64).map(V::Int).collect());
    if !egal(prima, &natural) {
        return Err(refuz(format!("REFUZ: {}: prima ordine nu e a omului", g)));
    }
    for (j, o) in ordine.iter().enumerate() {
        let mut s = lista_int(o)?;
        s.sort();
        if s != (0..n as i64).collect::<Vec<_>>() {
            return Err(refuz(format!("REFUZ: {}: ordinea {} nu e o permutare", g, j)));
        }
        let o = lista_int(o)?;
        let rasp: Vec<&str> = o.iter().map(|&i| pr[i as usize]).collect();
        iesire.rand(&rand([
            ("id", V::Text(format!("{}-o-v{}", g, j))),
            ("grup", V::Text(format!("{}-o", g))),
            ("examen", V::t("PL1")),
            ("conditie", V::t("ordine")),
            ("format", V::t("brut")),
            ("prompt", V::Text(antet.clone())),
            ("raspuns", V::Text(pasi_numerotati(&rasp))),
            ("corect", V::Bool(j == 0)),
        ]))?;
    }
    Ok(())
}

// ---------------------------------------------------------------- PL2: lumea cu blocuri

/// Starea: `pe` (bloc → ce e dedesubt sau „masa”), `mana` (blocul ținut).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stare {
    pub pe: BTreeMap<String, String>,
    pub mana: Option<String>,
}

/// O acțiune: numele și blocurile.
pub type Actiune = (&'static str, Vec<String>);

fn desparte_fapte(fraza: &str) -> Vec<String> {
    let fraza = strip(fraza).trim_end_matches('.');
    let mut bucati: Vec<String> = fraza.split(", ").map(String::from).collect();
    let ultim = bucati.pop().unwrap();
    if let Some(p) = ultim.rfind(" and ") {
        bucati.push(String::from(&ultim[..p]));
        bucati.push(String::from(&ultim[p + 5..]));
    } else {
        bucati.push(ultim);
    }
    bucati.iter().map(|b| String::from(strip(b))).filter(|b| !b.is_empty()).collect()
}

/// `\w+` de la începutul lui s: (cuvântul, restul); `None` dacă nu începe cu `\w`.
fn cuvant_din(s: &str) -> Option<(&str, &str)> {
    let l: usize = s.chars().take_while(|&c| cuvant(c)).map(|c| c.len_utf8()).sum();
    if l == 0 {
        None
    } else {
        Some((&s[..l], &s[l..]))
    }
}

/// `^the (\w+) block is on top of the (\w+) block$` (și celelalte două), pe un fapt fără spații la capete.
fn fapt_pe(f: &str) -> Option<(&str, &str)> {
    let (x, r) = cuvant_din(f.strip_prefix("the ")?)?;
    let (y, r) = cuvant_din(r.strip_prefix(" block is on top of the ")?)?;
    (r == " block").then_some((x, y))
}

fn fapt_unul<'a>(f: &'a str, coada: &str) -> Option<&'a str> {
    let (x, r) = cuvant_din(f.strip_prefix("the ")?)?;
    (r == coada).then_some(x)
}

/// `citeste_enunt` (ValueError dacă enunțul nu descrie o stare întreagă și coerentă).
pub fn citeste_enunt(enunt: &str) -> Result<(Stare, Vec<(String, String)>), Eroare> {
    const P1: &str = "As initial conditions I have that, ";
    const SEP: &str = ".\nMy goal is to have that ";
    let s = strip(enunt);
    if !s.starts_with(P1) || !s.ends_with('.') {
        return Err(VAL);
    }
    let sfarsit = s.len() - 1;
    let q = s[P1.len()..].rmatch_indices(SEP).map(|(i, _)| i + P1.len()).find(|&i| i + SEP.len() <= sfarsit);
    let q = q.ok_or(VAL)?;
    let (g1, g2) = (&s[P1.len()..q], &s[q + SEP.len()..sfarsit]);
    let mut pe: BTreeMap<String, String> = BTreeMap::new();
    let mut libere: BTreeSet<String> = BTreeSet::new();
    let mut mana_goala = false;
    for f in desparte_fapte(g1) {
        if f == "the hand is empty" {
            mana_goala = true;
        } else if let Some((x, y)) = fapt_pe(&f) {
            pe.insert(String::from(x), String::from(y));
        } else if let Some(x) = fapt_unul(&f, " block is on the table") {
            pe.insert(String::from(x), String::from("masa"));
        } else if let Some(x) = fapt_unul(&f, " block is clear") {
            libere.insert(String::from(x));
        } else {
            return Err(VAL);
        }
    }
    let mut tinta = Vec::new();
    for f in desparte_fapte(g2) {
        let (x, y) = fapt_pe(&f).ok_or(VAL)?;
        tinta.push((String::from(x), String::from(y)));
    }
    let chei: BTreeSet<String> = pe.keys().cloned().collect();
    let mut blocuri = chei.clone();
    blocuri.extend(pe.values().filter(|d| *d != "masa").cloned());
    if !mana_goala || chei != blocuri || !blocuri.iter().all(|b| CULORI.contains(&b.as_str())) {
        return Err(VAL);
    }
    let valori: BTreeSet<&String> = pe.values().collect();
    let asteptat: BTreeSet<String> = blocuri.iter().filter(|b| !valori.contains(b)).cloned().collect();
    if libere != asteptat {
        return Err(VAL);
    }
    for b in &blocuri {
        let mut vazut = BTreeSet::new();
        let mut x = b.clone();
        while x != "masa" {
            if !vazut.insert(x.clone()) {
                return Err(VAL);
            }
            x = pe[&x].clone();
        }
    }
    Ok((Stare { pe, mana: None }, tinta))
}

fn libere(s: &Stare) -> Vec<String> {
    let val: BTreeSet<&String> = s.pe.values().collect();
    s.pe.keys().filter(|b| !val.contains(b) && s.mana.as_ref() != Some(*b)).cloned().collect()
}

/// `actiuni(s)`, în ordinea fixă (blocurile libere sortate).
pub fn actiuni(s: &Stare) -> Vec<Actiune> {
    let mut rez = Vec::new();
    match &s.mana {
        None => {
            for b in libere(s) {
                let sub = s.pe[&b].clone();
                if sub == "masa" {
                    rez.push(("pick-up", alloc::vec![b]));
                } else {
                    rez.push(("unstack", alloc::vec![b, sub]));
                }
            }
        }
        Some(h) => {
            rez.push(("put-down", alloc::vec![h.clone()]));
            for b in libere(s) {
                rez.push(("stack", alloc::vec![h.clone(), b]));
            }
        }
    }
    rez
}

fn aplica(s: &Stare, a: &Actiune) -> Stare {
    let mut pe = s.pe.clone();
    if a.0 == "pick-up" || a.0 == "unstack" {
        pe.remove(&a.1[0]);
        return Stare { pe, mana: Some(a.1[0].clone()) };
    }
    pe.insert(a.1[0].clone(), if a.0 == "put-down" { String::from("masa") } else { a.1[1].clone() });
    Stare { pe, mana: None }
}

fn atinsa(s: &Stare, tinta: &[(String, String)]) -> bool {
    tinta.iter().all(|(x, y)| s.pe.get(x) == Some(y))
}

/// `distante`: pentru fiecare stare atinsă din s0, câți pași mai sunt până la țintă (cel mai scurt drum).
pub fn distante(s0: &Stare, tinta: &[(String, String)]) -> BTreeMap<Stare, u64> {
    let mut stari: BTreeSet<Stare> = BTreeSet::new();
    let mut ordine: Vec<Stare> = Vec::new();
    let mut coada: VecDeque<Stare> = VecDeque::new();
    stari.insert(s0.clone());
    ordine.push(s0.clone());
    coada.push_back(s0.clone());
    let mut urm: BTreeMap<Stare, Vec<Stare>> = BTreeMap::new();
    while let Some(s) = coada.pop_front() {
        let mut lista = Vec::new();
        for a in actiuni(&s) {
            let t = aplica(&s, &a);
            lista.push(t.clone());
            if stari.insert(t.clone()) {
                ordine.push(t.clone());
                coada.push_back(t);
            }
        }
        urm.insert(s, lista);
    }
    let mut dist: BTreeMap<Stare, u64> = stari.iter().filter(|s| atinsa(s, tinta)).map(|s| (s.clone(), 0)).collect();
    let mut schimbat = true;
    while schimbat {
        schimbat = false;
        for k in &ordine {
            let d = urm[k].iter().filter_map(|t| dist.get(t).map(|x| x + 1)).min();
            if let Some(d) = d {
                if dist.get(k).is_none_or(|&x| d < x) {
                    dist.insert(k.clone(), d);
                    schimbat = true;
                }
            }
        }
    }
    dist
}

/// `text_actiune`.
pub fn text_actiune(a: &Actiune) -> String {
    let b = |i: usize| format!("{} block", a.1[i]);
    match a.0 {
        "pick-up" => format!("pick up the {}", b(0)),
        "put-down" => format!("put down the {}", b(0)),
        "stack" => format!("stack the {} on top of the {}", b(0), b(1)),
        _ => format!("unstack the {} from on top of the {}", b(0), b(1)),
    }
}

/// `aduna.decizii`: (lista deciziilor ca JSON {variante, corecte, ramas}, lungimea drumului cel mai scurt).
pub fn decizii(enunt: &str) -> Result<(V, u64), Eroare> {
    let (mut s, tinta) = citeste_enunt(enunt)?;
    let dist = distante(&s, &tinta);
    let d0 = dist.get(&s).copied().unwrap_or(0);
    if d0 == 0 {
        let c = Car::nou(enunt);
        let t = c.felie(0, core::cmp::min(80, c.n()));
        return Err(refuz(format!("REFUZ: ținta nu se poate atinge sau e deja atinsă: {}", repr(t))));
    }
    let mut rez = Vec::new();
    while dist[&s] > 0 {
        let posibile = actiuni(&s);
        let d = dist[&s];
        let corecte: Vec<usize> = (0..posibile.len())
            .filter(|&i| dist.get(&aplica(&s, &posibile[i])).copied().unwrap_or(1_000_000_000) == d - 1)
            .collect();
        rez.push(V::Obiect(alloc::vec![
            (String::from("variante"), V::Lista(posibile.iter().map(|a| V::Text(text_actiune(a))).collect())),
            (String::from("corecte"), V::Lista(corecte.iter().map(|&i| V::Int(i as i64)).collect())),
            (String::from("ramas"), V::Int(d as i64)),
        ]));
        s = aplica(&s, &posibile[corecte[0]]);
    }
    Ok((V::Lista(rez), d0))
}

/// `prompt_blocuri`.
pub fn prompt_blocuri(enunt: &str, facute: &[String]) -> String {
    let mut r = format!("[STATEMENT]\n{}\n\nMy plan is as follows:\n\n[PLAN]\n", strip(enunt));
    for p in facute {
        r.push_str(p);
        r.push('\n');
    }
    r
}

fn randuri_pl2(it: &V, iesire: &mut Jsonl) -> Result<(), Eroare> {
    let g = py_str(it.cheie("id")?)?;
    let enunt = it.cheie("enunt")?.text()?;
    let (refacut, d0) = decizii(enunt)?;
    if !egal(&refacut, it.cheie("decizii")?) || !egal_int(d0 as i64, it.cheie("lungime_optima")?) {
        return Err(refuz(format!("REFUZ: {}: simulatorul nu dă aceleași decizii ca în examen", g)));
    }
    let mut facute: Vec<String> = Vec::new();
    for (t, d) in refacut.lista()?.iter().enumerate() {
        let variante = texte(d.cheie("variante")?)?;
        let corecte = lista_int(d.cheie("corecte")?)?;
        if !corecte.is_empty() && corecte.len() < variante.len() {
            let p = prompt_blocuri(enunt, &facute);
            for (j, v) in variante.iter().enumerate() {
                iesire.rand(&rand([
                    ("id", V::Text(format!("{}-d{}-v{}", g, t, j))),
                    ("grup", V::Text(format!("{}-d{}", g, t))),
                    ("examen", V::t("PL2")),
                    ("conditie", V::t("actiune")),
                    ("format", V::t("brut")),
                    ("prompt", V::Text(p.clone())),
                    ("raspuns", V::Text(format!("{}\n", v))),
                    ("corect", V::Bool(corecte.contains(&(j as i64)))),
                    ("start", V::Bool(t == 0)),
                ]))?;
            }
        }
        facute.push(variante[corecte[0] as usize].clone());
    }
    Ok(())
}

fn randuri(disc: &dyn Disc, iesire: &mut Jsonl) -> Result<(), Eroare> {
    for nume in FISIERE {
        for it in jsonl(disc, nume)? {
            let ex = it.cheie("examen")?;
            if matches!(ex, V::Text(s) if s == "PL1") {
                randuri_pl1(&it, iesire)?;
            } else if matches!(ex, V::Text(s) if s == "PL2") {
                randuri_pl2(&it, iesire)?;
            } else {
                return Err(refuz(format!("REFUZ: examen necunoscut {} în {}", repr_v(ex)?, nume)));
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
