//! `construieste(dest, extractor, al_doilea)` din `construieste.py` (rândurile 332–625): itemii, perechile, rapoartele,
//! manifestul și sumele. Fișierele se citesc prin funcția dată (căile relative la `--dest`) și se întorc ca octeți, în
//! ordinea în care le scrie Python.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use note_r4::comun::{alta_proba_e_c, cheie_pereche, prompt_alegere};
use note_r4::json::{self, V};
use note_r4::pyfmt::{self, repr_str, scrie_text, Js};
use note_r4::sha256::sha256_hex;

use crate::taiere::{adauga, ch, semne_necitite, semne_symbol_traduse, Numarate, Tipare, LITERE};
use crate::{nesuportat, Citire, Eroare};

pub const VERSIUNE: &str = "1.9";
pub const ITEMI: &str = "itemi_r4.jsonl";
pub const MANIFEST_SURSE: &str = "MANIFEST_R4_SURSE.json";
pub const TEMEI: &str = "text oficial al Ministerului Educației (subiecte.edu.ro); licență neverificată; folosit DOAR ca \
examen, niciodată ca text de învățare, și nepus în hub (Adrian, 23 dec 2026 10:48, DECIZII.md)";
pub const DATA_REGULII: &str = "2026-12-23";

/// Ce a scris programul: fișierele (cale relativă la `--dest`, octeți), în ordinea scrierii, și textul de pe ecran.
#[derive(Debug, Clone, Default)]
pub struct Rezultat {
    pub fisiere: Vec<(String, Vec<u8>)>,
    pub ecran: String,
}

impl Rezultat {
    fn scrie(&mut self, cale: String, b: Vec<u8>) {
        match self.fisiere.iter_mut().find(|x| x.0 == cale) {
            Some(x) => x.1 = b,
            None => self.fisiere.push((cale, b)),
        }
    }
}

// ---------------------------------------------------------------- ajutoare
fn py(n: &'static str) -> Eroare {
    Eroare::Python(n)
}

/// `f[k]` pe o intrare a manifestului: `TypeError` dacă intrarea nu e dicționar, `KeyError` dacă lipsește cheia.
fn camp<'a>(f: &'a V, k: &str) -> Result<&'a V, Eroare> {
    match f {
        V::Obiect(_) => f.cheie(k).map_err(Eroare::from),
        _ => Err(py("TypeError")),
    }
}

/// Un câmp care trebuie să fie text pentru `Path(…)` sau `dest / …` (altfel `TypeError`, ca în Python).
fn camp_text<'a>(f: &'a V, k: &str) -> Result<&'a str, Eroare> {
    match camp(f, k)? {
        V::Text(s) => Ok(s),
        _ => Err(py("TypeError")),
    }
}

fn js(v: &V) -> Js {
    match v {
        V::Nul => Js::Nul,
        V::Bool(b) => Js::Bool(*b),
        V::Int(n) => Js::Int(*n as i128),
        V::Real(x) => Js::Float(*x),
        V::Text(s) => Js::text(s),
        V::Lista(l) => Js::Lista(l.iter().map(js).collect()),
        V::Obiect(o) => Js::Obiect(o.iter().map(|(k, v)| (k.clone(), js(v))).collect()),
    }
}

fn ob(perechi: Vec<(&str, Js)>) -> Js {
    Js::Obiect(perechi.into_iter().map(|(k, v)| (String::from(k), v)).collect())
}

/// Un `Counter` cu ordinea primei apariții (`motive`, `itemi_pe_parte`).
#[derive(Default, Clone)]
struct Ordonat(Vec<(String, i64)>);

impl Ordonat {
    fn adauga(&mut self, k: &str, n: i64) {
        match self.0.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 += n,
            None => self.0.push((String::from(k), n)),
        }
    }
    fn js(&self) -> Js {
        Js::Obiect(self.0.iter().map(|(k, n)| (k.clone(), Js::Int(*n as i128))).collect())
    }
}

