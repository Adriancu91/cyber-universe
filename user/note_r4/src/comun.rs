//! Restul lui `examene/r4/program/comun.py` (bucățile folosite de aducere și de tăiere, nu de notare): `normalizeaza`
//! (cu NFC), `scrie_jsonl`, `alta_proba_e_c`, `clasifica`, `cheie_pereche`, `prompt_alegere`. Expresiile regulate ale
//! programului sunt scrise aici de mână, pas cu pas, cu regulile modulului `re` (căutarea cea mai din stânga,
//! alternativele în ordine, `$` și înaintea unui `\n` final, `\s` / `\d` Unicode, `(?i)` cu potrivirile din `CI`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{dumps, V};
use crate::py::{cifra, spatiu, strip};
use crate::scurgeri::nume_si_sufix;
use crate::tabele_comun::{CCC, CI, COMP, DESC, MARI};
use crate::text::{lower, sedila};

// ------------------------------------------------------------------ NFC

fn ccc(c: u32) -> u8 {
    CCC.binary_search_by_key(&c, |e| e.0).map(|i| CCC[i].1).unwrap_or(0)
}

const S0: u32 = 0xAC00;
const L0: u32 = 0x1100;
const V0: u32 = 0x1161;
const T0: u32 = 0x11A7;
const NV: u32 = 21;
const NT: u32 = 28;
const NS: u32 = 19 * NV * NT;

fn descompune(c: u32, r: &mut Vec<u32>) {
    if (S0..S0 + NS).contains(&c) {
        let s = c - S0;
        r.push(L0 + s / (NV * NT));
        r.push(V0 + (s % (NV * NT)) / NT);
        if s % NT != 0 {
            r.push(T0 + s % NT);
        }
        return;
    }
    match DESC.binary_search_by_key(&c, |e| e.0) {
        Ok(i) => {
            descompune(DESC[i].1, r);
            if DESC[i].2 != 0 {
                descompune(DESC[i].2, r);
            }
        }
        Err(_) => r.push(c),
    }
}

fn compune(a: u32, b: u32) -> Option<u32> {
    if (L0..L0 + 19).contains(&a) && (V0..V0 + NV).contains(&b) {
        return Some(S0 + ((a - L0) * NV + (b - V0)) * NT);
    }
    if (S0..S0 + NS).contains(&a) && (a - S0) % NT == 0 && (T0 + 1..T0 + NT).contains(&b) {
        return Some(a + (b - T0));
    }
    COMP.binary_search_by(|e| (e.0, e.1).cmp(&(a, b))).ok().map(|i| COMP[i].2)
}

/// `unicodedata.normalize("NFC", s)`: descompunerea canonică, ordonarea semnelor după clasa de combinare, recompunerea.
pub fn nfc(s: &str) -> String {
    let mut d: Vec<u32> = Vec::with_capacity(s.len());
    for c in s.chars() {
        descompune(c as u32, &mut d);
    }
    // ordonarea canonică: sortare stabilă a fiecărui șir de caractere cu clasa ≠ 0
    let mut i = 0;
    while i < d.len() {
        if ccc(d[i]) == 0 {
            i += 1;
            continue;
        }
        let a = i;
        while i < d.len() && ccc(d[i]) != 0 {
            i += 1;
        }
        d[a..i].sort_by_key(|&c| ccc(c));
    }
    let mut out: Vec<u32> = Vec::with_capacity(d.len());
    let mut starter: Option<usize> = None;
    let mut ultima: i32 = -1; // clasa ultimului caracter pus după starter (−1: niciunul)
    for c in d {
        let cc = ccc(c) as i32;
        if let Some(si) = starter {
            let liber = ultima == -1 || (ultima != 0 && ultima < cc);
            if liber {
                if let Some(x) = compune(out[si], c) {
                    out[si] = x;
                    continue;
                }
            }
        }
        if cc == 0 {
            starter = Some(out.len());
            ultima = -1;
        } else {
            ultima = cc;
        }
        out.push(c);
    }
    out.into_iter().map(|c| char::from_u32(c).unwrap()).collect()
}

