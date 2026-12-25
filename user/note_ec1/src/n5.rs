//! N5: nota R1 pe setul ascuns (`romana_raspunsuri.noteaza`: corect / în temă / limbă curată), REGULI-NOTARE §11.
//! Lista de cuvinte cunoscute și excepțiile (`unelte/ortografie_ro.py`) vin din fișiere date de OS.

use crate::potrivire::{contine, norm};
use crate::pyfmt::round_py;
use crate::text::{strip, taie};
use crate::unicode::{cifra, e_cuvant};
use crate::Eroare;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const NU_SCRIE: &str = "Nu scrie în text.";
pub const INSTRUCTIUNI: [&str; 8] = [
    "instr_propozitie",
    "instr_rezuma",
    "instr_an",
    "instr_nume",
    "instr_numar",
    "instr_judet_tara",
    "instr_da_nu",
    "instr_nu_scrie",
];
const REFUZ: [&str; 2] = ["nu_scrie", "instr_nu_scrie"];
const DA_NU: [&str; 2] = ["da_nu", "instr_da_nu"];
const EXPRESII_NU: [&str; 7] =
    ["nu scrie", "nu se spune", "nu apare", "nu este scris", "nu e scris", "nu stiu", "nu sunt sigur"];

/// O pereche din `ascuns.jsonl` (câmpurile folosite de notă).
#[derive(Debug, Clone, Default)]
pub struct PerecheR1 {
    pub id: String,
    pub fel: String,
    /// Exact ce vede modelul (N5 îl dă modelului întocmai, cu 64 de simboluri).
    pub prompt: String,
    /// Referința (contează doar câte cuvinte are, pentru minimul notei de limbă).
    pub raspuns: String,
    pub cheie: Vec<String>,
    /// `None` sau gol = fără subiect.
    pub subiect: Option<String>,
    /// Câmpul `numar` (numărul de locuitori), dacă există.
    pub numar: Option<i64>,
}

// --- cuvintele cunoscute -------------------------------------------------------------------------------------------

/// `str.splitlines()` din Python (rupe și la `\r`, `\v`, `\f`, `\x1c`–`\x1e`, `\x85`, `\u2028`, `\u2029`).
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut r = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let rupe = matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if rupe {
            r.push(&s[start..i]);
            let mut fin = i + c.len_utf8();
            if c == '\r' {
                if let Some(&(_, '\n')) = it.peek() {
                    it.next();
                    fin += 1;
                }
            }
            start = fin;
        }
    }
    if start < s.len() {
        r.push(&s[start..]);
    }
    r
}

/// `int(s)` din Python pe un text: spații la margini, semn, cifre Unicode, `_` doar între cifre.
pub fn int_py(s: &str) -> Option<i64> {
    let s = strip(s);
    let (neg, corp) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    if corp.is_empty() {
        return None;
    }
    let mut v: i64 = 0;
    let mut anterior_cifra = false;
    for c in corp.chars() {
        if c == '_' {
            if !anterior_cifra {
                return None;
            }
            anterior_cifra = false;
            continue;
        }
        let d = cifra(c)?;
        v = v.checked_mul(10)?.checked_add(d as i64)?;
        anterior_cifra = true;
    }
    if !anterior_cifra {
        return None;
    }
    Some(if neg { -v } else { v })
}

fn fara_diacritice_ro(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ă' | 'â' => 'a',
            'î' => 'i',
            'ș' => 's',
            'ț' => 't',
            'Ă' | 'Â' => 'A',
            'Î' => 'I',
            'Ș' => 'S',
            'Ț' => 'T',
            c => c,
        })
        .collect()
}

/// `ortografie_ro.Cunoscute`: cuvintele listei, fără formele fără diacritice care sunt de ≥ 20 de ori mai rare decât
/// aceeași formă cu diacritice.
#[derive(Debug, Clone, Default)]
pub struct Cunoscute {
    toate: BTreeSet<String>,
    gresite: BTreeSet<String>,
}

