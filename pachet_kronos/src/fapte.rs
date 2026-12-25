//! Faptele și perechile de chat ale conversației Kronos (veriga C2, runda a șaptea): `fapte_din` și pasul `perechi`
//! din `unelte/conversatie_chat.py` (cu `Random(1126)`), cu ajutoarele lor din `conversatie_text.py`
//! (`intrebari_din_text`), `conversatie_tipuri.py` (`extrage`, fără tipul „personaj”, pe care `fapte_din` îl sare) și
//! `romana_raspunsuri.py` (`norm`, `contine`, `substantiv`, `scurtata`, `valoare_cheie`). Scris de noi din citirea
//! uneltelor (`../FORMAT.md` §24), pe motorul [`crate::rex`]. Tiparele, listele și șabloanele sunt **datele** uneltelor,
//! copiate neschimbate de `proba/tabel_fapte.py` în `fapte_date.rs`.
//!
//! **Nu** face: examenul (`construieste_examen`: întrebări de examen, legea lui Kronos) și mulțimile de bucăți interzise
//! (cer fișierele examenelor, Î15).

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::fapte_date as d;
pub use crate::fapte_date::{FRACTIE_DEOPARTE, PLAFON_PE_TIP, SAMANTA_DEOPARTE, SAMANTA_GENERATOR};
use crate::json::Json;
use crate::pyjson;
use crate::pyrandom::PyRandom;
use crate::rex::{Potrivire, Regex};
use crate::text_py::{cuvinte, e_litera, mici, strip};
use crate::unicode_fapte::{FARA, MARE, MIC, MT};
use crate::wiki::{bucati, cheie_subiect, e_mare};

fn in_intervale(t: &[(u32, u32)], c: u32) -> bool {
    t.binary_search_by(|&(a, b)| {
        if b < c {
            core::cmp::Ordering::Less
        } else if a > c {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    })
    .is_ok()
}

fn ch(s: &str) -> Vec<char> {
    s.chars().collect()
}

fn lungime(s: &str) -> usize {
    s.chars().count()
}

fn re(t: &str, f: u32) -> Regex {
    Regex::nou(t, f).unwrap_or_else(|e| panic!("tiparul {} nu se compilează: {}", t, e.mesaj))
}

/// `s.rstrip(semne)`.
fn rstrip<'a>(s: &'a str, semne: &str) -> &'a str {
    s.trim_end_matches(|c| semne.contains(c))
}

/// `fara_diacritice(s)` (`romana_raspunsuri.py`): NFKD, fără caracterele cu `unicodedata.combining() ≠ 0`. Se face
/// caracter cu caracter: semnele combinante (singurele pe care NFKD le reordonează) dispar oricum.
pub fn fara_diacritice(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let u = c as u32;
        if (0xAC00..=0xD7A3).contains(&u) {
            // silabele Hangul: descompunerea algoritmică din standardul Unicode (§3.12)
            let i = u - 0xAC00;
            out.push(char::from_u32(0x1100 + i / 588).unwrap());
            out.push(char::from_u32(0x1161 + (i % 588) / 28).unwrap());
            if i % 28 != 0 {
                out.push(char::from_u32(0x11A7 + i % 28).unwrap());
            }
            continue;
        }
        match FARA.binary_search_by_key(&u, |&(x, _)| x) {
            Ok(i) => out.push_str(FARA[i].1),
            Err(_) => out.push(c),
        }
    }
    out
}

/// `s[0].upper() + s[1:]` (`cap`, `_intrebare`).
pub fn cap(s: &str) -> String {
    let mut it = s.chars();
    match it.next() {
        None => String::new(),
        Some(c) => {
            let mut out = String::new();
            match MARE.binary_search_by_key(&(c as u32), |&(x, _)| x) {
                Ok(i) => out.push_str(MARE[i].1),
                Err(_) => out.push(c),
            }
            out.push_str(it.as_str());
            out
        }
    }
}

/// `s.islower()` din Python (cel puțin o literă „cased”, niciuna mare sau „titlu”).
pub fn e_mic_tot(s: &str) -> bool {
    let mut cased = false;
    for c in s.chars() {
        let u = c as u32;
        if in_intervale(&MT, u) {
            return false;
        }
        if !cased && in_intervale(&MIC, u) {
            cased = true;
        }
    }
    cased
}

/// `s.isalpha()` din Python.
fn e_litere(s: &str) -> bool {
    !s.is_empty() && s.chars().all(e_litera)
}

/// `sablon.format(x=x, v=v)` pentru șabloanele uneltelor (doar `{x}`, `{v}`; valorile nu se mai citesc o dată).
fn formateaza(sablon: &str, x: &str, v: &str) -> String {
    let mut out = String::new();
    let mut rest = sablon;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let dupa = &rest[i..];
        if dupa.starts_with("{x}") {
            out.push_str(x);
        } else if dupa.starts_with("{v}") {
            out.push_str(v);
        } else {
            panic!("șablon cu alt câmp: {}", sablon);
        }
        rest = &dupa[3..];
    }
    out.push_str(rest);
    out
}

/// Un fapt, ca dicționarul din `fapte_din`: `tip`, `formulari`, `raspuns`, `cheie`, `categorie`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fapt {
    pub tip: String,
    pub formulari: Vec<String>,
    pub raspuns: String,
    pub cheie: String,
    pub categorie: String,
}

impl Fapt {
    /// Dicționarul (cheile în ordinea din unealtă: `categorie` e pusă la sfârșit).
    pub fn json(&self) -> Json {
        Json::obiect(vec![
            ("tip", Json::text(&self.tip)),
            ("formulari", Json::Lista(self.formulari.iter().map(|s| Json::text(s)).collect())),
            ("raspuns", Json::text(&self.raspuns)),
            ("cheie", Json::text(&self.cheie)),
            ("categorie", Json::text(&self.categorie)),
        ])
    }
}