/// `normalizeaza(text)`: NFC, ș/ț cu virgulă, capetele de rând unificate (`\f` pe rândul lui), fără cratima moale,
/// spațiile `[ \t\u00a0\u2007\u202f]+` dintr-un rând adunate într-unul și rândul tăiat la capete (`strip()`).
pub fn normalizeaza(text: &str) -> String {
    let t: String = nfc(text).chars().map(sedila).collect();
    let t = t.replace("\r\n", "\n").replace('\r', "\n").replace('\u{c}', "\n\u{c}\n").replace('\u{ad}', "");
    let mut randuri: Vec<String> = Vec::new();
    for r in t.split('\n') {
        let mut x = String::with_capacity(r.len());
        let mut in_sp = false;
        for c in r.chars() {
            if matches!(c, ' ' | '\t' | '\u{a0}' | '\u{2007}' | '\u{202f}') {
                if !in_sp {
                    x.push(' ');
                }
                in_sp = true;
            } else {
                x.push(c);
                in_sp = false;
            }
        }
        randuri.push(String::from(strip(&x)));
    }
    randuri.join("\n")
}

/// `scrie_jsonl`: un `json.dumps(r, ensure_ascii=False, sort_keys=True)` + `\n` pe rând.
pub fn scrie_jsonl(randuri: &[V]) -> Result<String, crate::Eroare> {
    let mut s = String::new();
    for r in randuri {
        s.push_str(&dumps(r)?);
        s.push('\n');
    }
    Ok(s)
}

/// `prompt_alegere(pasaj, enunt)`.
pub fn prompt_alegere(pasaj: &str, enunt: &str) -> String {
    if !pasaj.is_empty() {
        format!("Text: {}\nÎntrebare: {}\nRăspuns:", pasaj, enunt)
    } else {
        format!("Întrebare: {}\nRăspuns:", enunt)
    }
}

// ------------------------------------------------------------------ potrivirile

/// `str.upper()`.
pub fn upper(s: &str) -> String {
    let mut r = String::with_capacity(s.len());
    for c in s.chars() {
        match MARI.binary_search_by_key(&(c as u32), |e| e.0) {
            Ok(i) => r.push_str(MARI[i].1),
            Err(_) => r.push(c),
        }
    }
    r
}

/// Un caracter față de un caracter ASCII al tiparului; cu `ci`, ca `(?i)` al lui `re`.
fn la_fel(c: char, p: char, ci: bool) -> bool {
    if c == p {
        return true;
    }
    if !ci || !p.is_ascii_alphabetic() {
        return false;
    }
    if c.is_ascii() {
        return c.to_ascii_lowercase() == p.to_ascii_lowercase();
    }
    CI.iter().any(|&(x, l)| x == c as u32 && l as char == p.to_ascii_lowercase())
}

/// Litera `[a-z]` (cu `ci`: și literele mari, și cele din `CI`).
fn litera(c: char, ci: bool) -> bool {
    c.is_ascii_lowercase() || (ci && (c.is_ascii_uppercase() || CI.iter().any(|&(x, _)| x == c as u32)))
}

/// Tiparul `lit` începând de la i: sfârșitul, sau `None`.
fn lit(s: &[char], i: usize, tipar: &str, ci: bool) -> Option<usize> {
    let mut j = i;
    for p in tipar.chars() {
        if j >= s.len() || !la_fel(s[j], p, ci) {
            return None;
        }
        j += 1;
    }
    Some(j)
}

/// Undeva în text (căutare): `cauta(s, "abc", ci)`.
fn are(s: &[char], tipar: &str, ci: bool) -> bool {
    (0..=s.len()).any(|i| lit(s, i, tipar, ci).is_some())
}

/// `$`: la capăt sau înaintea unui `\n` final.
fn capat(s: &[char], i: usize) -> bool {
    i == s.len() || (i + 1 == s.len() && s[i] == '\n')
}

/// `[_\-.]`
fn sep1(c: char) -> bool {
    matches!(c, '_' | '-' | '.')
}

/// `[_\-\s.]`
fn sep2(c: char) -> bool {
    sep1(c) || spatiu(c)
}

/// `[_\-\s.\d]`
fn sep2d(c: char) -> bool {
    sep2(c) || cifra(c)
}