impl Cunoscute {
    /// `citeste_lista`: un rând = `cuvânt<TAB>număr` (numărul lipsă = 1); rândurile goale se sar.
    pub fn din_lista(text: &str) -> Result<Self, Eroare> {
        let mut numarate: BTreeMap<String, i64> = BTreeMap::new();
        for r in splitlines(text) {
            if strip(r).is_empty() {
                continue;
            }
            let (c, n) = match r.split_once('\t') {
                Some((c, n)) => (c, n),
                None => (r, ""),
            };
            let n = if n.is_empty() {
                1
            } else {
                int_py(n).ok_or_else(|| Eroare::CheieLipsa(format!("lista de cuvinte: număr greșit în {:?}", r)))?
            };
            numarate.insert(String::from(c), n);
        }
        let mut dese: BTreeMap<String, i64> = BTreeMap::new();
        for (c, &n) in &numarate {
            let f = fara_diacritice_ro(c);
            if f != *c {
                let e = dese.entry(f).or_insert(0);
                if n > *e {
                    *e = n;
                }
            }
        }
        let gresite = numarate
            .iter()
            .filter(|(c, &n)| fara_diacritice_ro(c) == **c && dese.get(*c).copied().unwrap_or(0) >= 20 * n)
            .map(|(c, _)| c.clone())
            .collect();
        Ok(Cunoscute { toate: numarate.into_keys().collect(), gresite })
    }

    pub fn contine(&self, c: &str) -> bool {
        self.toate.contains(c) && !self.gresite.contains(c)
    }
}

/// `citeste_exceptii`: rândurile nevide care nu încep cu `#`, fără spații la margini, cu litere mici. Fișierul lipsă →
/// `citeste_exceptii("")` (mulțimea goală). Literele mici: `str::to_lowercase` (pentru literele care pot intra într-un
/// cuvânt al notei, aceleași ca în Python).
pub fn exceptii_din(text: &str) -> BTreeSet<String> {
    splitlines(text)
        .into_iter()
        .filter(|r| !strip(r).is_empty() && !r.starts_with('#'))
        .map(|r| strip(r).to_lowercase())
        .collect()
}

// --- bucățile notei -------------------------------------------------------------------------------------------------

/// `spune_nu_scrie`: una dintre expresii, ca cuvinte întregi, în `norm(raspuns)`.
pub fn spune_nu_scrie(raspuns: &str) -> bool {
    let n = format!(" {} ", norm(raspuns));
    EXPRESII_NU.iter().any(|e| n.contains(&format!(" {} ", e)))
}

/// `\d+(?:[.,]\d+)*`, de la stânga, fără suprapuneri: (început, sfârșit) în indici de caractere.
fn numere_tot(ch: &[char]) -> Vec<(usize, usize)> {
    let d = |i: usize| i < ch.len() && cifra(ch[i]).is_some();
    let mut r = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        if !d(i) {
            i += 1;
            continue;
        }
        let mut e = i;
        while d(e) {
            e += 1;
        }
        while e < ch.len() && (ch[e] == '.' || ch[e] == ',') && d(e + 1) {
            e += 1;
            while d(e) {
                e += 1;
            }
        }
        r.push((i, e));
        i = e;
    }
    r
}

/// Un întreg citit din cifre Unicode; `Err(())` = prea mare pentru i64 (nu poate fi egal cu `numar`).
fn intreg(cifre: &[char]) -> Result<i64, ()> {
    let mut v: i64 = 0;
    for &c in cifre {
        let d = cifra(c).ok_or(())? as i64;
        v = v.checked_mul(10).and_then(|v| v.checked_add(d)).ok_or(())?;
    }
    Ok(v)
}