fn js_numarate(c: &Numarate) -> Js {
    Js::Obiect(c.iter().map(|(k, n)| (k.clone(), Js::Int(*n as i128))).collect())
}

/// `json.dumps(v, ensure_ascii=False)` (fără indent: separatorii `", "` și `": "`).
fn compact(v: &Js, r: &mut String) {
    match v {
        Js::Obiect(o) => {
            r.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    r.push_str(", ");
                }
                scrie_text(k, r);
                r.push_str(": ");
                compact(x, r);
            }
            r.push('}');
        }
        Js::Lista(l) => {
            r.push('[');
            for (i, x) in l.iter().enumerate() {
                if i > 0 {
                    r.push_str(", ");
                }
                compact(x, r);
            }
            r.push(']');
        }
        x => r.push_str(&pyfmt::dumps(x, 0)),
    }
}

fn ultimele(s: &str, n: usize) -> &str {
    let k = s.chars().count();
    if k <= n {
        return s;
    }
    let (i, _) = s.char_indices().nth(k - n).unwrap();
    &s[i..]
}

fn primele(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

// ---------------------------------------------------------------- un fișier și o pereche
/// O intrare din manifest (un PDF), cu ce trebuie pentru perechi.
struct Intrare<'a> {
    f: &'a V,
}

/// Raportul unei perechi, cât se construiește.
struct Raport {
    motive: Ordonat,
    numarate: Numarate,
    intrati: i64,
}

fn rand_item(perechi: Vec<(&str, V)>, meta: &[(String, V)]) -> V {
    let mut o: Vec<(String, V)> = perechi.into_iter().map(|(k, v)| (String::from(k), v)).collect();
    for (k, v) in meta {
        match o.iter_mut().find(|x| x.0 == *k) {
            Some(x) => x.1 = v.clone(),
            None => o.push((k.clone(), v.clone())),
        }
    }
    V::Obiect(o)
}

fn sect<'a>(s: &'a [(String, Vec<char>)], n: &str) -> Option<&'a Vec<char>> {
    s.iter().find(|x| x.0 == n).map(|x| &x.1)
}