fn car(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// `Path(nume).stem`
fn stem(nume: &str) -> String {
    let (n, suf) = nume_si_sufix(nume);
    String::from(&n[..n.len() - suf.len()])
}

/// `alta_proba_e_c(nume)`: un fișier Bac „E.c” care nu e de matematică (istoria, la profilul uman).
pub fn alta_proba_e_c(nume: &str) -> bool {
    let n = lower(&nume_si_sufix(nume).0);
    let c = car(&n);
    n.starts_with("e_c_") && n.ends_with(".pdf") && !(are(&c, "matematic", false) || are(&c, "_mate", false))
}

/// Ce dă `clasifica` (dicționarul); `an` = `None` dacă nu s-a găsit.
#[derive(Debug, Clone, PartialEq)]
pub struct Clasa {
    pub examen: &'static str,
    pub proba: &'static str,
    pub sesiune: &'static str,
    pub fel: &'static str,
    pub an: Option<u32>,
}

impl Clasa {
    /// Ca valoare JSON (dicționarul lui Python).
    pub fn v(&self) -> V {
        V::Obiect(alloc::vec![
            (String::from("examen"), V::t(self.examen)),
            (String::from("proba"), V::t(self.proba)),
            (String::from("sesiune"), V::t(self.sesiune)),
            (String::from("fel"), V::t(self.fel)),
            (String::from("an"), self.an.map(|a| V::Int(a as i64)).unwrap_or(V::Nul)),
        ])
    }
}

fn valoare_cifra(c: char) -> u32 {
    if c.is_ascii_digit() {
        return c as u32 - '0' as u32;
    }
    let t = crate::litere::ZECIMALE;
    let i = t.partition_point(|&(_, b)| b < c as u32);
    (c as u32 - t[i].0) % 10
}

/// `re.search(r"(?<!\d)(20[12]\d)(?!\d)", s)` → anul.
fn an_din(s: &[char]) -> Option<u32> {
    for i in 0..s.len() {
        if i + 4 > s.len() || (i > 0 && cifra(s[i - 1])) {
            continue;
        }
        if s[i] == '2' && s[i + 1] == '0' && matches!(s[i + 2], '1' | '2') && cifra(s[i + 3]) && !(i + 4 < s.len() && cifra(s[i + 4])) {
            return Some(2000 + 10 * (s[i + 2] as u32 - '0' as u32) + valoare_cifra(s[i + 3]));
        }
    }
    None
}

/// `_LIMBA.findall(text)`: `(?:^|[_\-.])(L[A-Z]{2})(?=[_\-.]|$)`.
fn limbi(s: &[char]) -> Vec<String> {
    let mut r = Vec::new();
    let mut i = 0;
    let potriveste = |j: usize| -> bool {
        j + 3 <= s.len()
            && s[j] == 'L'
            && s[j + 1].is_ascii_uppercase()
            && s[j + 2].is_ascii_uppercase()
            && (capat(s, j + 3) || (j + 3 < s.len() && sep1(s[j + 3])))
    };
    while i < s.len() {
        if i == 0 && potriveste(0) {
            r.push(s[0..3].iter().collect());
            i = 3;
            continue;
        }
        if sep1(s[i]) && potriveste(i + 1) {
            r.push(s[i + 1..i + 4].iter().collect());
            i += 4;
            continue;
        }
        i += 1;
    }
    r
}

/// `_STRAIN.search(n)`.
fn strain(s: &[char]) -> bool {
    for w in ["maghiar", "german", "sarb", "slovac", "ucrainean", "croat", "ceh", "turc", "polon", "italian", "bulgar", "materna"] {
        if are(s, w, true) {
            return true;
        }
    }
    for i in 0..s.len() {
        if let Some(j) = lit(s, i, "_lm", true) {
            // [a-z]{1,2}[_.]
            if j < s.len() && litera(s[j], true) {
                if j + 1 < s.len() && matches!(s[j + 1], '_' | '.') {
                    return true;
                }
                if j + 2 < s.len() && litera(s[j + 1], true) && matches!(s[j + 2], '_' | '.') {
                    return true;
                }
            }
        }
        if let Some(j) = lit(s, i, "_lg", true) {
            if j < s.len() && matches!(s[j], '_' | '.') {
                return true;
            }
        }
        if lit(s, i, "_lmg", true).is_some() {
            return true;
        }
    }
    false
}

/// `(?i)(?:^|[_\-\s.])bar(?:em|eme)?(?:[_\-\s.\d]|$)`
fn barem(s: &[char]) -> bool {
    let bar = |j: usize| -> bool {
        let Some(k) = lit(s, j, "bar", true) else { return false };
        for coada in ["em", "eme", ""] {
            if let Some(m) = lit(s, k, coada, true) {
                if (m < s.len() && sep2d(s[m])) || capat(s, m) {
                    return true;
                }
            }
        }
        false
    };
    (0..s.len()).any(|i| (i == 0 && bar(0)) || (sep2(s[i]) && bar(i + 1)))
}

/// `clasifica(url, nume)`.
pub fn clasifica(url: &str, nume: &str) -> Option<Clasa> {
    let cale = lower(url);
    let n = lower(nume);
    let nc = car(&n);
    let seg: Vec<&str> = cale.split('/').filter(|x| !x.is_empty()).collect();
    let examen = if seg.contains(&"evaluarenationala")
        || (0..nc.len()).any(|i| {
            lit(&nc, i, "en", true).is_some_and(|j| {
                lit(&nc, j, "_viii", true).is_some() || lit(&nc, j, "viii", true).is_some()
            }) || lit(&nc, i, "envii", true).is_some()
                || lit(&nc, i, "evaluare", true).is_some()
        }) {
        "EN"
    } else if seg.contains(&"bacalaureat")
        || (lit(&nc, 0, "e_", true).is_some_and(|j| j < nc.len() && (la_fel(nc[j], 'a', true) || la_fel(nc[j], 'c', true)) && lit(&nc, j + 1, "_", true).is_some()))
        || are(&nc, "bac", true)
    {
        "BAC"
    } else {
        return None;
    };
    if seg.iter().any(|x| x.starts_with("evaluarenationala") && *x != "evaluarenationala") {
        return None;
    }
    let l = limbi(&car(&upper(&stem(nume))));
    if strain(&nc) || (!l.is_empty() && !l.iter().any(|x| x == "LRO")) {
        return None;
    }
    if alta_proba_e_c(nume) {
        return None;
    }
    let e_ac = |litera_: char| -> bool {
        lit(&nc, 0, "e_", true).is_some_and(|j| j < nc.len() && la_fel(nc[j], litera_, true) && lit(&nc, j + 1, "_", true).is_some())
    };
    let proba = if are(&nc, "matematic", true) || e_ac('c') || are(&nc, "_mate", true) {
        "matematica"
    } else if (are(&nc, "roman", true) || e_ac('a') || are(&nc, "limba_si_literatura", true)) && !n.contains("materna") {
        "romana"
    } else {
        return None;
    };
    let sesiune = if cale.contains("simulare") {
        "simulare"
    } else if format!("{}/{}", cale, n).contains("model") {
        "model"
    } else {
        "examen"
    };
    let fel = if barem(&nc) { "barem" } else { "subiect" };
    let mut an = None;
    for x in seg.iter().map(|x| car(x)).chain(core::iter::once(nc.clone())) {
        if let Some(a) = an_din(&x) {
            an = Some(a);
            break;
        }
    }
    Some(Clasa { examen, proba, sesiune, fel, an })
}

const CUVINTE_PERECHE: [&str; 9] = ["barem", "bareme", "bar", "varianta", "var", "test", "subiect", "subiecte", "sub"];

/// `cheie_pereche(nume)`: numele fără extensie, fără cuvintele bar / var / test / subiect, cu separatorii adunați în `_`.
pub fn cheie_pereche(nume: &str) -> String {
    let s = car(&lower(&stem(nume)));
    let cuvant = |j: usize| -> Option<usize> {
        for w in CUVINTE_PERECHE {
            if let Some(e) = lit(&s, j, w, false) {
                if (e < s.len() && sep2d(s[e])) || capat(&s, e) {
                    return Some(e);
                }
            }
        }
        None
    };
    let mut r = String::new();
    let mut i = 0;
    while i < s.len() {
        let m = if i == 0 { cuvant(0) } else { None }.or_else(|| if sep2(s[i]) { cuvant(i + 1) } else { None });
        match m {
            Some(e) => {
                r.push('_');
                i = e;
            }
            None => {
                r.push(s[i]);
                i += 1;
            }
        }
    }
    // re.sub(r"[_\-\s.]+", "_", n).strip("_")
    let mut t = String::new();
    let mut in_sep = false;
    for c in r.chars() {
        if sep2(c) {
            if !in_sep {
                t.push('_');
            }
            in_sep = true;
        } else {
            t.push(c);
            in_sep = false;
        }
    }
    String::from(t.trim_matches('_'))
}