/// Un candidat, ca un rând din `candidati.jsonl`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidat {
    pub x: String,
    pub tip: String,
    pub verb: String,
    pub prima: String,
    pub definitie: String,
    pub text: String,
    pub folosit_text: bool,
}

impl Candidat {
    pub fn din_json(j: &Json) -> Result<Candidat, String> {
        let t = |k: &str| -> Result<String, String> {
            j.cheie(k).and_then(|v| v.ca_text()).map(String::from).ok_or(format!("candidat fără „{}”", k))
        };
        Ok(Candidat {
            x: t("x")?,
            tip: t("tip")?,
            verb: t("verb")?,
            prima: t("prima")?,
            definitie: t("definitie")?,
            text: t("text")?,
            folosit_text: j.cheie("folosit_text").map(|v| v.adevarat()).unwrap_or(false),
        })
    }
}

/// O pereche de chat, ca `_pereche` (+ `id`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerecheChat {
    pub fel: String,
    pub tip: String,
    pub intrebare: String,
    pub raspuns: String,
    pub cheie: String,
    pub subiect: String,
    pub id: Option<String>,
}

/// `module.model_conversatie.intrebarea(text)` fără text alături.
pub fn intrebarea(text: &str) -> String {
    format!("Întrebare: {}\nRăspuns:", strip(text))
}

impl PerecheChat {
    fn nou(fel: &str, tip: &str, intrebare: String, raspuns: String, cheie: &str, subiect: &str) -> Self {
        PerecheChat {
            fel: String::from(fel),
            tip: String::from(tip),
            intrebare,
            raspuns,
            cheie: String::from(cheie),
            subiect: String::from(subiect),
            id: None,
        }
    }

    pub fn json(&self) -> Json {
        let mut v = vec![
            ("fel", Json::text(&self.fel)),
            ("tip", Json::text(&self.tip)),
            ("prompt", Json::text(&intrebarea(&self.intrebare))),
            ("intrebare", Json::text(&self.intrebare)),
            ("raspuns", Json::text(&self.raspuns)),
            ("cheie", Json::Lista(if self.cheie.is_empty() { vec![] } else { vec![Json::text(&self.cheie)] })),
            ("subiect", Json::text(&self.subiect)),
        ];
        if let Some(i) = &self.id {
            v.push(("id", Json::text(i)));
        }
        Json::obiect(v)
    }
}

/// O intrare a examenului, doar câmpurile pe care le citește `scoate_scurgeri` (fără examen nu se lucrează: Î15).
#[derive(Clone, Debug, Default)]
pub struct IntrareExamen {
    pub parte: String,
    pub intrebare: String,
    pub raspuns_asteptat: String,
    pub text_sursa: String,
    pub subiect: String,
}

struct Rx {
    t: BTreeMap<&'static str, Regex>,
}

impl Rx {
    fn g(&self, n: &str) -> &Regex {
        &self.t[n]
    }
}

/// Uneltele compilate o dată: tiparele, listele, șabloanele.
pub struct Fapte {
    rx: Rx,
    nume: Regex,
    sep_nume: Regex,
    mii: Regex,
    zecimale: Regex,
    nelitere: Regex,
    par_simpla: Regex,
    par_intreaga: Regex,
    spatiu_virgula: Regex,
    valoare_num: Regex,
    prefix_loc: Regex,
    premi: Regex,
    premiu_rau: Regex,
    nu_oras: Regex,
    despre: Vec<&'static str>,
    luni: BTreeSet<&'static str>,
    profesii: BTreeSet<&'static str>,
    adjective: BTreeSet<&'static str>,
}

/// Rezultatul lui `extrage`.
#[derive(Default)]
struct Info {
    cheie: String,
    raspuns: String,
    fel: &'static str,
    /// „personaj”: titlul filmului (`y`) sau „cunoscut / cunoscută” (`c`); gol la celelalte tipuri.
    y: String,
    c: String,
}

impl Default for Fapte {
    fn default() -> Self {
        Self::nou()
    }
}

fn grup(m: &Potrivire, g: usize, t: &[char]) -> Option<String> {
    m.text(g, t)
}

impl Fapte {
    pub fn nou() -> Fapte {
        let mut t = BTreeMap::new();
        for (n, p, f) in d::TIPARE.iter() {
            t.insert(*n, re(p, *f));
        }
        Fapte {
            rx: Rx { t },
            nume: re(d::NUME_TIPURI, 0),
            sep_nume: re(", | și |, și ", 0),
            mii: re(r"(?<=\d)[.\s](?=\d{3}\b)", 0),
            zecimale: re(r"(?<=\d),(?=\d)", 0),
            nelitere: re(r"[^a-z0-9_ ]+", 0),
            par_simpla: re(r"\([^)]*\)", 0),
            par_intreaga: re(r"\s*\([^()]*\)", 0),
            spatiu_virgula: re(r"\s+,", 0),
            valoare_num: re(r"^(?:La |În |Din )?(\d[\d.,]*)", 0),
            prefix_loc: re(r"^În (?:județul|comuna|regiunea) ", 0),
            premi: re(r"[Pp]remi", 0),
            premiu_rau: re(r" (?:la|de|din|al|a|pentru)$| la ", 0),
            nu_oras: re(r"\b(?:satul|comuna|comunei|ieșirea|lângă)\b", 0),
            despre: d::DESPRE.to_vec(),
            luni: d::LUNI.iter().copied().collect(),
            profesii: d::PROFESII.iter().copied().collect(),
            adjective: d::ADJECTIVE_INAINTE.iter().copied().collect(),
        }
    }

    fn sub(r: &Regex, cu: &str, s: &str) -> String {
        r.sub(cu, &ch(s)).unwrap()
    }

    // --- romana_raspunsuri.py -----------------------------------------------------------------------------------
    /// `norm(s)`: litere mici, fără diacritice, fără semne; numerele cu despărțitor de mii lipite.
    pub fn norm(&self, s: &str) -> String {
        let s = fara_diacritice(&mici(s));
        let s = Self::sub(&self.mii, "", &s);
        let s = Self::sub(&self.zecimale, "_", &s);
        let s = Self::sub(&self.nelitere, " ", &s);
        cuvinte(&s).collect::<Vec<_>>().join(" ")
    }