/// `numar_intreg` pe o potrivire a lui `\d+(?:[.,]\d+)*`: „1,091” = „1.091” = „1091”; zecimal („2,5”) → nimic.
/// `Some(Err(()))` = un întreg prea mare (Python îl citește, dar nu e egal cu niciun `numar` din set).
fn numar_intreg(ch: &[char]) -> Option<Result<i64, ()>> {
    let grupuri: Vec<&[char]> = ch.split(|&c| c == '.' || c == ',').collect();
    if grupuri.len() == 1 {
        return Some(intreg(ch));
    }
    if (1..=3).contains(&grupuri[0].len()) && grupuri[1..].iter().all(|g| g.len() == 3) {
        let tot: Vec<char> = grupuri.concat();
        return Some(intreg(&tot));
    }
    None
}

/// `numere(text)`: întregii din răspuns, citiți întregi (fără cei zecimali).
pub fn numere(text: &str) -> Vec<Result<i64, ()>> {
    let ch: Vec<char> = text.chars().collect();
    numere_tot(&ch).into_iter().filter_map(|(i, e)| numar_intreg(&ch[i..e])).collect()
}

fn are_numarul(p: &PerecheR1, raspuns: &str) -> Option<bool> {
    p.numar.map(|n| numere(raspuns).iter().any(|x| *x == Ok(n)))
}

/// `cuvant_principal(x)`: cel mai lung cuvânt (`[\w'-]+`, primul la egalitate) din x fără parantezele `(...)`; dintre
/// cele de ≥ 3 caractere, dacă există; niciun cuvânt → x.
pub fn cuvant_principal(x: &str) -> String {
    let ch: Vec<char> = x.chars().collect();
    let mut fara: Vec<char> = Vec::with_capacity(ch.len());
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '(' {
            if let Some(j) = ch[i + 1..].iter().position(|&c| c == ')') {
                i += j + 2;
                continue;
            }
        }
        fara.push(ch[i]);
        i += 1;
    }
    let mut cuvinte: Vec<&[char]> = Vec::new();
    let mut s: Option<usize> = None;
    for (k, &c) in fara.iter().enumerate() {
        let e = e_cuvant(c) || c == '\'' || c == '-';
        match (e, s) {
            (true, None) => s = Some(k),
            (false, Some(a)) => {
                cuvinte.push(&fara[a..k]);
                s = None;
            }
            _ => {}
        }
    }
    if let Some(a) = s {
        cuvinte.push(&fara[a..]);
    }
    let lungi: Vec<&[char]> = cuvinte.iter().copied().filter(|c| c.len() >= 3).collect();
    let alese = if lungi.is_empty() { cuvinte } else { lungi };
    let mut best: Option<&[char]> = None;
    for c in alese {
        if best.map_or(true, |b| c.len() > b.len()) {
            best = Some(c);
        }
    }
    match best {
        Some(b) => b.iter().collect(),
        None => String::from(x),
    }
}

/// Literele cuvintelor notei de limbă: `[A-Za-zĂÂÎȘȚăâîșțÀ-ÖØ-öø-ÿ'’-]`.
fn litera_limba(c: char) -> bool {
    let u = c as u32;
    c.is_ascii_alphabetic()
        || matches!(c, 'Ă' | 'Â' | 'Î' | 'Ș' | 'Ț' | 'ă' | 'â' | 'î' | 'ș' | 'ț' | '\'' | '’' | '-')
        || (0xC0..=0xD6).contains(&u)
        || (0xD8..=0xF6).contains(&u)
        || (0xF8..=0xFF).contains(&u)
}

/// Un cuvânt al notei de limbă: textul și dacă e număr.
struct Cuvant {
    text: String,
    numar: bool,
}