#[allow(clippy::too_many_arguments)]
fn itemi_alegere(tp: &Tipare, doc_id: &str, examen: &str, subiect: &str, barem: &str, meta: &[(String, V)], r: &mut Raport) -> Vec<V> {
    let s_sub = tp.sectiuni(&ch(subiect));
    let s_bar = tp.sectiuni(&ch(barem));
    let ro = examen == "R4-EN-RO";
    let mut rez = Vec::new();
    for sc in ["I", "II"] {
        let ss = match sect(&s_sub, sc) {
            Some(x) => x,
            None => {
                r.motive.adauga(&format!("lipsește Subiectul {} în subiect", sc), 1);
                continue;
            }
        };
        let sb = match sect(&s_bar, sc) {
            Some(x) => x,
            None => {
                r.motive.adauga(&format!("lipsește Subiectul {} în barem", sc), 1);
                continue;
            }
        };
        let (inainte, itemi) = tp.itemi_numerotati(ss);
        adauga(&mut r.numarate, &format!("itemi numerotați în Subiectul {}", sc), itemi.len() as i64);
        let (_ib, itemi_b) = tp.itemi_numerotati(sb);
        adauga(&mut r.numarate, &format!("barem: itemi numerotați în Subiectul {}", sc), itemi_b.len() as i64);
        let pasaj = if ro { tp.pasaj_romana(&inainte) } else { String::new() };
        for (n, t) in &itemi {
            for fel in tp.semne_variante(t) {
                adauga(&mut r.numarate, &format!("semne „{}” (Subiectul {})", fel, sc), 1);
            }
            let mut tv = tp.taie_variante(t, false);
            if ro && tv == Err("fără variante a)–d)") {
                tv = tp.taie_variante(t, true);
                if tv.is_ok() {
                    adauga(&mut r.numarate, "română: variante tăiate după „a. b. c. d.”", 1);
                }
            }
            let (enunt, var) = match tv {
                Err(m) => {
                    if m.starts_with("semne necitite") {
                        semne_necitite(t, &mut r.numarate);
                    }
                    if m.starts_with("litere a)–d) și în enunț") {
                        let k = tp.cate_semne(t, ro);
                        adauga(&mut r.numarate, &format!("tăiere nesigură: {} semne de variantă în item", k), 1);
                    }
                    if examen == "R4-EN-MAT" || m != "fără variante a)–d)" {
                        r.motive.adauga(m, 1);
                    } else {
                        adauga(&mut r.numarate, "română: itemi fără a)–d) (nu sunt cu alegere)", 1);
                    }
                    continue;
                }
                Ok(x) => x,
            };
            for (nb, tb) in &itemi_b {
                if nb == n {
                    for fel in tp.fel_barem(tb) {
                        adauga(&mut r.numarate, &format!("barem: litera scrisă {}", fel), 1);
                    }
                }
            }
            let lit = match tp.litera_din_barem(sb, *n, ro, ro) {
                Some(l) => l,
                None => {
                    r.motive.adauga("litera din barem lipsește sau nu e una singură", 1);
                    adauga(&mut r.numarate, &format!("barem: {}", tp.de_ce_fara_litera(sb, *n, ro)), 1);
                    for (nb, tb) in &itemi_b {
                        if nb == n {
                            tp.forma_barem_fara_litera(tb, &var, &mut r.numarate);
                        }
                    }
                    continue;
                }
            };
            let gol = Vec::new();
            let tb_n = itemi_b.iter().find(|x| x.0 == *n).map(|x| &x.1).unwrap_or(&gol);
            if ro && tp.litere(tb_n, ro).is_empty() {
                if tp.litera_doar(tb_n).is_some() {
                    adauga(&mut r.numarate, "română: litera din barem fără semn (1.8)", 1);
                } else {
                    adauga(&mut r.numarate, "română: litera după „răspuns … corect:” (1.9)", 1);
                }
            }
            let grup = format!("{}-s{}-{:02}", doc_id, sc, n);
            let prompt = prompt_alegere(&pasaj, &enunt);
            for (k, v) in var.iter().enumerate() {
                rez.push(rand_item(
                    vec![
                        ("id", V::Text(format!("{}-v{}", grup, k))),
                        ("examen", V::t(examen)),
                        ("grup", V::t(&grup)),
                        ("conditie", V::t("alegere")),
                        ("prompt", V::t(&prompt)),
                        ("raspuns", V::Text(format!(" {}", v))),
                        ("corect", V::Bool(LITERE[k] == lit)),
                        ("pasaj", V::Bool(!pasaj.is_empty())),
                    ],
                    meta,
                ));
            }
            r.intrati += 1;
        }
    }
    rez
}

fn itemi_biti(tp: &Tipare, doc_id: &str, examen: &str, subiect: &str, barem: &str, meta: &[(String, V)], r: &mut Raport) -> Vec<V> {
    let s_sub = tp.sectiuni(&ch(subiect));
    let s_bar = tp.sectiuni(&ch(barem));
    let ss = match sect(&s_sub, "I") {
        Some(x) => x,
        None => {
            r.motive.adauga("lipsește Subiectul I în subiect", 1);
            return Vec::new();
        }
    };
    let (prompt, raspuns) = if examen == "R4-BAC-MAT" {
        let sb = match sect(&s_bar, "I") {
            Some(x) => x,
            None => {
                r.motive.adauga("lipsește Subiectul I în barem", 1);
                return Vec::new();
            }
        };
        (format!("Enunț:\n{}\nRezolvare:\n", tp.fara_punctaje(ss)), tp.fara_punctaje(sb))
    } else {
        let (inainte, _it) = tp.itemi_numerotati(ss);
        (String::from("Text:\n"), tp.pasaj_romana(&inainte))
    };
    if raspuns.chars().count() < 200 {
        r.motive.adauga("text prea scurt după tăiere", 1);
        return Vec::new();
    }
    r.intrati += 1;
    vec![rand_item(
        vec![
            ("id", V::Text(format!("{}-sI-doc", doc_id))),
            ("examen", V::t(examen)),
            ("grup", V::Text(format!("{}-sI", doc_id))),
            ("conditie", V::t("biti")),
            ("prompt", V::Text(prompt)),
            ("raspuns", V::Text(raspuns)),
            ("corect", V::Nul),
            ("pasaj", V::Bool(examen == "R4-BAC-RO")),
        ],
        meta,
    )]
}