    /// `contine(raspuns, bucata)`: bucata apare în răspuns, ca cuvinte întregi (după `norm`).
    pub fn contine(&self, raspuns: &str, bucata: &str) -> bool {
        let b = self.norm(bucata);
        !b.is_empty() && format!(" {} ", self.norm(raspuns)).contains(&format!(" {} ", b))
    }

    /// `substantiv(propozitie)`: primul cuvânt după „este (un/o)”, sărind adjectivele dinainte.
    pub fn substantiv(&self, p: &str) -> String {
        let t = ch(&Self::sub(&self.par_simpla, "", p));
        let m = match self.rx.g("COPULA").search(&t) {
            None => return String::new(),
            Some(m) => m,
        };
        let mut c = grup(&m, 1, &t).unwrap_or_default();
        if self.adjective.contains(c.as_str()) {
            if let Some(g2) = grup(&m, 2, &t) {
                if !g2.is_empty() {
                    c = g2;
                }
            }
        }
        if lungime(&c) >= 3 && e_litere(&c) && e_mic_tot(&c) {
            c
        } else {
            String::new()
        }
    }

    /// `scurtata(propozitie, max_cuvinte, la_virgula)`.
    pub fn scurtata(&self, p: &str, max_cuvinte: usize, la_virgula: bool) -> Option<String> {
        let s0 = Self::sub(&self.par_intreaga, "", p);
        let s1 = cuvinte(&s0).collect::<Vec<_>>().join(" ");
        let s2 = String::from(rstrip(&s1, ".!? "));
        let s = Self::sub(&self.spatiu_virgula, ",", &s2);
        let mut w: Vec<&str> = cuvinte(&s).collect();
        let mut s = s.clone();
        if la_virgula || w.len() > max_cuvinte {
            for i in 6..w.len() {
                if w[i - 1].ends_with(',') {
                    w.truncate(i);
                    break;
                }
            }
            s = String::from(rstrip(&w.join(" "), ",;: "));
        }
        let n = cuvinte(&s).count();
        if !(4..=max_cuvinte).contains(&n) {
            return None;
        }
        Some(s + ".")
    }

