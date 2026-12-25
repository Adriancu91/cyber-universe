//! Conversația C3 fără examene (runda a opta): generatoarele și amestecul pasului `formulari4` (S131) din
//! `unelte/conversatie_chat.py` — șabloanele S124 / S127 (`formulari_calcule_s124`, `formulari_calcule_s127`,
//! `sociale_s124`, `_unice`, `formulare_fara_numere`), `interzise_s127`, `numere_calcul`, `perechi_calcule_s124`,
//! `perechi_sociale_s124` (cu `Random(1131)`), filtrele de scurgeri (`scurgeri_formulari`, `indici_scurgeri_calcule`,
//! `indici_bucati_s127`), `randuri_amestec_s129`, amestecarea și cele trei fișiere. Scris de noi din citirea uneltei
//! (`../FORMAT.md` §25); listele de la nivelul modulului sunt **datele** uneltei, copiate de `proba/tabel_formulari.py`
//! în `formulari_date.rs`.
//!
//! **Examenele nu sunt aici** (nota centrului 23:39, Î16): tot ce vine din ele intră ca [`FiltruExamene`], mulțimi gata
//! făcute (Kronos le face pe mașina lui cu [`FiltruExamene::din_examene`], din fișierele lui). Din runda a noua face și
//! `antrenare_info.json` ([`antrenare_info`]: numărarea simbolurilor, verificarea finală pe fișierul scris, exemplele),
//! cu sumele SHA-256 ale examenelor date ca text (le calculează Kronos pe fișierele lui).

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::fapte::{cap, intrebarea, shuffle, Fapte};
use crate::fapte_date::{SOCIAL_INTREBARI, SOCIAL_RASPUNSURI};
pub use crate::formulari_date::{BUCATA_S127, COTE_CALCULE5, ORI_CALCULE5, ORI_CHAT5, ORI_R2_6, SAMANTA_FORMULARI4};
use crate::formulari_date as d;
use crate::json::Json;
use crate::pyjson;
use crate::pyrandom::PyRandom;
use crate::text_py::{cuvinte, mici, strip};
use crate::tokenizer::Tokenizer;
use crate::wiki::bucati;

/// (a, b, operația): o pereche de numere interzisă.
pub type Triplet = (i64, i64, String);
/// Șabloanele pe operație / intenție, în ordinea uneltei.
pub type Sabloane = Vec<(String, Vec<String>)>;

/// `s.format(a=a, b=b)` pentru șabloanele uneltei (au doar `{a}` și `{b}`; vezi `proba/tabel_formulari.py`).
fn cu_numere(s: &str, a: &str, b: &str) -> String {
    s.replace("{a}", a).replace("{b}", b)
}

/// `formulare_fara_numere(intrebare)`: `norm`, `_` → spațiu, numerele → „n”, spațiile strânse. După `norm` rămân doar
/// `[a-z0-9_ ]`, deci `\d+` prinde doar cifre ASCII.
pub fn formulare_fara_numere(f: &Fapte, q: &str) -> String {
    let n = f.norm(q).replace('_', " ");
    let mut s = String::with_capacity(n.len() + 8);
    let mut in_numar = false;
    for c in n.chars() {
        if c.is_ascii_digit() {
            if !in_numar {
                s.push_str(" N ");
                in_numar = true;
            }
        } else {
            in_numar = false;
            s.push(c);
        }
    }
    cuvinte(&s).collect::<Vec<_>>().join(" ").replace('N', "n")
}

fn forma_sablon(f: &Fapte, s: &str) -> String {
    formulare_fara_numere(f, &cu_numere(s, "3", "7"))
}

/// `_unice(lista, cheie)`: prima apariție a fiecărei chei, în ordine.
fn unice(lista: Vec<String>, cheie: impl Fn(&str) -> String) -> Vec<String> {
    let mut vazute = BTreeSet::new();
    let mut r = Vec::new();
    for x in lista {
        if vazute.insert(cheie(&x)) {
            r.push(x);
        }
    }
    r
}

