//! Context lung: `examene/context/program/construieste.py` (+ `comun`). C1 (Belebele, dovada departe / aproape) →
//! `itemi_c1.jsonl`; C2 + C3 (documente lungi FineWeb-2) → `itemi_c2.jsonl`. Fișierul parquet NU se citește aici:
//! cel care cheamă dă textele documentelor (id, text) scoase din el; normalizarea și sumele lor se verifică aici, la fel.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{self, egal, egal_int, V};
use crate::mt::Mt;
use crate::py::{cuvant, rstrip, spatiu, strip, Car};
use crate::sha256::sha256_hex;
use crate::{egal_text, jsonl, py_str, rand, refuz, Disc, Eroare, Jsonl, Rezultat, Scrie};

pub const SAMANTA: u64 = 20261223;
pub const LUNGIMI_C1: [usize; 2] = [4_000, 10_000];
pub const CONTEXTE_C2: [usize; 3] = [1_000, 4_000, 10_000];
pub const TINTA_C2: usize = 500;
pub const PAS_C2: usize = 2_000;
pub const TINTE_PE_DOC: usize = 4;
pub const CUVINTE_PE_TINTA: usize = 3;

/// `rng(*chei)`: `random.Random(int(sha256("20261223|…").hexdigest()[:16], 16))`.
pub fn rng(chei: &[&str]) -> Mt {
    let mut s = format!("{}", SAMANTA);
    for c in chei {
        s.push('|');
        s.push_str(c);
    }
    let h = sha256_hex(s.as_bytes());
    Mt::din_intreg(u64::from_str_radix(&h[..16], 16).unwrap())
}

/// `normalizeaza`: ș/ț cu virgulă în loc de sedilă; capetele de rând unificate; spațiile de la capete scoase.
pub fn normalizeaza(text: &str) -> String {
    let t: String = text
        .chars()
        .map(|c| match c {
            'ş' => 'ș',
            'ţ' => 'ț',
            'Ş' => 'Ș',
            'Ţ' => 'Ț',
            c => c,
        })
        .collect();
    let t = t.replace("\r\n", "\n").replace('\r', "\n");
    let r: Vec<&str> = t.split('\n').map(rstrip).collect();
    String::from(strip(&r.join("\n")))
}

/// `coada_octeti(text, k)`: ultimii k octeți, fără bucata de caracter de la început și fără primul cuvânt (până la primul
/// spațiu inclusiv).
pub fn coada_octeti(text: &str, k: usize) -> &str {
    let b = text.as_bytes();
    if b.len() <= k {
        return text;
    }
    let mut st = b.len() - k;
    while st < b.len() && (0x80..0xC0).contains(&b[st]) {
        st += 1;
    }
    let rest = &text[st..];
    match rest.char_indices().find(|&(_, c)| spatiu(c)) {
        Some((p, c)) => &rest[p + c.len_utf8()..],
        None => rest,
    }
}

fn prompt_intrebare(context: &str, intrebare: &V) -> Result<String, Eroare> {
    Ok(format!("Text: {}\nÎntrebare: {}\nRăspuns:", context, py_str(intrebare)?))
}

// ---------------------------------------------------------------- C1

fn contexte_c1(
    q: &V,
    pasaje: &BTreeMap<String, &V>,
    ordine: &[String],
) -> Result<Vec<(String, String)>, Eroare> {
    let p = *pasaje.get(&json::dumps(q.cheie("pasaj")?)?).ok_or(Eroare::Python("KeyError"))?;
    let ptext = p.cheie("text")?.text()?;
    let mut rez = alloc::vec![(String::from("scurt"), String::from(ptext))];
    let qid = py_str(q.cheie("id")?)?;
    for k in LUNGIMI_C1 {
        let mut straini: Vec<&V> = Vec::new();
        for pid in ordine {
            let x = pasaje[pid];
            if !egal(x.cheie("link_original")?, p.cheie("link_original")?) {
                straini.push(x);
            }
        }
        rng(&["c1", &qid, &format!("{}", k)]).amesteca(&mut straini);
        let mut alese: Vec<&str> = Vec::new();
        let mut marime = ptext.len();
        for x in straini {
            if marime >= k {
                break;
            }
            let t = x.cheie("text")?.text()?;
            alese.push(t);
            marime += t.len() + 2;
        }
        let mut departe = alloc::vec![ptext];
        departe.extend(alese.iter().copied());
        let mut aproape = alese.clone();
        aproape.push(ptext);
        rez.push((format!("departe_{}", k), departe.join("\n\n")));
        rez.push((format!("aproape_{}", k), aproape.join("\n\n")));
    }
    Ok(rez)
}