    /// `valoare_cheie(raspuns)`: „În județul Alba.” → „Alba”, „1.204 locuitori.” → „1.204”.
    pub fn valoare_cheie(&self, raspuns: &str) -> String {
        let r = rstrip(strip(raspuns), ".");
        let t = ch(r);
        if let Some(m) = self.valoare_num.r#match(&t) {
            return String::from(rstrip(&grup(&m, 1, &t).unwrap(), ".,"));
        }
        let w: Vec<&str> = cuvinte(r).collect();
        for (i, c) in w.iter().enumerate() {
            let prima = c.chars().next();
            if matches!(prima, Some(x) if e_mare(x)) && (i > 0 || w.len() == 1) {
                return w[i..].join(" ");
            }
        }
        String::from(r)
    }

    // --- conversatie_text.py ----------------------------------------------------------------------------------
    /// `intrebari_din_text(...)`: doar (tip, răspuns), în ordine (întrebarea nu e folosită de `fapte_din`).
    fn intrebari_din_text(&self, text: &str, x: &str, tip: &str, prima: &str) -> Vec<(&'static str, String)> {
        let fara = ch(&Self::sub(self.rx.g("PARANTEZA"), "", text));
        let tt = ch(text);
        let mut q: Vec<(&'static str, String)> = vec![("definitie", String::from(prima))];
        let cauta = |n: &str, t: &[char]| self.rx.g(n).search(t);
        if tip == "loc" {
            if let Some(m) = cauta("JUDET", &fara) {
                let g = grup(&m, 1, &fara).unwrap();
                if g != x {
                    q.push(("judet", format!("În județul {}.", g)));
                }
            }
            if let Some(m) = cauta("COMUNA", &fara) {
                let g = grup(&m, 1, &fara).unwrap();
                if g != x {
                    q.push(("comuna", format!("În comuna {}.", g)));
                }
            }
            if let Some(m) = cauta("LOCUITORI", &fara) {
                q.push(("locuitori", format!("{}.", grup(&m, 0, &fara).unwrap())));
            }
            if let Some(m) = cauta("DISTANTA", &fara) {
                if grup(&m, 2, &fara).unwrap() != x {
                    q.push(("distanta", format!("La {}.", grup(&m, 1, &fara).unwrap())));
                }
            }
        }
        if tip == "loc" || tip == "ce" {
            if let Some(m) = cauta("REGIUNE", &fara) {
                let g = grup(&m, 1, &fara).unwrap();
                if g != x {
                    q.push(("regiune", format!("În regiunea {}.", g)));
                }
            }
            if let Some(m) = cauta("CAPITALA", &fara) {
                let g = grup(&m, 1, &fara).unwrap();
                if g != x {
                    q.push(("capitala", format!("{}.", g)));
                }
            }
            if let Some(m) = cauta("SUPRAFATA", &fara) {
                q.push(("suprafata", format!("{}.", grup(&m, 1, &fara).unwrap())));
            }
        }
        if tip == "om" {
            if let Some(m) = cauta("NASCUT", &tt) {
                q.push(("nascut", format!("În {}.", grup(&m, 1, &tt).unwrap())));
            }
            if let Some(m) = cauta("MURIT", &tt) {
                if text.contains("(n.") {
                    q.push(("murit", format!("În {}.", grup(&m, 1, &tt).unwrap())));
                }
            }
        }
        if tip == "ce" {
            for (nume, tipar) in [("regizat", "F_REGIZAT"), ("scris", "F_SCRIS"), ("fondat", "F_FONDAT"), ("dezvoltat", "F_DEZVOLTAT")] {
                if let Some(m) = cauta(tipar, &fara) {
                    let g = grup(&m, 1, &fara).unwrap();
                    if !g.contains(x) {
                        q.push((nume, format!("{}.", g)));
                    }
                }
            }
            if let Some(m) = cauta("OPERA", &fara) {
                q.push(("an", format!("Din {}.", grup(&m, 1, &fara).unwrap())));
            }
        }
        q
    }

    // --- conversatie_tipuri.py ----------------------------------------------------------------------------------
    /// `_PROPOZITII.split(t)` (`conversatie_wikipedia.py`).
    pub fn propozitii(&self, t: &str) -> Vec<String> {
        self.rx.g("PROPOZITII").split(&ch(t)).into_iter().map(|p| p.unwrap_or_default()).collect()
    }

    /// `_unic(rx, text, grup)`: potrivirea doar dacă toate potrivirile dau aceeași valoare a grupului; întoarce
    /// valorile grupurilor primei potriviri.
    fn unic(&self, rx: &Regex, t: &[char], g: usize) -> Option<Vec<Option<String>>> {
        let toate = rx.finditer(t);
        if toate.is_empty() {
            return None;
        }
        let valori: BTreeSet<Option<String>> = toate.iter().map(|m| grup(m, g, t)).collect();
        if valori.len() != 1 {
            return None;
        }
        Some((0..=rx.grupuri).map(|k| grup(&toate[0], k, t)).collect())
    }

    /// `_in_propozitie_despre_x(rx, fara, x)`: grupurile primei potriviri bune (sau None).
    fn in_propozitie_despre_x(&self, rx: &Regex, fara: &str, x: &str) -> Option<Vec<Option<String>>> {
        let xs: Vec<&str> = cuvinte(x).collect();
        for (k, p) in self.propozitii(fara).iter().enumerate() {
            if k > 0 && !(p.starts_with(x) || self.despre.iter().any(|d| p.starts_with(d))) {
                continue;
            }
            let pt = ch(p);
            if let Some(m) = rx.search(&pt) {
                let alt = self.rx.g("ALT_SUBIECT").search(&pt[..m.start()]);
                let rau = match alt {
                    Some(a) => {
                        let g = grup(&a, 1, &pt[..m.start()]).unwrap_or_default();
                        !xs.contains(&g.as_str())
                    }
                    None => false,
                };
                if !rau {
                    return Some((0..=rx.grupuri).map(|k| grup(&m, k, &pt)).collect());
                }
            }
        }
        None
    }

    /// `_lista_nume(sir)`: 2–6 nume despărțite de „, ” / „ și ”, exact cum scrie.
    fn lista_nume(&self, sir: &str) -> Option<String> {
        let t = ch(sir);
        let (mut poz, mut gasite, mut sfarsit) = (0usize, 0usize, 0usize);
        while gasite < 6 {
            let m = match self.nume.r#match(&t[poz..]) {
                None => break,
                Some(m) => m,
            };
            gasite += 1;
            sfarsit = poz + m.end();
            match self.sep_nume.r#match(&t[sfarsit..]) {
                None => break,
                Some(s) => poz = sfarsit + s.end(),
            }
        }
        if gasite < 2 {
            return None;
        }
        Some(t[..sfarsit].iter().collect())
    }

    fn extrage(&self, tip: &str, text: &str, x: &str, tip_subiect: &str, verb: &str) -> Option<Info> {
        let fara_s = Self::sub(self.rx.g("PARANTEZA"), "", text);
        let fara = ch(&fara_s);
        let prima_s = self.propozitii(&fara_s).into_iter().next().unwrap_or_default();
        let prima = ch(&prima_s);
        let prima_mic = ch(&mici(&prima_s));
        let timp = if verb == "este" || verb == "sunt" { "prezent" } else { "trecut" };
        let g = |n: &str| self.rx.g(n);
        let toate_tarile = g("TOATE_TARILE");
        let mut r: Option<Info> = None;
        let lui = |v: &Vec<Option<String>>, k: usize| v[k].clone().unwrap_or_default();
        if tip == "tara" && (tip_subiect == "loc" || tip_subiect == "ce") {
            let e_loc = tip_subiect == "loc" || g("E_LOC").search(&prima_mic).is_some();
            if e_loc && !prima_s.contains("originar") {
                if let Some(m) = self.unic(g("TARA"), &prima, 1) {
                    let tari: BTreeSet<String> =
                        toate_tarile.finditer(&prima).iter().map(|m| grup(m, 1, &prima).unwrap_or_default()).collect();
                    if tari.len() == 1 {
                        let c = lui(&m, 1);
                        r = Some(Info { raspuns: format!("În {}.", c), cheie: c, fel: "", ..Info::default() });
                    }
                }
            }
        } else if tip == "oras" && tip_subiect == "ce" {
            if let Some(m) = self.unic(g("SEDIU"), &fara, 1) {
                let c = lui(&m, 1);
                r = Some(Info { raspuns: format!("În {}.", c), cheie: c, fel: "sediu", ..Info::default() });
            } else if let Some(m) = self.unic(g("IN_ORAS"), &prima, 1) {
                if self.nu_oras.search(&prima).is_none() {
                    let c = lui(&m, 1);
                    r = Some(Info { raspuns: format!("În {}.", c), cheie: c, fel: "loc", ..Info::default() });
                }
            }
            if let Some(i) = &r {
                if toate_tarile.search(&ch(&i.cheie)).is_some() {
                    r = None;
                }
            }
        } else if tip == "premiu" && (tip_subiect == "ce" || tip_subiect == "om") {
            let medalie = if fara_s.matches("medali").count() == 1 {
                self.in_propozitie_despre_x(g("MEDALIE"), &fara_s, x)
            } else {
                None
            };
            if let Some(m) = medalie {
                let c = lui(&m, 1);
                r = Some(Info { raspuns: format!("{}.", cap(&c)), cheie: c, fel: "medalie", ..Info::default() });
            } else if self.premi.finditer(&fara).len() == 1 {
                if let Some(m) = self.in_propozitie_despre_x(g("PREMIU"), &fara_s, x) {
                    let c = String::from(strip(&lui(&m, 1)));
                    if self.premiu_rau.search(&ch(&c)).is_none() {
                        r = Some(Info { raspuns: format!("{}.", cap(&c)), cheie: c, fel: "premiu", ..Info::default() });
                    }
                }
            }
        } else if tip == "actori" && tip_subiect == "ce" {
            if let Some(m) = g("ACTORI").search(&fara) {
                if let Some(lista) = self.lista_nume(&grup(&m, 1, &fara).unwrap()) {
                    r = Some(Info { raspuns: format!("{}.", lista), cheie: lista, fel: "", ..Info::default() });
                }
            }
        } else if tip == "profesie" && tip_subiect == "om" {
            let e_prof = |w: &str| {
                let w = mici(w);
                w != "fost" && w != "fostă" && self.profesii.contains(w.as_str())
            };
            if let Some(m) = g("PROF_FRAZA").search(&prima) {
                let g2 = grup(&m, 2, &prima).unwrap();
                if e_prof(&g2) {
                    let mut c = g2;
                    if let Some(g3) = grup(&m, 3, &prima) {
                        if !g3.is_empty() && e_prof(&g3) {
                            c = format!("{} și {}", c, g3);
                        }
                    }
                    r = Some(Info { raspuns: format!("{}.", cap(&c)), cheie: c, fel: timp, ..Info::default() });
                }
            }
        } else if tip == "post" && tip_subiect == "om" {
            if let Some(m) = self.unic(g("POST"), &fara, 2) {
                let g1 = lui(&m, 1);
                let fel = if ["joacă", "evoluează", "activează"].contains(&g1.as_str()) { "prezent" } else { "trecut" };
                let c = lui(&m, 2);
                r = Some(Info { raspuns: format!("{}.", cap(&c)), cheie: c, fel, ..Info::default() });
            }
        } else if tip == "pictor" && tip_subiect == "ce" && g("E_PICTURA").search(&prima_mic).is_some() {
            if let Some(m) = g("PICTOR").search(&fara) {
                let nume = (1..=g("PICTOR").grupuri).filter_map(|k| grup(&m, k, &fara)).find(|s| !s.is_empty());
                let nume = nume.expect("StopIteration în unealtă");
                r = Some(Info { raspuns: format!("{}.", nume), cheie: nume, fel: "", ..Info::default() });
            }
        } else if tip == "producator" && tip_subiect == "ce" {
            if let Some(m) = self.unic(g("PRODUS"), &fara, 1) {
                let c = lui(&m, 1);
                r = Some(Info { raspuns: format!("{}.", c), cheie: c, fel: "", ..Info::default() });
            }
        } else if tip == "functie" && tip_subiect == "om" {
            if let Some(m) = self.in_propozitie_despre_x(g("FUNCTIE"), &fara_s, x) {
                if cuvinte(&lui(&m, 2)).count() >= 2 {
                    let g1 = lui(&m, 1);
                    let fel = if ["este", "deține funcția de", "ocupă funcția de"].contains(&g1.as_str()) { "prezent" } else { "trecut" };
                    let c = String::from(strip(&lui(&m, 2)));
                    r = Some(Info { raspuns: format!("{}.", cap(&c)), cheie: c, fel, ..Info::default() });
                }
            }
        } else if tip == "canal" && tip_subiect == "ce" && g("E_EMISIUNE").search(&prima_mic).is_some() {
            if let Some(m) = self.unic(g("CANAL"), &fara, 1) {
                let c = lui(&m, 1);
                if !self.luni.contains(c.as_str()) && toate_tarile.fullmatch(&ch(&c)).is_none() {
                    r = Some(Info { raspuns: format!("Pe {}.", c), cheie: c, fel: "", ..Info::default() });
                }
            }
        } else if tip == "personaj" && tip_subiect == "om" {
            // rândurile 306–313: întâi „rolul / personajul X din <titlu>”, apoi „cunoscut pentru rolul X”
            if let Some(m) = g("ROL_FILM").search(&fara) {
                let t = grup(&m, 2, &fara).filter(|t| !t.is_empty()).or_else(|| grup(&m, 3, &fara)).unwrap_or_default();
                let titlu = Self::sub(g("MIC_TITLU_SFARSIT"), "", strip(&t));
                if !titlu.is_empty() && !x.contains(titlu.as_str()) && !titlu.contains(x) {
                    let c = grup(&m, 1, &fara).unwrap();
                    r = Some(Info { raspuns: format!("{}.", c), cheie: c, fel: "film", y: titlu, ..Info::default() });
                }
            }
            if r.is_none() {
                if let Some(m) = g("ROL_CUNOSCUT").search(&fara) {
                    let c = grup(&m, 2, &fara).unwrap();
                    r = Some(Info { raspuns: format!("{}.", c), cheie: c, fel: "cunoscut", c: grup(&m, 1, &fara).unwrap(),
                                    ..Info::default() });
                }
            }
        } else if tip == "castigator" && tip_subiect == "ce" && g("E_COMPETITIE").search(&prima).is_some() {
            let m = self.unic(g("CASTIGAT_DE"), &fara, 1).or_else(|| self.unic(g("CASTIGATOR"), &fara, 1));
            if let Some(m) = m {
                let c = lui(&m, 1);
                r = Some(Info { raspuns: format!("{}.", c), cheie: c, fel: "", ..Info::default() });
            }
        } else if tip == "sot" && tip_subiect == "om" {
            let mic = mici(&fara_s);
            let n = mic.matches("căsători").count() + mic.matches("soți").count() + mic.matches("soțul").count();
            if n <= 1 && !mic.contains("recăsători") {
                if let Some(m) = g("CASATORIT").search(&fara) {
                    let c = grup(&m, 2, &fara).unwrap();
                    r = Some(Info { raspuns: format!("Cu {}.", c), cheie: c, fel: "cu", ..Info::default() });
                } else if let Some(m) = self.in_propozitie_despre_x(g("SOTIA_LUI"), &fara_s, x) {
                    let c = lui(&m, 1);
                    r = Some(Info { raspuns: format!("{}.", c), cheie: c, fel: "sotia_lui", ..Info::default() });
                }
            }
        }
        let r = r?;
        let c = &r.cheie;
        if lungime(c) < 2 || !text.contains(c.as_str()) || x.contains(c.as_str()) || c.contains(x) {
            return None;
        }
        Some(r)
    }

    /// `extrage(tip, text, x, tip_subiect, verb)` (`conversatie_tipuri.py`), ca dicționarul uneltei: `cheie`, `raspuns`,
    /// `fel` și, la „personaj”, `y` (filmul) sau `c`; `None` dacă nu se găsește nimic.
    pub fn extrage_json(&self, tip: &str, text: &str, x: &str, tip_subiect: &str, verb: &str) -> Option<Json> {
        let i = self.extrage(tip, text, x, tip_subiect, verb)?;
        let mut v = alloc::vec![("cheie", Json::Text(i.cheie)), ("raspuns", Json::Text(i.raspuns)), ("fel", Json::text(i.fel))];
        if tip == "personaj" && i.fel == "film" {
            v.push(("y", Json::Text(i.y)));
        }
        if tip == "personaj" && i.fel == "cunoscut" {
            v.push(("c", Json::Text(i.c)));
        }
        Some(Json::obiect(v))
    }

    // --- conversatie_chat.py ----------------------------------------------------------------------------------
    fn formulari(cheie: &str) -> Vec<String> {
        d::FORMULARI.iter().find(|(k, _)| *k == cheie).unwrap().1.iter().map(|s| String::from(*s)).collect()
    }

    fn formulari_definitie(a: &Candidat) -> Vec<String> {
        if a.tip != "om" {
            return Self::formulari("definitie_ce");
        }
        Self::formulari(if a.verb == "a fost" || a.verb == "au fost" { "definitie_om_a" } else { "definitie_om_e" })
    }

    /// `fapte_din(a)`: toate faptele unui articol, în ordinea din unealtă.
    pub fn fapte_din(&self, a: &Candidat) -> Vec<Fapt> {
        let (x, text) = (a.x.as_str(), a.text.as_str());
        let mut fapte: Vec<Fapt> = Vec::new();
        let norm_text = self.norm(text);
        for (t, raspuns) in self.intrebari_din_text(text, x, &a.tip, &a.prima) {
            if t == "definitie" {
                let gen = self.substantiv(&a.prima);
                let s = self.scurtata(&a.prima, 20, true);
                if let Some(s) = s {
                    if !gen.is_empty() && self.contine(&s, &gen) {
                        fapte.push(Fapt {
                            tip: String::from("definitie"),
                            formulari: Self::formulari_definitie(a),
                            raspuns: s,
                            cheie: gen,
                            categorie: String::new(),
                        });
                    }
                }
                continue;
            }
            let sablon = match d::RASPUNS.iter().find(|(k, _)| *k == t) {
                None => continue,
                Some((_, s)) => *s,
            };
            let v = if ["judet", "comuna", "regiune"].contains(&t) {
                String::from(rstrip(&Self::sub(&self.prefix_loc, "", &raspuns), "."))
            } else if ["nascut", "murit", "an", "locuitori"].contains(&t) {
                self.valoare_cheie(&raspuns)
            } else {
                String::from(rstrip(&raspuns, "."))
            };
            if v.is_empty() || !norm_text.contains(self.norm(&v).as_str()) {
                continue;
            }
            let cheie = if t == "suprafata" { self.valoare_cheie(&v) } else { v.clone() };
            fapte.push(Fapt {
                tip: String::from(t),
                formulari: Self::formulari(t),
                raspuns: formateaza(sablon, x, &v),
                cheie,
                categorie: String::new(),
            });
        }
        let mut vazute: Vec<&str> = Vec::new();
        for (t, _, _) in d::GENERATOR.iter() {
            if vazute.contains(t) {
                continue;
            }
            vazute.push(t);
            if *t == "personaj" {
                continue;
            }
            let info = match self.extrage(t, text, x, &a.tip, &a.verb) {
                None => continue,
                Some(i) => i,
            };
            let felur = d::GENERATOR.iter().find(|(tt, f, _)| tt == t && *f == info.fel);
            let felur = match felur {
                Some((_, _, v)) if !v.is_empty() => v,
                _ => continue,
            };
            let formulari = felur.iter().map(|s| s.replace("{c}", "")).collect();
            fapte.push(Fapt { tip: String::from(*t), formulari, raspuns: info.raspuns, cheie: info.cheie, categorie: String::new() });
        }
        let norm_x = self.norm(x);
        let mut fapte: Vec<Fapt> =
            fapte.into_iter().filter(|f| f.tip == "definitie" || !norm_x.contains(self.norm(&f.cheie).as_str())).collect();
        for f in fapte.iter_mut() {
            f.categorie = String::from(d::CATEGORIE.iter().find(|(k, _)| *k == f.tip).unwrap().1);
        }
        fapte
    }

    fn intrebare(sablon: &str, x: &str) -> String {
        cap(&formateaza(sablon, x, ""))
    }

    /// `perechi_fapte(cand, deoparte, rng, plafon)`: perechile și numărătoarea pe tip (în ordinea `sorted`).
    pub fn perechi_fapte(&self, cand: &[Candidat], deoparte: &BTreeSet<String>, rng: &mut PyRandom, plafon: usize)
        -> (Vec<PerecheChat>, Vec<(String, usize, usize)>) {
        let mut pe_tip: BTreeMap<String, Vec<(usize, Fapt)>> = BTreeMap::new();
        for (i, a) in cand.iter().enumerate() {
            if deoparte.contains(&cheie_subiect(&a.x)) {
                continue;
            }
            for f in self.fapte_din(a) {
                pe_tip.entry(f.tip.clone()).or_default().push((i, f));
            }
        }
        let mut perechi = Vec::new();
        let mut numar = Vec::new();
        for (t, lista) in pe_tip.iter_mut() {
            shuffle(rng, lista);
            for (i, f) in lista.iter().take(plafon) {
                let a = &cand[*i];
                let k = rng.choice(f.formulari.len());
                perechi.push(PerecheChat::nou("chat_fapt", t, Self::intrebare(&f.formulari[k], &a.x), f.raspuns.clone(), &f.cheie, &a.x));
            }
            numar.push((t.clone(), lista.len(), plafon.min(lista.len())));
        }
        (perechi, numar)
    }

    /// `alege_deoparte(cand, rng, fractie)`: subiectele ținute deoparte (sortate).
    pub fn alege_deoparte(cand: &[Candidat], rng: &mut PyRandom, fractie: f64) -> Result<Vec<String>, String> {
        let mut pool: Vec<String> = cand.iter().filter(|a| !a.folosit_text).map(|a| a.x.clone()).collect();
        pool.sort();
        let cate = round_par(fractie * cand.len() as f64);
        let k = cate.min(pool.len() as u64);
        let mut alese: Vec<String> = rng.sample(pool.len() as u64, k)?.into_iter().map(|i| pool[i as usize].clone()).collect();
        alese.sort();
        Ok(alese)
    }

    /// `scoate_scurgeri(perechi, examen)`: perechile fără bucăți de 8 cuvinte comune cu examenul și fără întrebări
    /// notate ale examenului; întoarce și câte au ieșit.
    pub fn scoate_scurgeri(&self, perechi: Vec<PerecheChat>, examen: &[IntrareExamen]) -> (Vec<PerecheChat>, usize) {
        let (b_ex, q_ex) = self.examen_bucati(examen);
        let n = perechi.len();
        let bune: Vec<PerecheChat> = perechi
            .into_iter()
            .filter(|p| !self.are_bucata(p, &b_ex) && !q_ex.contains(&self.norm(ultima_intrebare(&p.intrebare))))
            .collect();
        let scoase = n - bune.len();
        (bune, scoase)
    }

    fn examen_bucati(&self, examen: &[IntrareExamen]) -> (BTreeSet<String>, BTreeSet<String>) {
        let mut b = BTreeSet::new();
        for p in examen {
            for camp in [&p.intrebare, &p.raspuns_asteptat, &p.text_sursa] {
                b.extend(bucati(camp, 8));
            }
        }
        let q = examen.iter().filter(|p| p.parte == "a" || p.parte == "b").map(|p| self.norm(&p.intrebare)).collect();
        (b, q)
    }

    fn are_bucata(&self, p: &PerecheChat, b_ex: &BTreeSet<String>) -> bool {
        bucati(&p.intrebare, 8).iter().chain(bucati(&p.raspuns, 8).iter()).any(|x| b_ex.contains(x))
    }

    /// `verifica_scurgeri(perechi, examen)`: cele trei numărători, în ordinea cheilor din unealtă.
    pub fn verifica_scurgeri(&self, perechi: &[PerecheChat], examen: &[IntrareExamen]) -> [(&'static str, usize); 3] {
        let (b_ex, q_ex) = self.examen_bucati(examen);
        let q_gen: BTreeSet<String> = perechi.iter().map(|p| self.norm(ultima_intrebare(&p.intrebare))).collect();
        let deop: BTreeSet<String> = examen.iter().filter(|p| !p.subiect.is_empty()).map(|p| cheie_subiect(&p.subiect)).collect();
        [
            ("perechi_cu_bucata_de_8_din_examen", perechi.iter().filter(|p| self.are_bucata(p, &b_ex)).count()),
            ("intrebari_examen_care_apar_in_generator", q_ex.intersection(&q_gen).count()),
            (
                "perechi_despre_subiecte_din_examen",
                perechi.iter().filter(|p| deop.contains(&cheie_subiect(&p.subiect)) && !p.subiect.is_empty()).count(),
            ),
        ]
    }
}