fn din(dic: &[(&'static str, &'static [&'static str])], k: &str) -> &'static [&'static str] {
    dic.iter().find(|(c, _)| *c == k).map(|x| x.1).unwrap_or(&[])
}

fn texte(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| String::from(*s)).collect()
}

/// `formulari_calcule_s124()`.
pub fn formulari_calcule_s124(f: &Fapte) -> Sabloane {
    let mut r = Vec::new();
    for (op, vechi) in d::FORMULARI_CALCULE.iter() {
        let mut lista = texte(vechi);
        for e in din(&d::EXPRESII_CALCUL, op) {
            for c in d::CADRE_CALCUL {
                lista.push(c.replace("{E}", e));
            }
        }
        lista.extend(texte(din(&d::VERBALE_CALCUL, op)));
        r.push((String::from(*op), unice(lista, |s| forma_sablon(f, s))));
    }
    r
}

/// `_cu_prefix(prefix, v)`.
fn cu_prefix(prefix: &str, v: &str) -> String {
    if prefix.is_empty() || v.starts_with('{') || d::NUME_PROPRII.iter().any(|n| v.starts_with(n)) {
        return format!("{}{}", prefix, v);
    }
    format!("{}{}", prefix, prima_mica(v))
}

/// `v[0].lower() + v[1:]`.
fn prima_mica(v: &str) -> String {
    let mut it = v.chars();
    match it.next() {
        None => String::new(),
        Some(c) => {
            let mut b = [0u8; 4];
            format!("{}{}", mici(c.encode_utf8(&mut b)), it.as_str())
        }
    }
}

/// `formulari_calcule_s127()`.
pub fn formulari_calcule_s127(f: &Fapte) -> Sabloane {
    let s124 = formulari_calcule_s124(f);
    let mut r = Vec::new();
    for (op, vechi) in s124 {
        let mut lista = vechi.clone();
        for e in din(&d::EXPRESII_CALCUL2, &op) {
            for c in d::CADRE_CALCUL.iter().chain(d::CADRE_CALCUL2.iter()) {
                lista.push(c.replace("{E}", e));
            }
        }
        for v in din(&d::VERBALE_CALCUL2, &op) {
            for p in d::PREFIXE_VERBALE2 {
                lista.push(cu_prefix(p, v));
            }
        }
        r.push((op, unice(lista, |s| forma_sablon(f, s))));
    }
    r
}

fn cu_adresare(baza: &str, adresare: &str, semn: &str) -> String {
    if adresare.is_empty() {
        format!("{}{}", baza, semn)
    } else {
        format!("{}, {}{}", baza, adresare, semn)
    }
}

/// `f"{p + ', ' if p else ''}{b if not p else b[0].lower() + b[1:]}"`.
fn cu_inceput(p: &str, b: &str) -> String {
    if p.is_empty() {
        String::from(b)
    } else {
        format!("{}, {}", p, prima_mica(b))
    }
}

fn cu_timp(b: &str, t: &str) -> String {
    if t.is_empty() {
        String::from(b)
    } else {
        format!("{} {}", b, t)
    }
}

/// `sociale_s124()`: întrebările sociale pe intenție (listele sunt cele din funcția uneltei, scrise aici; proba de aur
/// le compară cu ale ei).
pub fn sociale_s124(f: &Fapte) -> Sabloane {
    let adr = ["", "Kronos", "prietene"];
    let mut salut = Vec::new();
    for b in ["Salut", "Bună", "Bună ziua", "Bună dimineața", "Bună seara", "Hei", "Salutare", "Servus"] {
        for a in adr {
            salut.push(cu_adresare(b, a, "!"));
        }
    }
    for b in ["Salut", "Bună", "Bună ziua", "Hei", "Salutare"] {
        for c in ["sunt eu", "am o întrebare pentru tine", "ai puțin timp", "putem vorbi", "vreau să te întreb ceva",
                  "ești liber"] {
            salut.push(format!("{}, {}!", b, c));
        }
    }
    let mut ce_faci = Vec::new();
    for b in ["Ce faci", "Ce mai faci", "Cum ești", "Cum te simți", "Cum îți merge", "Cum o mai duci", "Ești bine",
              "Totul bine", "Cum stai"] {
        for t in ["", "azi", "astăzi"] {
            for a in ["", "Kronos"] {
                ce_faci.push(cu_adresare(&cu_timp(b, t), a, "?"));
            }
        }
    }
    let mut multumesc = Vec::new();
    for b in ["Mulțumesc", "Mersi", "Îți mulțumesc", "Mulțumesc mult", "Mersi frumos", "Vă mulțumesc",
              "Îți mulțumesc mult"] {
        for t in ["", "pentru răspuns", "pentru informație", "pentru lămurire"] {
            for a in ["", "Kronos"] {
                multumesc.push(cu_adresare(&cu_timp(b, t), a, "!"));
            }
        }
    }
    let mut la_revedere = Vec::new();
    for b in ["La revedere", "Pa", "Pe curând", "Ne vedem", "Noapte bună", "O zi bună", "Numai bine", "Toate cele bune",
              "Ne vedem curând"] {
        for p in ["", "Plec acum", "Am terminat"] {
            for a in ["", "Kronos"] {
                let coada = if a.is_empty() { String::new() } else { format!(", {}", a) };
                la_revedere.push(format!("{}{}!", cu_inceput(p, b), coada));
            }
        }
    }
    let mut cine_esti = Vec::new();
    for b in ["Cine ești", "Cine ești tu", "Ce ești", "Cum te cheamă", "Cum te numești", "Care e numele tău",
              "Care este numele tău", "Ești un om", "Ești om sau program", "Cine te-a făcut", "Ești un program",
              "Cine te-a programat", "Ce fel de model ești"] {
        for p in ["", "Spune-mi", "Hei", "Kronos"] {
            cine_esti.push(format!("{}?", cu_inceput(p, b)));
        }
    }
    let mut ce_poti = Vec::new();
    for b in ["Ce poți face", "Ce știi să faci", "La ce mă poți ajuta", "Cu ce mă poți ajuta", "Ce poți face pentru mine",
              "Ce întrebări pot să îți pun", "Ce fel de întrebări știi", "Cum mă poți ajuta", "Cu ce mă ajuți",
              "Ce știi să faci bine"] {
        for p in ["", "Spune-mi", "Hei", "Kronos"] {
            ce_poti.push(format!("{}?", cu_inceput(p, b)));
        }
    }
    let mut nu_stiu = Vec::new();
    for o in ["casa mea", "geanta mea", "bicicleta mea", "pisica mea", "ușa mea", "cana mea", "umbrela mea"] {
        nu_stiu.push(format!("Ce culoare are {}?", o));
    }
    for p in ["vecinul meu", "fratele meu", "colegul meu", "unchiul meu", "profesorul meu"] {
        nu_stiu.push(format!("Cum îl cheamă pe {}?", p));
    }
    for x in ["bani în portofel", "prieteni", "pantofi", "nepoți"] {
        nu_stiu.push(format!("Câți {} am?", x));
    }
    for v in ["mănânc", "fac", "port", "cumpăr"] {
        nu_stiu.push(format!("Ce o să {} mâine?", v));
    }
    for o in ["telefonul", "ochelarii", "umbrela", "portofelul", "cheile mașinii"] {
        nu_stiu.push(format!("Unde am pus {}?", o));
    }
    for x in ["culoare", "animal", "oraș", "cuvânt"] {
        nu_stiu.push(format!("La ce {} mă gândesc acum?", x));
    }
    for p in ["vecinul meu", "fratele meu", "colega mea"] {
        nu_stiu.push(format!("Ce a mâncat {} ieri?", p));
    }
    let noi = [("salut", salut), ("ce_faci", ce_faci), ("multumesc", multumesc), ("la_revedere", la_revedere),
               ("cine_esti", cine_esti), ("ce_poti", ce_poti), ("nu_stiu", nu_stiu)];
    let mut r = Vec::new();
    for (c, vechi) in SOCIAL_INTREBARI.iter() {
        let mut lista = texte(vechi);
        lista.extend(noi.iter().find(|(k, _)| k == c).map(|x| x.1.clone()).unwrap_or_default());
        r.push((String::from(*c), unice(lista, |s| f.norm(s))));
    }
    r
}

/// Ce se scoate pentru examene, gata făcut (Kronos îl face din fișierele lui cu [`FiltruExamene::din_examene`]).
#[derive(Clone, Debug, Default)]
pub struct FiltruExamene {
    /// Formele fără numere ale șabloanelor de calcul din examene (`scoate_sabloane_examen`, `f_calc`).
    pub forme_calcule: BTreeSet<String>,
    /// Întrebările sociale din examene, după `norm` (`f_soc`).
    pub forme_sociale: BTreeSet<String>,
    /// `interzise(ex_calc_tot) | interzise_examen(ex_form_tot)` (înainte de `interzise_s127`).
    pub interzise: BTreeSet<Triplet>,
    /// `scurgeri_formulari`: bucățile de 8 și de 6 cuvinte ale întrebărilor, întrebările după `norm`, perechile de numere.
    pub b8_formulari: BTreeSet<String>,
    pub b6_formulari: BTreeSet<String>,
    pub q_formulari: BTreeSet<String>,
    pub triplete_formulari: BTreeSet<Triplet>,
    /// `indici_scurgeri_calcule`: `bucati_examen(examen_chat)` ∪ bucățile întrebărilor de calcule, întrebările (a) / (b)
    /// după `norm`, întrebările de calcule cu litere mici și spațiile strânse, perechile de numere.
    pub b8_chat_calcule: BTreeSet<String>,
    pub q_chat: BTreeSet<String>,
    pub q_calcule: BTreeSet<String>,
    pub triplete_calcule: BTreeSet<Triplet>,
    /// `bucati_examene_s127([ex_form, ex_calc, ex_chat])` (6 cuvinte).
    pub b6_toate: BTreeSet<String>,
    /// Pentru verificarea finală din `antrenare_info.json` (runda a noua): `bucati_examen(examen_chat)` și bucățile de 8
    /// ale întrebărilor de calcule, separat (`scurgeri_calcule` le numără separat), și
    /// `bucati_examene_s127([ex_form, ex_calc, ex_chat], 8)`.
    pub b8_chat: BTreeSet<String>,
    pub b8_calc: BTreeSet<String>,
    pub b8_toate: BTreeSet<String>,
}

fn camp<'a>(p: &'a Json, k: &str) -> &'a str {
    // `p.get(k, "") or ""`
    p.cheie(k).and_then(|v| v.ca_text()).unwrap_or("")
}

fn camp_cerut<'a>(p: &'a Json, k: &str) -> Result<&'a str, String> {
    // `p[k]` (KeyError în Python dacă lipsește)
    p.cheie(k).and_then(|v| v.ca_text()).ok_or_else(|| format!("lipsește „{}”", k))
}