/// Cheia perechii: (examen, proba, sesiune, an, cheie_pereche(nume)), cu `str(cheie)` pentru sortare.
#[derive(Clone)]
struct Cheie {
    parti: [String; 3],
    an: V,
    cheie: String,
}

fn an_repr(an: &V) -> String {
    match an {
        V::Nul => String::from("None"),
        V::Int(n) => format!("{}", n),
        V::Text(s) => repr_str(s),
        _ => String::new(),
    }
}

fn an_str(an: &V) -> String {
    match an {
        V::Nul => String::from("None"),
        V::Int(n) => format!("{}", n),
        V::Text(s) => s.clone(),
        _ => String::new(),
    }
}

impl Cheie {
    fn text(&self) -> String {
        format!(
            "({}, {}, {}, {}, {})",
            repr_str(&self.parti[0]),
            repr_str(&self.parti[1]),
            repr_str(&self.parti[2]),
            an_repr(&self.an),
            repr_str(&self.cheie)
        )
    }
    fn egal(&self, o: &Cheie) -> bool {
        self.parti == o.parti && self.cheie == o.cheie && json::egal(&self.an, &o.an)
    }
}

fn text_cerut(f: &V, k: &str) -> Result<String, Eroare> {
    match camp(f, k)? {
        V::Text(s) => Ok(s.clone()),
        _ => Err(nesuportat("un câmp al manifestului (examen / proba / sesiune / fel) nu e text")),
    }
}