fn ultima_intrebare(q: &str) -> &str {
    let u = q.rsplit('\n').next().unwrap_or("");
    u.strip_prefix("Întrebare: ").unwrap_or(u)
}

/// `round(x)` din Python pentru x ≥ 0 (la jumătate: spre numărul par).
fn round_par(x: f64) -> u64 {
    let j = x as u64;
    let r = x - j as f64;
    if r > 0.5 || (r == 0.5 && j % 2 == 1) {
        j + 1
    } else {
        j
    }
}

/// `rng.shuffle(x)` din Python 3.12.
pub fn shuffle<T>(rng: &mut PyRandom, x: &mut [T]) {
    for i in (1..x.len()).rev() {
        let j = rng.randrange(i as u64 + 1) as usize;
        x.swap(i, j);
    }
}

fn social(dic: &'static [(&'static str, &'static [&'static str])], c: &str) -> &'static [&'static str] {
    dic.iter().find(|(k, _)| *k == c).unwrap().1
}

/// `perechi_sociale(rng, ori)`.
pub fn perechi_sociale(rng: &mut PyRandom, ori: usize) -> Vec<PerecheChat> {
    let mut v = Vec::new();
    for (c, intrebari) in d::SOCIAL_INTREBARI.iter() {
        let rasp = social(&d::SOCIAL_RASPUNSURI, c);
        for q in intrebari.iter() {
            for _ in 0..ori {
                let r = rasp[rng.choice(rasp.len())];
                v.push(PerecheChat::nou("chat_social", c, String::from(*q), String::from(r), "", ""));
            }
        }
    }
    let r_ce = social(&d::SOCIAL_RASPUNSURI, "ce_faci");
    for s in social(&d::SOCIAL_INTREBARI, "salut") {
        for f in social(&d::SOCIAL_INTREBARI, "ce_faci") {
            let q = if s.ends_with('!') || !s.contains(',') {
                format!("{}! {}", s.trim_end_matches('!'), f)
            } else {
                format!("{} {}", s, f)
            };
            let a = ["Salut!", "Bună!"][rng.choice(2)];
            let b = r_ce[rng.choice(r_ce.len())];
            v.push(PerecheChat::nou("chat_social", "salut_ce_faci", q, format!("{} {}", a, b), "", ""));
        }
    }
    v
}