fn triplet(p: &Json, ka: &str, kb: &str, kop: &str) -> Result<Triplet, String> {
    let a = p.cheie(ka).and_then(|v| v.ca_i64()).ok_or_else(|| format!("lipsește „{}”", ka))?;
    let b = p.cheie(kb).and_then(|v| v.ca_i64()).ok_or_else(|| format!("lipsește „{}”", kb))?;
    Ok((a, b, String::from(camp_cerut(p, kop)?)))
}

/// `texte_din_json(valoare)` (`genereaza_conversatie.py`): toate textele, în adâncime, în ordine.
fn texte_din_json<'a>(v: &'a Json, out: &mut Vec<&'a str>) {
    match v {
        Json::Text(t) => out.push(t),
        Json::Obiect(kv) => kv.iter().for_each(|(_, x)| texte_din_json(x, out)),
        Json::Lista(xs) => xs.iter().for_each(|x| texte_din_json(x, out)),
        _ => {}
    }
}

fn lista<'a>(v: &'a Json, k: &str) -> Result<&'a [Json], String> {
    match v.cheie(k) {
        Some(Json::Lista(xs)) => Ok(xs),
        _ => Err(format!("lipsește lista „{}”", k)),
    }
}

/// `p["intrebare"].split("\n")[-1].removeprefix("Întrebare: ")`.
fn ultima(q: &str) -> &str {
    let u = q.rsplit('\n').next().unwrap_or("");
    u.strip_prefix("Întrebare: ").unwrap_or(u)
}

fn mici_strans(s: &str) -> String {
    cuvinte(&mici(s)).collect::<Vec<_>>().join(" ")
}

impl FiltruExamene {
    /// Fără examene: nu se scoate nimic.
    pub fn gol() -> Self {
        Self::default()
    }

    /// Mulțimile, făcute ca în `_pas_amestec_s129` din cele trei examene (`examen_formulari.json` întreg,
    /// `perechi` din `examen_calcule.json` și din `examen_chat.json`), din `FORMULARI_NOI` (`unelte/examen_calcule.py`)
    /// și `EXAMEN_SOCIAL`. `interzise` vine gata făcut (`interzise` + `interzise_examen`, ale examenelor; nu sunt aici).
    /// Se rulează de Kronos, cu fișierele lui; aici doar pe filtrul de probă.
    pub fn din_examene(f: &Fapte, ex_form_tot: &Json, ex_calc: &[Json], ex_chat: &[Json], formulari_noi: &Json,
                       examen_social: &Json, interzise: BTreeSet<Triplet>) -> Result<Self, String> {
        let mut r = FiltruExamene { interzise, ..Self::default() };
        let mut sabloane = Vec::new();
        for dic in [ex_form_tot.cheie("sabloane_calcule").ok_or("lipsește „sabloane_calcule”")?, formulari_noi] {
            if let Json::Obiect(kv) = dic {
                for (_, fs) in kv {
                    if let Json::Lista(xs) = fs {
                        sabloane.extend(xs.iter().filter_map(|x| x.ca_text()));
                    }
                }
            }
        }
        r.forme_calcule = sabloane.iter().map(|s| forma_sablon(f, s)).collect();
        let ex_form = lista(ex_form_tot, "perechi")?;
        for p in ex_form {
            if camp_cerut(p, "parte")? == "social" {
                r.forme_sociale.insert(f.norm(camp_cerut(p, "intrebare")?));
            }
        }
        if let Json::Obiect(kv) = examen_social {
            for (_, qs) in kv {
                if let Json::Lista(xs) = qs {
                    r.forme_sociale.extend(xs.iter().filter_map(|x| x.ca_text()).map(|q| f.norm(q)));
                }
            }
        }
        for p in ex_form {
            let q = camp_cerut(p, "intrebare")?;
            r.b8_formulari.extend(bucati(q, 8));
            r.b6_formulari.extend(bucati(q, 6));
            r.q_formulari.insert(f.norm(q));
            if camp_cerut(p, "parte")? == "calcul" {
                r.triplete_formulari.insert(triplet(p, "a", "b", "operatie")?);
            }
        }
        for p in ex_chat {
            for c in ["intrebare", "raspuns_asteptat", "text_sursa"] {
                r.b8_chat_calcule.extend(bucati(camp(p, c), 8));
                r.b8_chat.extend(bucati(camp(p, c), 8));
            }
            let parte = camp_cerut(p, "parte")?;
            if parte == "a" || parte == "b" {
                r.q_chat.insert(f.norm(camp_cerut(p, "intrebare")?));
            }
        }
        for p in ex_calc {
            let q = camp_cerut(p, "intrebare")?;
            r.b8_chat_calcule.extend(bucati(q, 8));
            r.b8_calc.extend(bucati(q, 8));
            r.q_calcule.insert(mici_strans(q));
            r.triplete_calcule.insert(triplet(p, "a", "b", "operatie")?);
        }
        for ex in [ex_form, ex_calc, ex_chat] {
            for p in ex {
                let mut t = Vec::new();
                texte_din_json(p, &mut t);
                for x in t {
                    r.b6_toate.extend(bucati(x, BUCATA_S127));
                    r.b8_toate.extend(bucati(x, 8));
                }
            }
        }
        Ok(r)
    }