/// `_CUVANT.findall`: `[litere]+|\d+(?:[.,]\d+)*`.
fn cuvinte_limba(s: &str) -> Vec<Cuvant> {
    let ch: Vec<char> = s.chars().collect();
    let d = |i: usize| i < ch.len() && cifra(ch[i]).is_some();
    let mut r = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        if litera_limba(ch[i]) {
            let mut e = i;
            while e < ch.len() && litera_limba(ch[e]) {
                e += 1;
            }
            r.push(Cuvant { text: ch[i..e].iter().collect(), numar: false });
            i = e;
        } else if d(i) {
            let mut e = i;
            while d(e) {
                e += 1;
            }
            while e < ch.len() && (ch[e] == '.' || ch[e] == ',') && d(e + 1) {
                e += 1;
                while d(e) {
                    e += 1;
                }
            }
            r.push(Cuvant { text: ch[i..e].iter().collect(), numar: true });
            i = e;
        } else {
            i += 1;
        }
    }
    r
}

/// `lower()` pe un cuvânt al notei (doar literele din clasă și cifre).
fn mic(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' => c.to_ascii_lowercase(),
            '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{DE}' => char::from_u32(c as u32 + 0x20).unwrap_or(c),
            'Ă' => 'ă',
            'Ș' => 'ș',
            'Ț' => 'ț',
            c => c,
        })
        .collect()
}

/// `c[0].isupper()` pentru un cuvânt al notei.
fn incepe_cu_majuscula(s: &str) -> bool {
    match s.chars().next() {
        Some(c) => matches!(c, 'A'..='Z' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{DE}' | 'Ă' | 'Ș' | 'Ț'),
        None => false,
    }
}

pub fn nota_corect(p: &PerecheR1, raspuns: &str) -> Result<bool, Eroare> {
    if DA_NU.contains(&p.fel.as_str()) {
        let k = p.cheie.first().ok_or_else(|| Eroare::CheieLipsa(format!("{}: cheie[0]", p.id)))?;
        let n = norm(raspuns);
        return Ok(n.split(' ').next().filter(|c| !c.is_empty()) == Some(norm(k).as_str()));
    }
    if REFUZ.contains(&p.fel.as_str()) {
        return Ok(contine(raspuns, NU_SCRIE));
    }
    if let Some(are) = are_numarul(p, raspuns) {
        return Ok(are && !spune_nu_scrie(raspuns));
    }
    Ok(p.cheie.iter().all(|c| contine(raspuns, c)) && !spune_nu_scrie(raspuns))
}

pub fn nota_in_tema(p: &PerecheR1, raspuns: &str) -> bool {
    if REFUZ.contains(&p.fel.as_str()) {
        return spune_nu_scrie(raspuns);
    }
    if are_numarul(p, raspuns) == Some(true) {
        return true;
    }
    if let Some(s) = p.subiect.as_deref().filter(|s| !s.is_empty()) {
        if contine(raspuns, s) || contine(raspuns, &cuvant_principal(s)) {
            return true;
        }
    }
    p.cheie.iter().any(|c| contine(raspuns, c))
}

/// `nota_limba`: 2–60 de cuvinte (`minim` = 1 dacă referința are un singur cuvânt), ≥ 90 % cunoscute, niciun cuvânt de
/// 3 ori la rând, fără `<|` / `|>`.
pub fn nota_limba(
    p: &PerecheR1,
    raspuns: &str,
    cunoscute: &Cunoscute,
    exceptii: &BTreeSet<String>,
    minim: Option<usize>,
) -> bool {
    if raspuns.contains("<|") || raspuns.contains("|>") {
        return false;
    }
    let cuvinte = cuvinte_limba(raspuns);
    let minim = minim.unwrap_or_else(|| cuvinte_limba(&p.raspuns).len().min(2));
    if !(minim <= cuvinte.len() && cuvinte.len() <= 60) {
        return false;
    }
    let din_prompt: BTreeSet<String> = cuvinte_limba(&p.prompt).iter().map(|c| mic(&c.text)).collect();
    let mut stiute = 0usize;
    for (i, c) in cuvinte.iter().enumerate() {
        let m_brut = mic(&c.text);
        let m = m_brut.trim_matches(|x| x == '\'' || x == '’' || x == '-');
        if c.numar
            || cunoscute.contine(m)
            || exceptii.contains(m)
            || din_prompt.contains(m)
            || (i > 0 && incepe_cu_majuscula(&c.text))
        {
            stiute += 1;
        }
    }
    if (stiute as f64) < 0.9 * cuvinte.len() as f64 {
        return false;
    }
    let mici: Vec<String> = cuvinte.iter().map(|c| mic(&c.text)).collect();
    !mici.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
}

// --- nota -----------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct NotaRaspunsR1 {
    pub id: String,
    pub fel: String,
    /// Răspunsul tăiat (`raspuns_model`).
    pub raspuns_model: String,
    pub corect: bool,
    pub in_tema: bool,
    pub limba_curata: bool,
    pub limba_curata_min2: bool,
}