/// `perechi_dialog(fapte, rng, cate)`.
pub fn perechi_dialog(fapte: &[PerecheChat], rng: &mut PyRandom, cate: usize) -> Vec<PerecheChat> {
    let si = social(&d::SOCIAL_INTREBARI, "salut");
    let sr = social(&d::SOCIAL_RASPUNSURI, "salut");
    let mi = social(&d::SOCIAL_INTREBARI, "multumesc");
    let mr = social(&d::SOCIAL_RASPUNSURI, "multumesc");
    let mut v = Vec::new();
    for k in 0..cate {
        let f = &fapte[rng.choice(fapte.len())];
        let salut = si[rng.choice(si.len())];
        let r_salut = sr[rng.choice(sr.len())];
        let mersi = mi[rng.choice(mi.len())];
        let r_mersi = mr[rng.choice(mr.len())];
        let (q, r, tip) = match k % 3 {
            0 => (format!("{}\nRăspuns: {}\nÎntrebare: {}", salut, r_salut, f.intrebare), f.raspuns.clone(), "salut_fapt"),
            1 => (
                format!("{}\nRăspuns: {}\nÎntrebare: {}\nRăspuns: {}\nÎntrebare: {}", salut, r_salut, f.intrebare, f.raspuns, mersi),
                String::from(r_mersi),
                "salut_fapt_multumesc",
            ),
            _ => (format!("{}\nRăspuns: {}\nÎntrebare: {}", f.intrebare, f.raspuns, mersi), String::from(r_mersi), "fapt_multumesc"),
        };
        v.push(PerecheChat::nou("chat_dialog", tip, q, r, "", &f.subiect));
    }
    v
}