    fn atinge(&self, b: &BTreeSet<String>, cu: &BTreeSet<String>) -> bool {
        !cu.is_empty() && b.iter().any(|x| cu.contains(x))
    }

    /// `cu_scurgeri(perechi)` din `_pas_amestec_s129`: indicii perechilor care ating un examen.
    pub fn cu_scurgeri(&self, f: &Fapte, perechi: &[Json]) -> Result<BTreeSet<usize>, String> {
        let mut rau = BTreeSet::new();
        for (i, p) in perechi.iter().enumerate() {
            let campuri = [camp(p, "intrebare"), camp(p, "raspuns"), camp(p, "text")];
            let b8: Vec<BTreeSet<String>> = campuri.iter().map(|t| bucati(t, 8)).collect();
            let b6: Vec<BTreeSet<String>> = campuri.iter().map(|t| bucati(t, BUCATA_S127)).collect();
            let calcul = camp(p, "fel") == "chat_calcul";
            let tr = if calcul { Some(triplet_pereche(p)?) } else { None };
            // scurgeri_formulari
            let mut e = b8.iter().any(|b| self.atinge(b, &self.b8_formulari))
                || b6.iter().any(|b| self.atinge(b, &self.b6_formulari))
                || self.q_formulari.contains(&f.norm(ultima(campuri[0])))
                || tr.as_ref().map_or(false, |t| self.triplete_formulari.contains(t));
            // indici_scurgeri_calcule (p["intrebare"], p["raspuns"] sunt cerute, ca în Python, pentru fiecare pereche)
            let q = camp_cerut(p, "intrebare")?;
            let rsp = camp_cerut(p, "raspuns")?;
            if !e {
                let mut b = bucati(q, 8);
                b.extend(bucati(rsp, 8));
                let u = ultima(q);
                e = self.atinge(&b, &self.b8_chat_calcule)
                    || self.q_chat.contains(&f.norm(u))
                    || self.q_calcule.contains(&mici_strans(u))
                    || tr.as_ref().map_or(false, |t| self.triplete_calcule.contains(t));
            }
            // indici_bucati_s127(perechi, b6)
            if !e {
                e = b6.iter().any(|b| self.atinge(b, &self.b6_toate));
            }
            if e {
                rau.insert(i);
            }
        }
        Ok(rau)
    }
}

/// `(*p["numere"], p["tip"])`.
fn triplet_pereche(p: &Json) -> Result<Triplet, String> {
    match p.cheie("numere") {
        Some(Json::Lista(xs)) if xs.len() == 2 => {
            let a = xs[0].ca_i64().ok_or("numere")?;
            let b = xs[1].ca_i64().ok_or("numere")?;
            Ok((a, b, String::from(camp_cerut(p, "tip")?)))
        }
        _ => Err(String::from("pereche de calcul fără „numere” [a, b]")),
    }
}

/// `scoate_sabloane_examen(calc, soc, ex_form)` cu formele date: (calcule, sociale, ce s-a scos).
pub fn scoate_sabloane(f: &Fapte, calc: &Sabloane, soc: &Sabloane, filtru: &FiltruExamene)
                       -> (Sabloane, Sabloane, Vec<String>) {
    let mut scoase = Vec::new();
    let mut calc2 = Vec::new();
    for (op, fs) in calc {
        let bune: Vec<String> =
            fs.iter().filter(|s| !filtru.forme_calcule.contains(&forma_sablon(f, s))).cloned().collect();
        scoase.extend(fs.iter().filter(|s| !bune.contains(s)).cloned());
        calc2.push((op.clone(), bune));
    }
    let mut soc2 = Vec::new();
    for (c, qs) in soc {
        let bune: Vec<String> = qs.iter().filter(|q| !filtru.forme_sociale.contains(&f.norm(q))).cloned().collect();
        scoase.extend(qs.iter().filter(|q| !bune.contains(q)).cloned());
        soc2.push((c.clone(), bune));
    }
    (calc2, soc2, scoase)
}

/// `interzise_s127(interzise)`: la adunare și înmulțire se interzic și perechile întoarse.
pub fn interzise_s127(interzise: &BTreeSet<Triplet>) -> BTreeSet<Triplet> {
    let mut r = interzise.clone();
    for (a, b, op) in interzise {
        if op == "adunare" || op == "inmultire" {
            r.insert((*b, *a, op.clone()));
        }
    }
    r
}

fn rezultat(op: &str, a: i64, b: i64) -> i64 {
    match op {
        "adunare" => a + b,
        "scadere" => a - b,
        "inmultire" => a * b,
        _ => a.div_euclid(b), // `a // b`, aici a, b > 0
    }
}

/// `numere_calcul(op, rng, k)`.
fn numere_calcul(op: &str, rng: &mut PyRandom, k: usize) -> Result<(i64, i64), String> {
    if op == "adunare" || op == "scadere" {
        let m = [20i64, 100, 1000][k % 3];
        if op == "adunare" {
            let a = rng.randint(1, m - 1)?;
            return Ok((a, rng.randint(1, m - a)?));
        }
        let a = rng.randint(2, m)?;
        return Ok((a, rng.randint(1, a - 1)?));
    }
    if op == "inmultire" {
        let a = rng.randint(1, 12)?;
        return Ok((a, rng.randint(1, 12)?));
    }
    let b = rng.randint(2, 12)?;
    let q = rng.randint(1, 100)?;
    Ok((b * q, b))
}