/// `procente(lista)`: `n` și procentele (rotunjite la 2 zecimale) + R1 = media celor trei.
#[derive(Debug, Clone, PartialEq)]
pub struct Procente {
    pub n: usize,
    pub corect: f64,
    pub in_tema: f64,
    pub limba_curata: f64,
    pub limba_curata_min2: f64,
    pub r1: f64,
}

fn procente(l: &[&NotaRaspunsR1]) -> Procente {
    let n = l.len();
    let p = |f: fn(&NotaRaspunsR1) -> bool| {
        if n == 0 {
            0.0
        } else {
            round_py((100 * l.iter().filter(|x| f(x)).count()) as f64 / n as f64, 2)
        }
    };
    let (c, t, lc, l2) = (p(|x| x.corect), p(|x| x.in_tema), p(|x| x.limba_curata), p(|x| x.limba_curata_min2));
    Procente { n, corect: c, in_tema: t, limba_curata: lc, limba_curata_min2: l2, r1: round_py((c + t + lc) / 3.0, 2) }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotaR1 {
    pub toate: Procente,
    pub instructiuni: Procente,
    pub vechi: Procente,
    /// Pe fel, sortat după nume.
    pub pe_fel: Vec<(String, Procente)>,
    pub scor_r1: f64,
    pub note: Vec<NotaRaspunsR1>,
}

/// `romana_raspunsuri.noteaza`. `raspuns(id)` = ce a scris modelul (netăiat; se taie aici); lipsă → `""`.
pub fn noteaza_r1<'a>(
    perechi: &[PerecheR1],
    raspuns: impl Fn(&str) -> Option<&'a str>,
    cunoscute: &Cunoscute,
    exceptii: &BTreeSet<String>,
) -> Result<NotaR1, Eroare> {
    let mut note = Vec::with_capacity(perechi.len());
    for p in perechi {
        let r = taie(raspuns(&p.id).unwrap_or(""));
        note.push(NotaRaspunsR1 {
            id: p.id.clone(),
            fel: p.fel.clone(),
            raspuns_model: String::from(r),
            corect: nota_corect(p, r)?,
            in_tema: nota_in_tema(p, r),
            limba_curata: nota_limba(p, r, cunoscute, exceptii, None),
            limba_curata_min2: nota_limba(p, r, cunoscute, exceptii, Some(2)),
        });
    }
    let instr = |x: &NotaRaspunsR1| INSTRUCTIUNI.contains(&x.fel.as_str());
    let toate: Vec<&NotaRaspunsR1> = note.iter().collect();
    let feluri: BTreeSet<&str> = note.iter().map(|x| x.fel.as_str()).collect();
    let pe_fel = feluri
        .iter()
        .map(|f| (String::from(*f), procente(&note.iter().filter(|x| x.fel == *f).collect::<Vec<_>>())))
        .collect();
    let t = procente(&toate);
    Ok(NotaR1 {
        scor_r1: t.r1,
        instructiuni: procente(&note.iter().filter(|x| instr(x)).collect::<Vec<_>>()),
        vechi: procente(&note.iter().filter(|x| !instr(x)).collect::<Vec<_>>()),
        toate: t,
        pe_fel,
        note,
    })
}