/// Ce scrie pasul `perechi`: `perechi.jsonl` și `perechi_info.json` (fără `secunde`, ora rulării).
pub struct PasPerechi {
    pub perechi: Vec<PerecheChat>,
    pub jsonl: String,
    pub info: Json,
}

/// Numărătoarea `dict(Counter(...))`: cheile în ordinea primei apariții.
fn numara<'a>(it: impl Iterator<Item = &'a str>) -> Json {
    let mut v: Vec<(String, Json)> = Vec::new();
    for k in it {
        match v.iter_mut().find(|(x, _)| x == k) {
            Some(p) => {
                if let Json::Int(n) = &mut p.1 {
                    *n += 1;
                }
            }
            None => v.push((String::from(k), Json::Int(1))),
        }
    }
    Json::Obiect(v)
}

/// Pasul `perechi` al lui `conversatie_chat.py` (`main`), pe candidați, titlurile ținute deoparte și examen;
/// `sha_examen` / `sha_deoparte` = SHA-256 ale celor două fișiere (doar se scriu în `perechi_info.json`).
pub fn pas_perechi(f: &Fapte, cand: &[Candidat], titluri_deoparte: &[String], examen: &[IntrareExamen], sha_examen: &str,
                   sha_deoparte: &str) -> Result<PasPerechi, String> {
    let deoparte: BTreeSet<String> = titluri_deoparte.iter().map(|t| cheie_subiect(t)).collect();
    let mut rng = PyRandom::new(d::SAMANTA_GENERATOR);
    let (fapte, numar) = f.perechi_fapte(cand, &deoparte, &mut rng, d::PLAFON_PE_TIP);
    let sociale = perechi_sociale(&mut rng, 15);
    let dialog = perechi_dialog(&fapte, &mut rng, fapte.len() / 10);
    let mut toate = fapte;
    toate.extend(sociale);
    toate.extend(dialog);
    let (mut toate, scoase) = f.scoate_scurgeri(toate, examen);
    shuffle(&mut rng, &mut toate);
    for (i, p) in toate.iter_mut().enumerate() {
        p.id = Some(format!("chat_{:06}", i));
    }
    let mut jsonl = String::new();
    for p in &toate {
        jsonl.push_str(&pyjson::scrie_pe_rand(&p.json()));
        jsonl.push('\n');
    }
    let verif = f.verifica_scurgeri(&toate, examen);
    let ex = PyRandom::new(1160).sample(toate.len() as u64, 20)?;
    let sha_perechi = crate::sha256::hex(&crate::sha256::sha256(jsonl.as_bytes()));
    let info = Json::obiect(vec![
        ("nota", Json::text("S116: perechile de chat fără text alături, random.Random(1126).")),
        ("pe_fel", numara(toate.iter().map(|p| p.fel.as_str()))),
        ("pe_tip", numara(toate.iter().map(|p| p.tip.as_str()))),
        (
            "fapte_pe_tip",
            Json::Obiect(
                numar
                    .iter()
                    .map(|(t, a, b)| {
                        (t.clone(), Json::obiect(vec![("disponibile", Json::Int(*a as i64)), ("alese", Json::Int(*b as i64))]))
                    })
                    .collect(),
            ),
        ),
        ("scoase_pentru_scurgeri", Json::Int(scoase as i64)),
        ("verificare_scurgeri", Json::Obiect(verif.iter().map(|(k, n)| (String::from(*k), Json::Int(*n as i64))).collect())),
        ("exemple_random_1160", Json::Lista(ex.iter().map(|&i| toate[i as usize].json()).collect())),
        (
            "sha256",
            Json::obiect(vec![
                ("perechi", Json::text(&sha_perechi)),
                ("examen", Json::text(sha_examen)),
                ("deoparte", Json::text(sha_deoparte)),
            ]),
        ),
    ]);
    Ok(PasPerechi { perechi: toate, jsonl, info })
}