/// `_pereche(fel, tip, intrebare, raspuns, cheie)` ca obiect JSON, cu cheile în ordinea uneltei.
fn pereche(fel: &str, tip: &str, intrebare: &str, raspuns: &str, cheie: &str) -> Vec<(String, Json)> {
    vec![
        (String::from("fel"), Json::text(fel)),
        (String::from("tip"), Json::text(tip)),
        (String::from("prompt"), Json::text(&intrebarea(intrebare))),
        (String::from("intrebare"), Json::text(intrebare)),
        (String::from("raspuns"), Json::text(raspuns)),
        (String::from("cheie"), Json::Lista(if cheie.is_empty() { vec![] } else { vec![Json::text(cheie)] })),
        (String::from("subiect"), Json::text("")),
    ]
}

fn semn(op: &str) -> &'static str {
    d::SEMN.iter().find(|(k, _)| *k == op).map(|x| x.1).unwrap_or("?")
}

/// `perechi_calcule_s124(rng, interzise, cate, formulari)`.
pub fn perechi_calcule_s124(rng: &mut PyRandom, interzise: &BTreeSet<Triplet>, cate: &[(&str, usize)],
                            formulari: &Sabloane) -> Result<Vec<Vec<(String, Json)>>, String> {
    let mut perechi = Vec::new();
    for &(op, n) in cate {
        let opt = |a: i64, b: i64| (a, b, String::from(op));
        let alese: Vec<(i64, i64)> = if op == "inmultire" {
            let mut permise: Vec<(i64, i64)> = (1..13)
                .flat_map(|a| (1..13).map(move |b| (a, b)))
                .filter(|&(a, b)| !interzise.contains(&opt(a, b)))
                .collect();
            if permise.is_empty() && n > 0 {
                return Err(String::from("înmulțire: nicio pereche permisă"));
            }
            shuffle(rng, &mut permise);
            (0..n).map(|i| permise[i % permise.len()]).collect()
        } else {
            let (mut v, mut k) = (Vec::new(), 0usize);
            while v.len() < n {
                let (a, b) = numere_calcul(op, rng, k)?;
                k += 1;
                if !interzise.contains(&opt(a, b)) {
                    v.push((a, b));
                }
            }
            v
        };
        let fs = &formulari.iter().find(|(k, _)| k == op).ok_or("operație fără șabloane")?.1;
        if fs.is_empty() && !alese.is_empty() {
            return Err(format!("{}: niciun șablon rămas", op));
        }
        for (a, b) in alese {
            let r = rezultat(op, a, b);
            let (sa, sb, sr) = (format!("{}", a), format!("{}", b), format!("{}", r));
            let mut q = cu_numere(&fs[rng.choice(fs.len())], &sa, &sb);
            // `q[0].upper() + q[1:] if not q[0].isdigit() and rng.random() < 0.7 else q` (random() doar dacă nu e cifră;
            // primul caracter e al unui șablon sau o cifră ASCII)
            let cifra = q.chars().next().map_or(false, |c| c.is_ascii_digit());
            if !cifra && rng.random() < 0.7 {
                q = cap(&q);
            }
            let rs = d::RASPUNS_CALCULE[rng.choice(d::RASPUNS_CALCULE.len())];
            let raspuns = rs.replace("{a}", &sa).replace("{b}", &sb).replace("{r}", &sr).replace("{s}", semn(op));
            let mut p = pereche("chat_calcul", op, &q, &raspuns, &sr);
            p.push((String::from("numere"), Json::Lista(vec![Json::Int(a), Json::Int(b)])));
            perechi.push(p);
        }
    }
    Ok(perechi)
}

/// `perechi_sociale_s124(rng, sociale, ori_vechi, combinatii)`.
pub fn perechi_sociale_s124(rng: &mut PyRandom, sociale: &Sabloane, ori_vechi: usize, combinatii: usize)
                            -> Result<Vec<Vec<(String, Json)>>, String> {
    let mut perechi = Vec::new();
    for (c, qs) in sociale {
        let vechi = SOCIAL_INTREBARI.iter().find(|(k, _)| k == c).map_or(0, |x| x.1.len());
        let rasp = din(&SOCIAL_RASPUNSURI, c);
        let total = qs.len().max(ori_vechi * vechi);
        let mut ordine = qs.clone();
        shuffle(rng, &mut ordine);
        if ordine.is_empty() && total > 0 {
            return Err(format!("{}: nicio întrebare rămasă", c));
        }
        for i in 0..total {
            let r = rasp[rng.choice(rasp.len())];
            perechi.push(pereche("chat_social", c, &ordine[i % ordine.len()], r, ""));
        }
    }
    let gol: Vec<String> = Vec::new();
    let ia = |k: &str| sociale.iter().find(|(c, _)| c == k).map(|x| &x.1).unwrap_or(&gol).clone();
    let (salut, ce_faci) = (ia("salut"), ia("ce_faci"));
    let r_ce = din(&SOCIAL_RASPUNSURI, "ce_faci");
    for _ in 0..combinatii {
        if salut.is_empty() || ce_faci.is_empty() {
            return Err(String::from("salut / ce_faci goale"));
        }
        let s = &salut[rng.choice(salut.len())];
        let fc = &ce_faci[rng.choice(ce_faci.len())];
        let q = format!("{}! {}", s.trim_end_matches('!'), fc);
        let a = ["Salut!", "Bună!"][rng.choice(2)];
        let b = r_ce[rng.choice(r_ce.len())];
        perechi.push(pereche("chat_social", "salut_ce_faci", &q, &format!("{} {}", a, b), ""));
    }
    Ok(perechi)
}

/// `str.splitlines()` din Python: despărțitorii `\n`, `\r`, `\r\n`, `\x0b`, `\x0c`, `\x1c`–`\x1e`, `\x85`, U+2028, U+2029.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let b = s.as_bytes();
    let (mut start, mut i) = (0usize, 0usize);
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        let l = c.len_utf8();
        if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            v.push(&s[start..i]);
            i += l;
            if c == '\r' && i < s.len() && b[i] == b'\n' {
                i += 1;
            }
            start = i;
        } else {
            i += l;
        }
    }
    if start < s.len() {
        v.push(&s[start..]);
    }
    v
}