/// `perechi(fisiere)`: (subiect, barem) pe cheie, sortate după `str(cheie)`; restul, „fără pereche”.
fn perechi<'a>(fisiere: &[Intrare<'a>]) -> Result<(Vec<(&'a V, &'a V)>, Vec<&'a V>), Eroare> {
    let mut grup: Vec<(Cheie, Vec<(String, &'a V)>)> = Vec::new();
    for x in fisiere {
        let f = x.f;
        let ex = text_cerut(f, "examen")?;
        let pr = text_cerut(f, "proba")?;
        let se = text_cerut(f, "sesiune")?;
        let an = camp(f, "an")?.clone();
        if !matches!(an, V::Nul | V::Int(_) | V::Text(_)) {
            return Err(nesuportat("câmpul „an” al manifestului nu e număr întreg, text sau null"));
        }
        let nume = camp_text(f, "nume")?;
        let k = Cheie { parti: [ex, pr, se], an, cheie: cheie_pereche(nume) };
        let fel = text_cerut(f, "fel")?;
        let i = match grup.iter().position(|g| g.0.egal(&k)) {
            Some(i) => i,
            None => {
                grup.push((k, Vec::new()));
                grup.len() - 1
            }
        };
        let v = &mut grup[i].1;
        let pune = |v: &mut Vec<(String, &'a V)>, cheie: String, f: &'a V| match v.iter_mut().find(|e| e.0 == cheie) {
            Some(e) => e.1 = f,
            None => v.push((cheie, f)),
        };
        if v.iter().any(|e| e.0 == fel) {
            pune(v, format!("{}_dublu", fel), f);
        }
        pune(v, fel, f);
    }
    let mut ordonat: Vec<(String, Vec<(String, &'a V)>)> = grup.into_iter().map(|(k, v)| (k.text(), v)).collect();
    ordonat.sort_by(|a, b| a.0.cmp(&b.0));
    let (mut bune, mut singure) = (Vec::new(), Vec::new());
    for (_k, v) in ordonat {
        let s = v.iter().find(|e| e.0 == "subiect").map(|e| e.1);
        let b = v.iter().find(|e| e.0 == "barem").map(|e| e.1);
        match (s, b) {
            (Some(s), Some(b)) => bune.push((s, b)),
            _ => singure.extend(v.iter().map(|e| e.1)),
        }
    }
    Ok((bune, singure))
}

fn examen_de(f: &V) -> Result<&'static str, Eroare> {
    let ex = camp(f, "examen")?;
    let pr = camp(f, "proba")?;
    Ok(match (ex.text().unwrap_or(""), pr.text().unwrap_or("")) {
        ("EN", "matematica") => "R4-EN-MAT",
        ("EN", "romana") => "R4-EN-RO",
        ("BAC", "matematica") => "R4-BAC-MAT",
        ("BAC", "romana") => "R4-BAC-RO",
        _ => return Err(py("KeyError")),
    })
}

type Itemi = (Vec<V>, Vec<Js>, usize, Vec<String>);

struct Context<'c, 'd> {
    tp: Tipare,
    citeste: &'c mut dyn FnMut(&str) -> Option<Vec<u8>>,
    cititor: &'d dyn Fn(&[u8]) -> Citire,
}

/// `_itemi(dest, man, extractor, scrie_text)`: itemii, rapoartele fișierelor, numărul perechilor și numele celor fără
/// pereche.
fn itemi_toate(cx: &mut Context, fisiere: &[V], rez: Option<&mut Rezultat>) -> Result<Itemi, Eroare> {
    let mut texte: Vec<(String, String)> = Vec::new();
    let mut traduse: Vec<(String, i64)> = Vec::new();
    let mut rapoarte: Vec<Js> = Vec::new();
    let mut rez = rez;
    for f in fisiere {
        let nume = camp_text(f, "nume")?;
        if alta_proba_e_c(nume) {
            continue;
        }
        let fl = camp_text(f, "fisier_local")?;
        let b = (cx.citeste)(fl).ok_or(py("FileNotFoundError"))?;
        let sha = sha256_hex(&b);
        let bun = matches!(camp(f, "sha256")?, V::Text(s) if *s == sha);
        if !bun {
            return Err(Eroare::Refuz(format!("REFUZ: {} nu are suma din manifest", fl)));
        }
        match (cx.cititor)(&b) {
            Citire::Text(t) => {
                if let Some(r) = rez.as_deref_mut() {
                    r.scrie(format!("text/{}.txt", sha), Vec::from(t.as_bytes()));
                }
                let c = cx.tp.curata(&t);
                match texte.iter_mut().find(|x| x.0 == sha) {
                    Some(x) => x.1 = c,
                    None => texte.push((sha.clone(), c)),
                }
                let n = semne_symbol_traduse(&t);
                match traduse.iter_mut().find(|x| x.0 == sha) {
                    Some(x) => x.1 = n,
                    None => traduse.push((sha.clone(), n)),
                }
            }
            Citire::Necitit(m) => {
                rapoarte.push(ob(vec![
                    ("fisier", Js::text(nume)),
                    ("sha256", Js::text(&sha)),
                    ("necitit", Js::Text(format!("propriu: {}", m))),
                ]));
            }
            Citire::Nesuportat(m) => return Err(Eroare::Nesuportat(m)),
        }
    }
    // [f for f in man["fisiere"] if f["sha256"] in texte and not alta_proba_e_c(f["nume"])]
    let mut alese = Vec::new();
    for f in fisiere {
        let in_texte = match camp(f, "sha256")? {
            V::Text(s) => texte.iter().any(|x| x.0 == *s),
            V::Lista(_) | V::Obiect(_) => return Err(py("TypeError")),
            _ => false,
        };
        if in_texte && !alta_proba_e_c(camp_text(f, "nume")?) {
            alese.push(Intrare { f });
        }
    }
    let (bune, singure) = perechi(&alese)?;
    let text_de = |f: &V| -> String {
        let s = f.cheie("sha256").ok().and_then(|x| x.text().ok()).unwrap_or("");
        texte.iter().find(|x| x.0 == s).map(|x| x.1.clone()).unwrap_or_default()
    };
    let traduse_de = |f: &V| -> i64 {
        let s = f.cheie("sha256").ok().and_then(|x| x.text().ok()).unwrap_or("");
        traduse.iter().find(|x| x.0 == s).map(|x| x.1).unwrap_or(0)
    };
    let mut itemi = Vec::new();
    for (sub, bar) in &bune {
        let ex = examen_de(sub)?;
        let e = text_cerut(sub, "examen")?;
        let an = an_str(camp(sub, "an")?);
        let se = text_cerut(sub, "sesiune")?;
        let doc_id = format!("r4-{}", cx.tp.id_doc(&format!("{}-{}-{}-{}", e, an, se, cheie_pereche(camp_text(sub, "nume")?))));
        let meta: Vec<(String, V)> = vec![
            (String::from("an"), camp(sub, "an")?.clone()),
            (String::from("sesiune"), camp(sub, "sesiune")?.clone()),
            (String::from("url_subiect"), camp(sub, "url")?.clone()),
            (String::from("url_barem"), camp(bar, "url")?.clone()),
            (String::from("sha256_subiect"), camp(sub, "sha256")?.clone()),
            (String::from("sha256_barem"), camp(bar, "sha256")?.clone()),
            (String::from("temei"), V::t(TEMEI)),
        ];
        let nume_s = js(camp(sub, "nume")?);
        let nume_b = js(camp(bar, "nume")?);
        let mut r = Raport { motive: Ordonat::default(), numarate: Numarate::new(), intrati: 0 };
        let ts = text_de(sub);
        let tb = text_de(bar);
        cx.tp.titluri(&ch(&ts), &mut r.numarate, "");
        cx.tp.titluri(&ch(&tb), &mut r.numarate, "barem: ");
        for (cine, f_) in [("subiect", *sub), ("barem", *bar)] {
            let n = traduse_de(f_);
            if n != 0 {
                adauga(&mut r.numarate, &format!("semne Symbol din zona privată traduse în {} (1.9)", cine), n);
            }
        }
        let noi = if ex == "R4-EN-MAT" || ex == "R4-EN-RO" {
            itemi_alegere(&cx.tp, &doc_id, ex, &ts, &tb, &meta, &mut r)
        } else {
            itemi_biti(&cx.tp, &doc_id, ex, &ts, &tb, &meta, &mut r)
        };
        itemi.extend(noi);
        rapoarte.push(ob(vec![
            ("subiect", nume_s),
            ("barem", nume_b),
            ("examen", Js::text(ex)),
            ("intrati", Js::Int(r.intrati as i128)),
            ("motive", r.motive.js()),
            ("numarate", js_numarate(&r.numarate)),
            ("extractor", Js::text("propriu")),
        ]));
    }
    let fara: Vec<String> = singure
        .iter()
        .map(|f| match camp(f, "nume") {
            Ok(V::Text(s)) => s.clone(),
            _ => String::new(),
        })
        .collect();
    Ok((itemi, rapoarte, bune.len(), fara))
}

fn text_v<'a>(r: &'a V, k: &str) -> &'a str {
    r.cheie(k).ok().and_then(|x| x.text().ok()).unwrap_or("")
}

fn amprenta(tp: &Tipare, r: &V) -> String {
    let t = format!("{}|{}", text_v(r, "prompt"), text_v(r, "raspuns"));
    let corect = match r.cheie("corect") {
        Ok(V::Bool(true)) => "True",
        Ok(V::Bool(false)) => "False",
        _ => "None",
    };
    let mut a = tp.fara_spatii_mic(&t);
    a.push('|');
    a.push_str(corect);
    a
}

/// `construieste(dest, extractor, al_doilea)`. `citeste(cale)` dă octeții unui fișier din `--dest` (None = lipsește);
/// `cititor` e cititorul PDF (de obicei [`crate::cititor_propriu`]).
pub fn construieste(
    citeste: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    cititor: &dyn Fn(&[u8]) -> Citire,
    extractor: &str,
    al_doilea: Option<&str>,
) -> Result<Rezultat, Eroare> {
    if extractor != "propriu" {
        return Err(nesuportat("extractorul poate fi doar „propriu” (pdftotext / pypdf sunt programe străine)"));
    }
    if al_doilea.is_some_and(|a| a != "propriu") {
        return Err(nesuportat("al doilea cititor poate fi doar „propriu” (pdftotext / pypdf sunt programe străine)"));
    }
    let man_b = citeste(MANIFEST_SURSE).ok_or(py("FileNotFoundError"))?;
    let man = json::citeste(&man_b)?;
    let fisiere: Vec<V> = match man.cheie("fisiere").map_err(Eroare::from)? {
        V::Lista(l) => l.clone(),
        _ => return Err(nesuportat("„fisiere” din manifest nu e listă")),
    };
    let mut cx = Context { tp: Tipare::nou(), citeste, cititor };
    let mut rez = Rezultat::default();
    let (itemi, rapoarte, n_perechi, fara) = itemi_toate(&mut cx, &fisiere, Some(&mut rez))?;
    let mut verificare = Js::Nul;
    if let Some(al) = al_doilea {
        let (itemi2, _r2, _b2, _s2) = itemi_toate(&mut cx, &fisiere, None)?;
        let mut a2: Vec<(String, String)> = Vec::new();
        for r in &itemi2 {
            let id = String::from(text_v(r, "id"));
            let a = amprenta(&cx.tp, r);
            match a2.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.1 = a,
                None => a2.push((id, a)),
            }
        }
        let mut grupuri: Vec<String> = Vec::new();
        for r in &itemi {
            let id = text_v(r, "id");
            if a2.iter().find(|x| x.0 == id).map(|x| &x.1) != Some(&amprenta(&cx.tp, r)) {
                return Err(nesuportat("al doilea cititor dă alte grupuri (raportul lor cere difflib)"));
            }
            let g = String::from(text_v(r, "grup"));
            if !grupuri.contains(&g) {
                grupuri.push(g);
            }
        }
        let mut doar2: Vec<String> = Vec::new();
        for r in &itemi2 {
            let g = String::from(text_v(r, "grup"));
            if !grupuri.contains(&g) && !doar2.contains(&g) {
                doar2.push(g);
            }
        }
        verificare = ob(vec![
            ("al_doilea_cititor", Js::text(al)),
            ("grupuri", Js::int(grupuri.len())),
            ("la_fel", Js::int(grupuri.len())),
            ("scoase_nepotrivire", Js::Lista(Vec::new())),
            ("de_ce_pe_scurt", Js::Obiect(Vec::new())),
            ("de_ce", Js::Obiect(Vec::new())),
            ("grupuri_doar_la_al_doilea", Js::int(doar2.len())),
        ]);
    }
    let mut vazute: Vec<String> = Vec::new();
    let mut unice: Vec<V> = Vec::new();
    for r in itemi {
        let id = String::from(text_v(&r, "id"));
        if vazute.contains(&id) {
            continue;
        }
        vazute.push(id);
        unice.push(r);
    }
    let text_itemi = note_r4::comun::scrie_jsonl(&unice)?;
    let itemi_b = Vec::from(text_itemi.as_bytes());
    let sha_itemi = sha256_hex(&itemi_b);
    let octeti_itemi = itemi_b.len();
    rez.scrie(String::from(ITEMI), itemi_b);
    let mut pe = Ordonat::default();
    for r in &unice {
        let biti = text_v(r, "conditie") == "biti";
        pe.adauga(text_v(r, "examen"), if biti || text_v(r, "id").ends_with("-v0") { 1 } else { 0 });
    }
    let mut prev = String::new();
    for r in unice.iter().take(200) {
        let corect = match r.cheie("corect") {
            Ok(V::Bool(true)) => "True",
            Ok(V::Bool(false)) => "False",
            _ => "None",
        };
        prev.push_str(&format!(
            "{}  corect={}\n  PROMPT: {}\n  RĂSPUNS: {}\n\n",
            text_v(r, "id"),
            corect,
            ultimele(text_v(r, "prompt"), 400),
            primele(text_v(r, "raspuns"), 300)
        ));
    }
    rez.scrie(String::from("previzualizare.txt"), Vec::from(prev.as_bytes()));
    let mut scoase_ec: Vec<String> = Vec::new();
    for f in &fisiere {
        let n = camp_text(f, "nume")?;
        if alta_proba_e_c(n) {
            scoase_ec.push(String::from(n));
        }
    }
    let raport = ob(vec![
        ("extractor_cerut", Js::text(extractor)),
        ("versiune", Js::text(VERSIUNE)),
        ("perechi", Js::int(n_perechi)),
        ("scoase_bac_e_c_istorie", Js::int(scoase_ec.len())),
        ("fara_pereche", Js::Lista(fara.iter().map(|x| Js::text(x)).collect())),
        ("itemi_pe_parte", pe.js()),
        ("verificare_al_doilea_cititor", verificare),
        ("fisiere", Js::Lista(rapoarte)),
    ]);
    let mut t = pyfmt::dumps(&raport, 1);
    t.push('\n');
    rez.scrie(String::from("raport_construire.json"), Vec::from(t.as_bytes()));
    let manifest = ob(vec![
        ("nume", Js::text("R4")),
        ("data_regulii", Js::text(DATA_REGULII)),
        ("sha256_manifest_surse", Js::Text(sha256_hex(&man_b))),
        ("desfacute", ob(vec![(ITEMI, ob(vec![("sha256", Js::Text(sha_itemi.clone())), ("octeti", Js::int(octeti_itemi))]))])),
        ("extractor", Js::text(extractor)),
        ("al_doilea_cititor", match al_doilea {
            Some(a) => Js::text(a),
            None => Js::Nul,
        }),
        ("itemi_pe_parte", pe.js()),
        (
            "format_prompt",
            Js::text(
                "alegere: «Text: …\\nÎntrebare: …\\nRăspuns:» (fără Text la matematică) + « varianta»; biți: prompt + text, biți doar pe răspuns",
            ),
        ),
        ("regula_taiere", Js::text("promptul lung se taie din STÂNGA până încape în context; răspunsul întreg")),
        (
            "nu_intra_in_antrenare",
            Js::Lista(vec![
                Js::text(
                    "tot ce e pe subiecte.edu.ro (EN, Bac, simulări, modele) și copiile lor (edupedu.ro, site-urile de știri, culegeri)",
                ),
                Js::text(ITEMI),
            ]),
        ),
        ("regula", Js::text("doar examen (Adrian, 23 dec 2026 10:48)")),
    ]);
    let mut t = pyfmt::dumps(&manifest, 1);
    t.push('\n');
    let man_iesire = Vec::from(t.as_bytes());
    let sha_man_iesire = sha256_hex(&man_iesire);
    rez.scrie(String::from("MANIFEST.json"), man_iesire);
    let sume = format!("{}  {}\n{}  {}\n{}  {}\n", sha_itemi, ITEMI, sha256_hex(&man_b), MANIFEST_SURSE, sha_man_iesire, "MANIFEST.json");
    rez.scrie(String::from("SHA256SUMS"), Vec::from(sume.as_bytes()));
    // main(): ce scrie pe ecran
    let mut e = String::new();
    compact(&ob(vec![("perechi", Js::int(n_perechi)), ("itemi_pe_parte", pe.js())]), &mut e);
    e.push('\n');
    e.push_str(&format!("fără pereche: {}; detalii în raport_construire.json; uitați-vă în previzualizare.txt\n", fara.len()));
    e.push_str(&sume);
    e.push('\n');
    rez.ecran = e;
    Ok(rez)
}