pub fn itemi_c1(disc: &dyn Disc, iesire: &mut Jsonl) -> Result<(), Eroare> {
    let lista = jsonl(disc, "c1_pasaje.jsonl")?;
    let mut pasaje: BTreeMap<String, &V> = BTreeMap::new();
    let mut ordine: Vec<String> = Vec::new();
    for p in &lista {
        let k = json::dumps(p.cheie("id")?)?;
        pasaje.insert(k.clone(), p);
    }
    for p in &lista {
        ordine.push(json::dumps(p.cheie("id")?)?);
    }
    for q in jsonl(disc, "c1_intrebari.jsonl")? {
        let qid = py_str(q.cheie("id")?)?;
        for (cond, ctx) in contexte_c1(&q, &pasaje, &ordine)? {
            let prompt = prompt_intrebare(&ctx, q.cheie("intrebare")?)?;
            for (v, var) in q.cheie("variante")?.lista()?.iter().enumerate() {
                let litera = *b"abcd".get(v).ok_or(Eroare::Python("IndexError"))? as char;
                let corect = egal_int(v as i64, q.cheie("corect")?);
                iesire.rand(&rand([
                    ("id", V::Text(format!("{}-{}-{}", qid, cond, litera))),
                    ("examen", V::t("C1")),
                    ("grup", V::Text(format!("{}-{}", qid, cond))),
                    ("conditie", V::Text(cond.clone())),
                    ("varianta", V::Int(v as i64)),
                    ("corect", V::Bool(corect)),
                    ("format", V::t("intrebare")),
                    ("prompt", V::Text(prompt.clone())),
                    ("raspuns", V::Text(format!(" {}", var.text()?))),
                ]))?;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- C2 / C3

fn index_la_octet(c: &Car, octet: usize) -> usize {
    (0..c.n()).find(|&i| c.o[i] >= octet).unwrap_or(c.n())
}

fn spatiu_dupa(c: &Car, i: usize) -> usize {
    (i..c.n()).find(|&j| spatiu(c.c(j))).unwrap_or(c.n())
}

/// `tinte`: (început, sfârșit) în caractere.
pub fn tinte(c: &Car) -> Vec<(usize, usize)> {
    let mut rez = Vec::new();
    let n = c.s.len();
    for j in 0..TINTE_PE_DOC {
        let o = CONTEXTE_C2[2] + j * PAS_C2;
        if o + TINTA_C2 + 50 > n {
            break;
        }
        let a = spatiu_dupa(c, index_la_octet(c, o));
        let b = spatiu_dupa(c, index_la_octet(c, c.o[a] + TINTA_C2));
        if b - a > 20 {
            rez.push((a, b));
        }
    }
    rez
}

/// `apare`: cuvântul w, nelipit de alte caractere `\w` (nici înainte, nici după).
pub fn apare(t: &str, w: &str) -> bool {
    t.match_indices(w).any(|(i, _)| {
        !t[..i].chars().next_back().is_some_and(cuvant) && !t[i + w.len()..].chars().next().is_some_and(cuvant)
    })
}

fn litera_mare(c: char) -> bool {
    c.is_ascii_uppercase() || "ĂÂÎȘȚ".contains(c)
}

fn litera_mica(c: char) -> bool {
    c.is_ascii_lowercase() || "ăâîșț".contains(c)
}

const SFARSIT: &str = ".!?…:\"„«»(“”-–—";

/// `nume_reaparute(text, a, b)`: (locul spațiului dinaintea numelui, numele), cel mult `CUVINTE_PE_TINTA`.
pub fn nume_reaparute(c: &Car, a: usize, b: usize) -> Vec<(usize, String)> {
    let mut gasite = Vec::new();
    let mut s = a;
    while s < b {
        // `(?<=\s)[A-ZĂÂÎȘȚ][a-zăâîșț]{3,}\b`, căutat în text[:b] (căutarea înapoi vede și ce e înainte de a)
        if s == 0 || !spatiu(c.c(s - 1)) || !litera_mare(c.c(s)) {
            s += 1;
            continue;
        }
        let mut e = s + 1;
        while e < b && litera_mica(c.c(e)) {
            e += 1;
        }
        if e - s - 1 < 3 || (e < b && cuvant(c.c(e))) {
            s += 1;
            continue;
        }
        let w = c.felie(s, e);
        let urmator = e;
        let inainte = rstrip(c.felie(0, s));
        let sare = match inainte.chars().next_back() {
            None => true,
            Some(u) => SFARSIT.contains(u) || c.c(s - 1) == '\n',
        };
        if !sare {
            let pana = c.felie(0, s - 1);
            let aproape = coada_octeti(pana, CONTEXTE_C2[0]);
            let departe = coada_octeti(pana, CONTEXTE_C2[2]);
            if apare(departe, w) && !apare(aproape, w) && !apare(c.felie(a, s), w) {
                gasite.push((s - 1, String::from(w)));
            }
            if gasite.len() == CUVINTE_PE_TINTA {
                break;
            }
        }
        s = urmator;
    }
    gasite
}

/// `itemi_c2(documente, texte)`: `documente` = lista din `c2_documente.json`, `texte` = id → textul normalizat.
pub fn itemi_c2(documente: &V, texte: &BTreeMap<String, String>, iesire: &mut Jsonl) -> Result<(), Eroare> {
    for (d_i, d) in documente.lista()?.iter().enumerate() {
        let d_i = d_i + 1;
        let did = d.cheie("id")?;
        let text = texte.get(&py_str(did)?).ok_or(Eroare::Python("KeyError"))?;
        let c = Car::nou(text);
        for (j, (a, b)) in tinte(&c).into_iter().enumerate() {
            let grup = format!("c2-{:02}-{}", d_i, j);
            for k in CONTEXTE_C2 {
                iesire.rand(&rand([
                    ("id", V::Text(format!("{}-k{}", grup, k))),
                    ("examen", V::t("C2")),
                    ("grup", V::Text(grup.clone())),
                    ("conditie", V::Text(format!("k{}", k))),
                    ("format", V::t("brut")),
                    ("prompt", V::t(coada_octeti(c.felie(0, a), k))),
                    ("raspuns", V::t(c.felie(a, b))),
                    ("document", did.clone()),
                ]))?;
            }
            for (c_i, (s, w)) in nume_reaparute(&c, a, b).into_iter().enumerate() {
                let g3 = format!("c3-{:02}-{}-{}", d_i, j, c_i);
                for k in CONTEXTE_C2 {
                    iesire.rand(&rand([
                        ("id", V::Text(format!("{}-k{}", g3, k))),
                        ("examen", V::t("C3")),
                        ("grup", V::Text(g3.clone())),
                        ("conditie", V::Text(format!("k{}", k))),
                        ("format", V::t("brut")),
                        ("prompt", V::t(coada_octeti(c.felie(0, s), k))),
                        ("raspuns", V::Text(format!("{}{}", c.c(s), w))),
                        ("document", did.clone()),
                    ]))?;
                }
            }
        }
    }
    Ok(())
}

/// Partea lui `texte_din_parquet` de după citirea fișierului: din rândurile (id, text) scoase din parquet, textele
/// normalizate ale documentelor din `c2_documente.json`, cu suma fiecăruia verificată. Suma fișierului parquet
/// (`alege_fineweb.SHA256_PARQUET`) o verifică cel care citește parquet-ul.
pub fn texte_documente(documente: &V, randuri: &[(String, String)]) -> Result<BTreeMap<String, String>, Eroare> {
    let mut vreau: Vec<(String, &V)> = Vec::new();
    for d in documente.lista()? {
        let i = py_str(d.cheie("id")?)?;
        if let Some(e) = vreau.iter_mut().find(|e| e.0 == i) {
            e.1 = d;
        } else {
            vreau.push((i, d));
        }
    }
    let mut texte = BTreeMap::new();
    for (i, t) in randuri {
        if vreau.iter().any(|e| &e.0 == i) {
            texte.insert(i.clone(), normalizeaza(t));
        }
    }
    for (i, d) in &vreau {
        let bun = match texte.get(i) {
            None => false,
            Some(t) => egal_text(&sha256_hex(t.as_bytes()), d.cheie("sha256")?),
        };
        if !bun {
            return Err(refuz(format!("REFUZ: documentul {} lipsește sau are altă sumă", i)));
        }
    }
    Ok(texte)
}

/// `main()` cu `--examen <disc> --iesire …`; `randuri_parquet` = `Some(rândurile id/text din parquet)` în locul lui
/// `--parquet` (atunci se face și `itemi_c2.jsonl`). `Ok(3)` = o sumă nu e cea din manifest, ca la Python.
pub fn principal(disc: &dyn Disc, randuri_parquet: Option<&[(String, String)]>, scrie: &mut Scrie) -> Rezultat {
    let mut r = Rezultat { ecran: String::new(), fisiere: Vec::new(), iesire: Ok(0) };
    r.iesire = (|| {
        let mut f = Jsonl::nou("itemi_c1.jsonl", scrie);
        itemi_c1(disc, &mut f)?;
        let g = f.gata();
        r.ecran.push_str(&format!("C1: {} rânduri\n", g.2));
        r.fisiere.push(g);
        if let Some(rp) = randuri_parquet {
            let doc_json = json::citeste(&disc.citeste("c2_documente.json").ok_or(Eroare::Python("FileNotFoundError"))?)?;
            let documente = doc_json.cheie("documente")?;
            let texte = texte_documente(documente, rp)?;
            let mut f = Jsonl::nou("itemi_c2.jsonl", scrie);
            itemi_c2(documente, &texte, &mut f)?;
            let g = f.gata();
            r.ecran.push_str(&format!("C2 + C3: {} rânduri\n", g.2));
            r.fisiere.push(g);
        }
        if let Some(m) = disc.citeste("MANIFEST.json") {
            let man = json::citeste(&m)?;
            let V::Obiect(_) = &man else { return Err(Eroare::Python("AttributeError")) };
            let asteptat = if man.are("desfacute") { man.cheie("desfacute")?.clone() } else { V::Obiect(Vec::new()) };
            let V::Obiect(_) = &asteptat else { return Err(Eroare::Python("AttributeError")) };
            for (nume, s, _, _) in &r.fisiere {
                let bun = if asteptat.are(nume) {
                    let e = asteptat.cheie(nume)?;
                    let V::Obiect(_) = e else { return Err(Eroare::Python("AttributeError")) };
                    e.are("sha256") && egal_text(s, e.cheie("sha256")?)
                } else {
                    false
                };
                let stare = if bun { "ok" } else { "ALTĂ SUMĂ decât în MANIFEST" };
                r.ecran.push_str(&format!("  {}: {} — {}\n", nume, s, stare));
                if !bun {
                    return Ok(3);
                }
            }
        }
        Ok(0)
    })();
    r
}