/// Ce intră în pasul `formulari4` (S131) / `formulari3` (S129), în afară de examene.
pub struct IntrareAmestec<'a> {
    /// `lucru/conversatie_chat/perechi.jsonl` (C2, pasul `perechi`), textul întreg.
    pub s116: &'a str,
    /// `lucru/romana_raspunsuri_r2/antrenare.jsonl` (C1), octeții (UTF-8).
    pub r2: &'a [u8],
    pub filtru: &'a FiltruExamene,
    /// 1131 la `formulari4`, 1129 la `formulari3`.
    pub samanta: i128,
    /// 3 la `formulari4`, 2 la `formulari3`.
    pub ori_r2: usize,
    /// „6” la `formulari4`, „5” la `formulari3`.
    pub sufix_id: &'a str,
}

/// Ce scrie pasul (fără `antrenare_info.json`).
pub struct IesireAmestec {
    pub perechi_calcule: String,
    pub perechi_sociale: String,
    pub antrenare: String,
    /// `sabloane_pe_operatie`, `sabloane_scoase_fiindca_sunt_in_examene`.
    pub sabloane_pe_operatie: Vec<(String, usize)>,
    pub sabloane_scoase: Vec<String>,
    /// `scoase_pentru_scurgeri`: chat, calcule, r2.
    pub scoase: [usize; 3],
    pub perechi_chat: usize,
    pub perechi_calcule_n: usize,
    pub perechi_din_text: usize,
    pub perechi_total: usize,
    /// Listele de după scoaterea scurgerilor (pentru `antrenare_info.json`): chat (cu sociale), calcule, r2 citit.
    pub chat: Vec<Json>,
    pub calc: Vec<Json>,
    pub vechi: Vec<Json>,
    /// `Counter(p["tip"] for p in calc)`, în ordinea primei apariții.
    pub pe_operatie: Vec<(String, usize)>,
}

fn obiect(p: Vec<(String, Json)>) -> Json {
    Json::Obiect(p)
}

fn pune_id(p: &mut Vec<(String, Json)>, id: String) {
    if let Some(x) = p.iter_mut().find(|(k, _)| k == "id") {
        x.1 = Json::Text(id);
    } else {
        p.push((String::from("id"), Json::Text(id)));
    }
}

fn scoate(v: Vec<Json>, rau: &BTreeSet<usize>) -> Vec<Json> {
    v.into_iter().enumerate().filter(|(i, _)| !rau.contains(i)).map(|(_, p)| p).collect()
}

/// `_pas_amestec_s129` fără examene (le ia din `filtru`) și fără numărarea simbolurilor / `antrenare_info.json`.
pub fn pas_amestec(f: &Fapte, x: &IntrareAmestec) -> Result<IesireAmestec, String> {
    let mut rng = PyRandom::new(x.samanta);
    // 1. șabloanele
    let soc_s = scoate_sabloane(f, &formulari_calcule_s124(f), &sociale_s124(f), x.filtru).1;
    let (calc_s, soc_s, scoase_sabloane) = scoate_sabloane(f, &formulari_calcule_s127(f), &soc_s, x.filtru);
    let numaratoare = calc_s
        .iter()
        .map(|(op, fs)| (op.clone(), fs.iter().map(|s| forma_sablon(f, s)).collect::<BTreeSet<_>>().len()))
        .collect();
    // 2. perechile noi
    let interz = interzise_s127(&x.filtru.interzise);
    let mut calc = perechi_calcule_s124(&mut rng, &interz, &COTE_CALCULE5, &calc_s)?;
    let mut sociale = perechi_sociale_s124(&mut rng, &soc_s, 15, 170)?;
    for (i, p) in calc.iter_mut().enumerate() {
        pune_id(p, format!("calc{}_{:06}", x.sufix_id, i));
    }
    for (i, p) in sociale.iter_mut().enumerate() {
        pune_id(p, format!("social{}_{:06}", x.sufix_id, i));
    }
    let mut chat: Vec<Json> = Vec::new();
    for r in splitlines(x.s116) {
        if strip(r).is_empty() {
            continue;
        }
        let p = crate::json::citeste(r)?;
        if camp(&p, "fel") != "chat_social" {
            chat.push(p);
        }
    }
    chat.extend(sociale.into_iter().map(obiect));
    let calc: Vec<Json> = calc.into_iter().map(obiect).collect();
    // 3. scurgerile
    let r2_text = core::str::from_utf8(x.r2).map_err(|_| String::from("r2 nu e UTF-8"))?;
    let vechi_randuri: Vec<&str> = splitlines(r2_text).into_iter().filter(|r| !strip(r).is_empty()).collect();
    let vechi: Vec<Json> = vechi_randuri.iter().map(|r| crate::json::citeste(r)).collect::<Result<_, _>>()?;
    let rau_chat = x.filtru.cu_scurgeri(f, &chat)?;
    let chat = scoate(chat, &rau_chat);
    let rau_calc = x.filtru.cu_scurgeri(f, &calc)?;
    let calc = scoate(calc, &rau_calc);
    let rau_r2 = x.filtru.cu_scurgeri(f, &vechi)?;
    let vechi_randuri: Vec<&str> =
        vechi_randuri.into_iter().enumerate().filter(|(i, _)| !rau_r2.contains(i)).map(|(_, r)| r).collect();
    let vechi = scoate(vechi, &rau_r2);
    let nu_scrie = chat.iter().chain(calc.iter()).filter(|p| f.norm(camp(p, "raspuns")).starts_with("nu scrie in text")).count();
    if nu_scrie > 0 {
        return Err(format!("„Nu scrie în text.” în chat: {}", nu_scrie));
    }
    let trei = calc.iter().filter(|p| matches!(camp(p, "tip"), "adunare" | "scadere" | "impartire")).count();
    let mut pe_operatie: Vec<(String, usize)> = Vec::new();
    for p in &calc {
        let t = camp(p, "tip");
        match pe_operatie.iter_mut().find(|(k, _)| k == t) {
            Some(x) => x.1 += 1,
            None => pe_operatie.push((String::from(t), 1)),
        }
    }
    if 3 * trei < 2 * calc.len() {
        return Err(String::from("adunare + scădere + împărțire sub 2/3"));
    }
    // 4. amestecul: r2 × ori_r2 + chat × 5 + calcule × 4, amestecat cu același rng
    let chat_txt: Vec<String> = chat.iter().map(pyjson::scrie_pe_rand).collect();
    let calc_txt: Vec<String> = calc.iter().map(pyjson::scrie_pe_rand).collect();
    let mut randuri: Vec<&str> = Vec::new();
    for _ in 0..x.ori_r2 {
        randuri.extend(vechi_randuri.iter().copied());
    }
    for _ in 0..ORI_CHAT5 {
        randuri.extend(chat_txt.iter().map(|s| s.as_str()));
    }
    for _ in 0..ORI_CALCULE5 {
        randuri.extend(calc_txt.iter().map(|s| s.as_str()));
    }
    shuffle(&mut rng, &mut randuri);
    let mut perechi_calcule = String::new();
    for s in &calc_txt {
        perechi_calcule.push_str(s);
        perechi_calcule.push('\n');
    }
    let mut perechi_sociale = String::new();
    for (p, s) in chat.iter().zip(chat_txt.iter()) {
        if camp(p, "fel") == "chat_social" {
            perechi_sociale.push_str(s);
            perechi_sociale.push('\n');
        }
    }
    let mut antrenare = randuri.join("\n");
    antrenare.push('\n');
    Ok(IesireAmestec {
        perechi_calcule,
        perechi_sociale,
        antrenare,
        sabloane_pe_operatie: numaratoare,
        sabloane_scoase: scoase_sabloane,
        scoase: [rau_chat.len(), rau_calc.len(), rau_r2.len()],
        perechi_chat: chat.len(),
        perechi_calcule_n: calc.len(),
        perechi_din_text: vechi_randuri.len(),
        perechi_total: randuri.len(),
        chat,
        calc,
        vechi,
        pe_operatie,
    })
}

// --- runda a noua: `antrenare_info.json` --------------------------------------------------------------------------

/// `module.model_conversatie.intrebarea(text, context)`.
fn intrebarea_cu(text: &str, context: &str) -> String {
    let c = strip(context);
    if c.is_empty() {
        intrebarea(text)
    } else {
        format!("Text: {}\n{}", c, intrebarea(text))
    }
}

/// `numar_simboluri(perechi, tok)`: simbolurile întrebării (cu `text` în față, dacă e) + ale răspunsului
/// (`raspunsul(r)` = `" " + r.strip() + "\n<|endoftext|>\n"`).
pub fn numar_simboluri(perechi: &[Json], tok: &Tokenizer) -> Result<usize, String> {
    let mut n = 0;
    for p in perechi {
        let q = intrebarea_cu(camp_cerut(p, "intrebare")?, camp(p, "text"));
        let r = format!(" {}\n<|endoftext|>\n", strip(camp_cerut(p, "raspuns")?));
        n += tok.codifica(&q).len() + tok.codifica(&r).len();
    }
    Ok(n)
}

fn nr(n: usize) -> Json {
    Json::Int(n as i64)
}

fn bucati_pereche(p: &Json) -> Result<BTreeSet<String>, String> {
    let mut b = bucati(camp_cerut(p, "intrebare")?, 8);
    b.extend(bucati(camp_cerut(p, "raspuns")?, 8));
    Ok(b)
}

/// Verificarea finală a lui `_pas_amestec_s129`, pe textul scris (`antrenare.jsonl`, citit rând cu rând înapoi):
/// `bucati_de_6`, `bucati_de_8`, `examen_chat_si_calcule` (`scurgeri_calcule`), `examen_formulari`
/// (`scurgeri_formulari`), `nu_scrie_in_text_in_chat`. Întoarce obiectul și dacă e curat (toate 0).
pub fn verificare_finala(f: &Fapte, filtru: &FiltruExamene, antrenare: &str) -> Result<(Json, bool), String> {
    let mut scris = Vec::new();
    for r in splitlines(antrenare) {
        if !strip(r).is_empty() {
            scris.push(crate::json::citeste(r)?);
        }
    }
    let atinge = |b: &BTreeSet<String>, cu: &BTreeSet<String>| b.iter().any(|x| cu.contains(x));
    let (mut b6, mut b8) = (0, 0);
    let (mut c_chat, mut c_calc, mut c_q, mut c_tr) = (0, 0, 0, 0);
    let (mut f8, mut f6, mut fq, mut ftr) = (0, 0, 0, 0);
    let mut nu_scrie = 0;
    for p in &scris {
        let campuri = [camp(p, "intrebare"), camp(p, "raspuns"), camp(p, "text")];
        if campuri.iter().any(|t| atinge(&bucati(t, BUCATA_S127), &filtru.b6_toate)) {
            b6 += 1;
        }
        if campuri.iter().any(|t| atinge(&bucati(t, 8), &filtru.b8_toate)) {
            b8 += 1;
        }
        // scurgeri_calcule (cere p["intrebare"], p["raspuns"])
        let bp = bucati_pereche(p)?;
        if atinge(&bp, &filtru.b8_chat) {
            c_chat += 1;
        }
        if atinge(&bp, &filtru.b8_calc) {
            c_calc += 1;
        }
        let u = ultima(camp_cerut(p, "intrebare")?);
        if filtru.q_chat.contains(&f.norm(u)) || filtru.q_calcule.contains(&mici_strans(u)) {
            c_q += 1;
        }
        let calcul = camp(p, "fel") == "chat_calcul";
        if calcul && filtru.triplete_calcule.contains(&triplet_pereche(p)?) {
            c_tr += 1;
        }
        // scurgeri_formulari
        if campuri.iter().any(|t| atinge(&bucati(t, 8), &filtru.b8_formulari)) {
            f8 += 1;
        }
        if campuri.iter().any(|t| atinge(&bucati(t, 6), &filtru.b6_formulari)) {
            f6 += 1;
        }
        if filtru.q_formulari.contains(&f.norm(ultima(campuri[0]))) {
            fq += 1;
        }
        if calcul && filtru.triplete_formulari.contains(&triplet_pereche(p)?) {
            ftr += 1;
        }
        if camp(p, "fel").starts_with("chat") && f.norm(camp_cerut(p, "raspuns")?).starts_with("nu scrie in text") {
            nu_scrie += 1;
        }
    }
    let curat = b6 + b8 + c_chat + c_calc + c_q + c_tr + f8 + f6 + fq + ftr + nu_scrie == 0;
    let o = Json::obiect(vec![
        ("bucati_de_6", nr(b6)),
        ("bucati_de_8", nr(b8)),
        ("examen_chat_si_calcule", Json::obiect(vec![
            ("bucata_de_8_din_examen_chat", nr(c_chat)),
            ("bucata_de_8_din_examen_calcule", nr(c_calc)),
            ("intrebare_identica_cu_examenul", nr(c_q)),
            ("pereche_de_numere_din_examen_calcule", nr(c_tr)),
        ])),
        ("examen_formulari", Json::obiect(vec![
            ("bucata_de_8", nr(f8)),
            ("bucata_de_6", nr(f6)),
            ("intrebare_identica", nr(fq)),
            ("pereche_de_numere", nr(ftr)),
        ])),
        ("nu_scrie_in_text_in_chat", nr(nu_scrie)),
    ]);
    Ok((o, curat))
}

/// Ce mai trebuie pentru `antrenare_info.json`, în afară de ieșirea pasului.
pub struct IntrareInfo<'a> {
    /// `nota` pasului (textul din `pas_formulari4` / `pas_formulari3`).
    pub nota: &'a str,
    /// 1311 la `formulari4`, 1291 la `formulari3`.
    pub samanta_exemple: i128,
    pub ori_r2: usize,
    /// SHA-256 (hex) ale intrărilor: s116, r2, `examen_chat.json`, `examen_calcule.json`, `examen_formulari.json`.
    pub sha_s116: &'a str,
    pub sha_r2: &'a str,
    pub sha_examen_chat: &'a str,
    pub sha_examen_calcule: &'a str,
    pub sha_examen_formulari: &'a str,
    /// `round(time.time() - t0)`: singurul câmp de ceas, dat din afară.
    pub secunde: i64,
}

/// `antrenare_info.json` al pasului (`json.dumps(info, ensure_ascii=False, indent=1)`, fără rând nou la sfârșit) și
/// dacă verificarea finală e curată (altfel unealta iese cu 1, după ce a scris fișierul).
pub fn antrenare_info(f: &Fapte, tok: &Tokenizer, filtru: &FiltruExamene, o: &IesireAmestec, x: &IntrareInfo)
                      -> Result<(String, bool), String> {
    let (s_chat, s_calc, s_vechi) =
        (numar_simboluri(&o.chat, tok)?, numar_simboluri(&o.calc, tok)?, numar_simboluri(&o.vechi, tok)?);
    let total_chat = s_chat * ORI_CHAT5 + s_calc * ORI_CALCULE5;
    let total_text = s_vechi * x.ori_r2;
    if o.calc.is_empty() || total_chat + total_text == 0 {
        return Err(String::from("împărțire la zero (ca ZeroDivisionError în unealtă)"));
    }
    let trei: usize = o
        .pe_operatie
        .iter()
        .filter(|(k, _)| matches!(k.as_str(), "adunare" | "scadere" | "impartire"))
        .map(|(_, n)| n)
        .sum();
    let fr = |a: usize, b: usize| Json::Real(crate::amestec::round_python(a as f64 / b as f64, 4));
    let (final_, curat) = verificare_finala(f, filtru, &o.antrenare)?;
    let mut rng = PyRandom::new(x.samanta_exemple);
    let exemple: Vec<Json> =
        rng.sample(o.calc.len() as u64, 20)?.into_iter().map(|i| o.calc[i as usize].clone()).collect();
    let cheie_exemple = format!("exemple_random_{}", x.samanta_exemple);
    let sociale = o.chat.iter().filter(|p| camp(p, "fel") == "chat_social").count();
    let info = Json::obiect(vec![
        ("nota", Json::text(x.nota)),
        ("sabloane_pe_operatie", Json::Obiect(o.sabloane_pe_operatie.iter().map(|(k, n)| (k.clone(), nr(*n))).collect())),
        ("sabloane_scoase_fiindca_sunt_in_examene", Json::Lista(o.sabloane_scoase.iter().map(|s| Json::text(s)).collect())),
        ("perechi_chat", nr(o.chat.len())),
        ("din_care_sociale", nr(sociale)),
        ("ori_chat", nr(ORI_CHAT5)),
        ("perechi_calcule", nr(o.calc.len())),
        ("pe_operatie", Json::Obiect(o.pe_operatie.iter().map(|(k, n)| (k.clone(), nr(*n))).collect())),
        ("fractie_adunare_scadere_impartire", fr(trei, o.calc.len())),
        ("ori_calcule", nr(ORI_CALCULE5)),
        ("perechi_din_text", nr(o.vechi.len())),
        ("ori_din_text", nr(x.ori_r2)),
        ("perechi_total", nr(o.perechi_total)),
        ("simboluri", Json::obiect(vec![
            ("chat_o_data", nr(s_chat)),
            ("calcule_o_data", nr(s_calc)),
            ("din_text_o_data", nr(s_vechi)),
            ("chat_total", nr(total_chat)),
            ("din_text_total", nr(total_text)),
        ])),
        ("fractie_calcule_din_chat", fr(s_calc * ORI_CALCULE5, total_chat)),
        ("fractie_chat_din_tot", fr(total_chat, total_chat + total_text)),
        ("scoase_pentru_scurgeri", Json::obiect(vec![
            ("chat", nr(o.scoase[0])),
            ("calcule", nr(o.scoase[1])),
            ("r2", nr(o.scoase[2])),
        ])),
        ("verificare_finala_pe_tot_fisierul", final_),
        (cheie_exemple.as_str(), Json::Lista(exemple)),
        ("sha256", Json::obiect(vec![
            ("antrenare", Json::text(&crate::sha256::sha256_hex(o.antrenare.as_bytes()))),
            ("perechi_chat_s116", Json::text(x.sha_s116)),
            ("r2", Json::text(x.sha_r2)),
            ("examen_chat", Json::text(x.sha_examen_chat)),
            ("examen_calcule", Json::text(x.sha_examen_calcule)),
            ("examen_formulari", Json::text(x.sha_examen_formulari)),
        ])),
        ("secunde", Json::Int(x.secunde)),
    ]);
    Ok((pyjson::scrie(&info), curat))
}
