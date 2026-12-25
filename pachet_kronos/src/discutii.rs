//! Conversație scrisă de oameni din paginile de discuții ale Wikipediei (runda a unsprezecea; regulile în
//! `../DISCUTII.md`, scrise de noi): pagina „Wikipedia:Oracol…” / „Wikipedia:Cafenea…” → fire (titlul secțiunii,
//! întrebarea, răspunsurile în ordine), cu semnăturile, numele de utilizator și datele semnăturilor scoase.
//!
//! Un fir = o secțiune `== … ==`. O replică se termină la o semnătură (data „9 decembrie 2021 17:09 (EET)”), la un
//! șablon „nesemnat”, sau acolo unde se schimbă adâncimea (numărul de `:` de la începutul rândului). Prima replică e
//! întrebarea. Numele din semnături se folosesc doar ca să se știe dacă o replică e a celui care a întrebat
//! (`de_la_intrebator`); nu ies nicăieri.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::pyjson;
use crate::wikitext;

/// Versiunea regulilor (intră în manifest).
pub const REGULI: &str = "pachet_kronos::discutii v1 (DISCUTII.md, reguli scrise de e25-pachete)";

/// Paginile luate implicit: titlurile din spațiul 4 („Wikipedia:”) care încep așa.
pub const PREFIXE: &[&str] = &["Wikipedia:Oracol", "Wikipedia:Cafenea"];

const LUNI: &[&str] = &[
    "ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august", "septembrie", "octombrie",
    "noiembrie", "decembrie", "january", "february", "march", "april", "may", "june", "july", "september",
    "october", "november", "december",
];

/// Începuturile legăturilor care duc la un utilizator (fără `[[`, comparate fără deosebire de litere mari).
const SPRE_UTILIZATOR: &[&str] = &[
    "utilizator:", "user:", "discuție utilizator:", "discuţie utilizator:", "discuție utilizator:",
    "discuţie utilizator:", "user talk:", "utilizator discuție:", "special:contribuții/", "special:contribuţii/",
    "special:contributions/", "special:contribuții/", "special:contribuţii/",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Replica {
    pub text: String,
    /// Numărul de `:` de la începutul primului rând.
    pub adancime: u32,
    pub de_la_intrebator: bool,
    pub semnata: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fir {
    /// Al câtelea fir din pagină (de la 1).
    pub nr: usize,
    pub titlu: String,
    /// Anul din semnătura întrebării (sau din prima semnătură a firului); `None` = nicio semnătură.
    pub an: Option<u32>,
    pub intrebare: String,
    pub raspunsuri: Vec<Replica>,
}

/// Ce s-a lăsat deoparte dintr-o pagină.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Numaratori {
    pub sectiuni: u64,
    pub fara_raspuns: u64,
    pub fara_intrebare: u64,
    pub replici_goale: u64,
    pub semnaturi: u64,
    /// Nume de utilizator scrise simplu în text, înlocuite cu [`LOC_NUME`].
    pub nume_inlocuite: u64,
}

/// O pagină se ia dacă e în spațiul 4, nu e redirecționare și titlul începe cu unul din `prefixe`.
pub fn se_ia(titlu: &str, ns: &str, redirect: bool, prefixe: &[&str]) -> bool {
    ns == "4" && !redirect && prefixe.iter().any(|p| titlu.starts_with(p))
}

fn mic(s: &str) -> String {
    s.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// O dată de semnătură care începe la octetul `i` din `s`: `ZZ luna AAAA HH:MM (ZONA)`; întoarce (sfârșitul, anul).
fn data_la(s: &str, i: usize) -> Option<(usize, u32)> {
    let b = s.as_bytes();
    let cifre = |mut j: usize, min: usize, max: usize| -> Option<(usize, u32)> {
        let st = j;
        let mut v = 0u32;
        while j < b.len() && b[j].is_ascii_digit() && j - st < max {
            v = v * 10 + (b[j] - b'0') as u32;
            j += 1;
        }
        if j - st >= min && !(j < b.len() && b[j].is_ascii_digit()) {
            Some((j, v))
        } else {
            None
        }
    };
    if i > 0 && b[i - 1].is_ascii_digit() {
        return None;
    }
    let (j, zi) = cifre(i, 1, 2)?;
    if !(1..=31).contains(&zi) || b.get(j) != Some(&b' ') {
        return None;
    }
    let rest = &s[j + 1..];
    let luna = LUNI.iter().find(|l| rest.len() > l.len() && rest.get(..l.len()).is_some_and(|x| x.eq_ignore_ascii_case(l)))?;
    let j = j + 1 + luna.len();
    if b.get(j) != Some(&b' ') {
        return None;
    }
    let (j, an) = cifre(j + 1, 4, 4)?;
    if b.get(j) != Some(&b' ') {
        return None;
    }
    let (j, _) = cifre(j + 1, 1, 2)?;
    if b.get(j) != Some(&b':') {
        return None;
    }
    let (j, _) = cifre(j + 1, 2, 2)?;
    // zona: „ (EET)”, „ (EEST)”, „ (UTC)” … (2–5 litere mari)
    if s[j..].starts_with(" (") {
        let mut k = j + 2;
        while k < b.len() && b[k].is_ascii_uppercase() && k - (j + 2) < 5 {
            k += 1;
        }
        if k - (j + 2) >= 2 && b.get(k) == Some(&b')') {
            return Some((k + 1, an));
        }
        // zona scrisă de un șablon: „ ({{#ifeq:…}})”
        if s[j + 2..].starts_with("{{") {
            let (mut k, mut ad) = (j + 2, 0i32);
            while k + 1 < b.len() && k - j < 2000 {
                if b[k] == b'{' && b[k + 1] == b'{' {
                    ad += 1;
                    k += 2;
                } else if b[k] == b'}' && b[k + 1] == b'}' {
                    ad -= 1;
                    k += 2;
                    if ad == 0 {
                        break;
                    }
                } else {
                    k += 1;
                }
            }
            if ad == 0 && b.get(k) == Some(&b')') {
                return Some((k + 1, an));
            }
        }
    }
    None
}

const ZILE: &[&str] = &["luni", "marți", "marţi", "miercuri", "joi", "vineri", "sâmbătă", "duminică", "monday",
    "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

/// Începutul datei care începe la `d0`, mutat înaintea zilei săptămânii („joi, ”), dacă e scrisă.
fn cu_ziua(r: &str, d0: usize) -> usize {
    let t = &r[..d0];
    let t2 = t.trim_end();
    let Some(t3) = t2.strip_suffix(',') else { return d0 };
    for z in ZILE {
        if t3.len() >= z.len() && t3.get(t3.len() - z.len()..).is_some_and(|x| mic(x) == *z)
            && !t3[..t3.len() - z.len()].chars().last().is_some_and(|c| c.is_alphanumeric())
        {
            return t3.len() - z.len();
        }
    }
    d0
}

/// Toate datele de semnătură din `s`: (început, sfârșit, anul).
pub fn date_semnatura(s: &str) -> Vec<(usize, usize, u32)> {
    let mut v = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if s.as_bytes()[i].is_ascii_digit() {
            if let Some((j, an)) = data_la(s, i) {
                v.push((i, j, an));
                i = j;
                continue;
            }
        }
        i += 1;
    }
    v
}

/// Legăturile spre utilizatori din `s`: (început `[[`, sfârșit după `]]`, numele utilizatorului).
fn legaturi_utilizator(s: &str) -> Vec<(usize, usize, String)> {
    let mut v = Vec::new();
    let mut i = 0;
    while let Some(p) = s[i..].find("[[") {
        let a = i + p;
        let dupa = &s[a + 2..];
        let Some(inchis) = dupa.find("]]") else { break };
        let corp = &dupa[..inchis];
        let corp_t = corp.trim_start_matches(':');
        let m: String = mic(corp_t).chars().map(|c| if c == '_' { ' ' } else { c }).collect();
        if let Some(pref) = SPRE_UTILIZATOR.iter().find(|x| m.starts_with(*x)) {
            // prefixul are aceleași litere și în textul mic (litere românești cu aceeași lungime în UTF-8)
            let rest = corp_t.get(pref.len()..).unwrap_or("");
            let nume = rest.split(['|', '#', '/']).next().unwrap_or("").trim();
            v.push((a, a + 2 + inchis + 2, normalizeaza_nume(nume)));
        }
        i = a + 2;
    }
    v
}

fn normalizeaza_nume(n: &str) -> String {
    let n: String = n.chars().map(|c| if c == '_' { ' ' } else { c }).collect();
    let mut c = n.trim().chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Scoate legăturile `[[…]]`, etichetele `<…>`, entitățile `&…;` și apostrofurile: ce rămâne dintr-o semnătură.
fn fara_marcaj(s: &str) -> String {
    let mut o = String::new();
    let mut i = 0;
    let b = s.as_bytes();
    while i < s.len() {
        if s[i..].starts_with("[[") {
            if let Some(j) = s[i..].find("]]") {
                i += j + 2;
                continue;
            }
        }
        if b[i] == b'[' && ["[http://", "[https://", "[//"].iter().any(|x| s[i..].starts_with(x)) {
            if let Some(j) = s[i..].find(']') {
                i += j + 1;
                continue;
            }
        }
        if b[i] == b'<' {
            if let Some(j) = s[i..].find('>') {
                i += j + 1;
                continue;
            }
        }
        if b[i] == b'&' {
            if let Some(j) = s[i..].find(';') {
                if j <= 10 {
                    i += j + 1;
                    continue;
                }
            }
        }
        let c = s[i..].chars().next().unwrap();
        o.push(c);
        i += c.len_utf8();
    }
    o
}

/// Taie din `s` (înainte de `p`) marcajul care stă lipit înaintea unei semnături: `--`, `—`, `//`, `~`, `'''`,
/// `<small>`, `&nbsp;`, `&mdash;`, spațiile.
fn inapoi_peste_marcaj(s: &str, mut p: usize) -> usize {
    loop {
        let t = &s[..p];
        let t2 = t.trim_end();
        if t2.len() != t.len() {
            p = t2.len();
            continue;
        }
        if let Some(c) = t.chars().last() {
            if "-—–~/'‒―·•".contains(c) {
                p -= c.len_utf8();
                continue;
            }
            if c == '>' {
                if let Some(a) = t.rfind('<') {
                    let tag = &t[a + 1..t.len() - 1];
                    if !tag.is_empty() && tag.len() < 400 && !tag.contains('<') && tag.chars().next().is_some_and(|x| x.is_ascii_alphabetic() || x == '/') {
                        p = a;
                        continue;
                    }
                }
            }
            // o imagine mică în semnătură (un steag): `[[Fișier:…]]`
            if t.ends_with("]]") {
                if let Some(a) = t.rfind("[[") {
                    let m = mic(t[a + 2..].trim_start_matches(':'));
                    if wikitext::FARA_TEXT.iter().any(|f| m.starts_with(f) && m[f.len()..].starts_with(':')) {
                        p = a;
                        continue;
                    }
                }
            }
            if c == ';' {
                if let Some(a) = t.rfind('&') {
                    let ent = &t[a + 1..t.len() - 1];
                    if !ent.is_empty() && ent.len() <= 8 && ent.chars().all(|x| x.is_ascii_alphanumeric() || x == '#') {
                        p = a;
                        continue;
                    }
                }
            }
        }
        return p;
    }
}

/// O replică brută: rândurile ei (cu prefixe), adâncimea, numele din semnătură (dacă are), anul.
struct Bruta {
    randuri: Vec<String>,
    adancime: u32,
    nume: Option<String>,
    an: Option<u32>,
    semnata: bool,
}

/// Scoate semnăturile dintr-un rând: (rândul fără ele, numele ultimului semnatar, anul ultimei date, câte semnături).
fn fara_semnaturi(r: &str) -> (String, Option<String>, Option<u32>, u64) {
    let date = date_semnatura(r);
    if date.is_empty() {
        return (String::from(r), None, None, 0);
    }
    let leg = legaturi_utilizator(r);
    let mut out = String::new();
    let mut de_la = 0;
    let (mut nume, mut an) = (None, None);
    for (d0, d1, a) in &date {
        // ziua săptămânii dinaintea datei („joi, 15 ianuarie 2015 …”) face parte din dată
        let d0 = &cu_ziua(r, *d0);
        // cea mai timpurie legătură spre utilizator, după ultima tăietură, de la care până la dată nu mai e text
        let mut start = *d0;
        for (l0, _, n) in leg.iter().filter(|(l0, l1, _)| *l0 >= de_la && *l1 <= *d0) {
            if !fara_marcaj(&r[*l0..*d0]).chars().any(|c| c.is_alphanumeric()) {
                start = *l0;
                nume = Some(n.clone());
                break;
            }
        }
        if start == *d0 {
            // fără legătură: o semnătură doar cu data (un nume scris simplu ar rămâne în text)
            nume = None;
        }
        let mut start = inapoi_peste_marcaj(r, start).max(de_la);
        // semnătura cu numele scris simplu înaintea legăturii: „Nume ([[Discuție utilizator:Nume|discuție]])”
        if let Some(n) = &nume {
            let t = r[de_la..start].trim_end();
            let t = t.strip_suffix('(').unwrap_or(t).trim_end();
            if !n.is_empty() && t.len() >= n.len() && t.get(t.len() - n.len()..).is_some_and(|x| mic(x) == mic(n))
                && !t[..t.len() - n.len()].chars().last().is_some_and(|c| c.is_alphanumeric())
            {
                start = inapoi_peste_marcaj(r, de_la + t.len() - n.len()).max(de_la);
            }
        }
        out.push_str(&r[de_la..start]);
        de_la = *d1;
        an = Some(*a);
    }
    out.push_str(&r[de_la..]);
    (out, nume, an, date.len() as u64)
}

/// Câte `:` sunt la începutul rândului (după ele pot veni `*` / `#`).
fn adancime(r: &str) -> u32 {
    r.bytes().take_while(|&c| c == b':').count() as u32
}

fn e_nesemnat(r: &str) -> bool {
    let m = mic(r);
    m.contains("{{nesemnat") || m.contains("{{unsigned") || m.contains("{{semnătură lipsă")
}

/// „Discuție mutată de la …”, „Mutat de la …”, „Discuție copiată de la …”: nota celui care a mutat discuția.
fn e_nota_mutare(r: &str) -> bool {
    let t = wikitext::desface(r.trim_start_matches([':', '*', '#']));
    let m = mic(t.trim());
    ["discuție mutată", "discuţie mutată", "mutat de la", "mutată de la", "discuție copiată", "discuţie copiată",
     "discuție preluată", "copiat de la"].iter().any(|x| m.starts_with(x))
        && m.chars().count() < 200
}

/// Rândurile de până acum lasă deschis un bloc: un șablon `{{` neînchis sau `<source>` / `<syntaxhighlight>` /
/// `<pre>` / `<blockquote>` / `<poem>` neînchis.
fn bloc_deschis(randuri: &[String]) -> bool {
    let mut ad = 0i64;
    let mut eticheta = 0i64;
    for r in randuri {
        ad += r.matches("{{").count() as i64 - r.matches("}}").count() as i64;
        let m = mic(r);
        for e in ["source", "syntaxhighlight", "pre", "blockquote", "poem"] {
            eticheta += m.matches(&format!("<{}", e)).count() as i64 - m.matches(&format!("</{}", e)).count() as i64;
        }
    }
    ad > 0 || eticheta > 0
}

/// Șabloanele de mențiune (`{{ping|X}}`, `{{ut|X}}`, `{{re|X}}`, `{{u|X}}`, `{{reply to|X}}` …): în locul lor,
/// [`LOC_NUME`].
fn mentiuni(r: &str) -> String {
    const SAB: &[&str] = &["ping", "ut", "u", "re", "reply to", "replyto", "reply", "răspuns", "user", "utilizator",
        "mention", "noping"];
    let mut o = String::new();
    let mut i = 0;
    while let Some(p) = r[i..].find("{{") {
        let a = i + p;
        o.push_str(&r[i..a]);
        let Some(q) = r[a..].find("}}") else {
            i = a;
            break;
        };
        let corp = &r[a + 2..a + q];
        let nume = mic(corp.split('|').next().unwrap_or("").trim());
        if corp.contains('|') && !corp.contains("{{") && SAB.contains(&nume.as_str()) {
            o.push_str(LOC_NUME);
        } else {
            o.push_str(&r[a..a + q + 2]);
        }
        i = a + q + 2;
    }
    o.push_str(&r[i..]);
    o
}

/// Nivelul unui rând de titlu `== X ==` (1–6) și textul lui, sau `None`.
fn titlu_rand(r: &str) -> Option<(usize, &str)> {
    let t = r.trim_end();
    let n = t.bytes().take_while(|&c| c == b'=').count();
    let m = t.bytes().rev().take_while(|&c| c == b'=').count();
    if n == 0 || m == 0 || t.len() <= n + m || n > 6 {
        return None;
    }
    let k = n.min(m);
    Some((k, t[k..t.len() - k].trim()))
}

/// Textul unei replici: fără legăturile spre utilizatori (mențiuni), fără prefixele `:*#`, desfăcut din wikitext.
fn curata(randuri: &[String], nume: &[String], inlocuite: &mut u64) -> String {
    let mut t = String::new();
    for r in randuri {
        let r = r.trim_start_matches([':', '*', '#', ';']);
        let r = r.strip_prefix(' ').unwrap_or(r);
        // mențiunile și orice altă legătură spre un utilizator (`@[[Utilizator:X|X]]`) devin [`LOC_NUME`]
        let mut fara = String::new();
        let mut de_la = 0;
        for (a, b, _) in legaturi_utilizator(r) {
            let a2 = if r[..a].ends_with('@') { a - 1 } else { a };
            if a2 >= de_la {
                fara.push_str(&r[de_la..a2]);
                fara.push_str(LOC_NUME);
                de_la = b;
            }
        }
        fara.push_str(&r[de_la..]);
        t.push_str(&mentiuni(&fara));
        t.push('\n');
    }
    let d = wikitext::desface(&t);
    // rândurile goale din interior rămân câte unul; spațiile de la capete dispar
    let mut o = String::new();
    for r in d.split('\n') {
        let r = r.trim();
        if r.is_empty() {
            if !o.is_empty() && !o.ends_with("\n\n") {
                o.push('\n');
            }
            continue;
        }
        if !o.is_empty() && !o.ends_with('\n') {
            o.push('\n');
        }
        o.push_str(r);
    }
    let o = fara_formula_cu_nume(o.trim_end());
    inlocuieste_nume(&o, nume, inlocuite)
}

const FORMULE: &[&str] = &["Cu stimă", "Cu respect", "Cu considerație", "Cu drag", "Toate cele bune", "Toate bune"];

/// „… Cu stimă, Ion Popescu” la sfârșitul replicii: numele de după formulă (1–4 cuvinte cu literă mare) dispare.
pub fn fara_formula_cu_nume(t: &str) -> String {
    for f in FORMULE {
        if let Some(p) = t.rfind(f) {
            let dupa = &t[p + f.len()..];
            let rest = dupa.trim_start_matches([',', '.', '!', ' ', '\u{a0}']);
            let cuv: Vec<&str> = rest.split_whitespace().collect();
            if rest.len() < dupa.len() && (1..=4).contains(&cuv.len())
                && cuv.iter().all(|w| w.chars().next().is_some_and(|c| c.is_uppercase()) && w.chars().all(|c| c.is_alphabetic() || "-.".contains(c)))
            {
                let mut o = String::from(&t[..p + f.len()]);
                o.push('.');
                return o;
            }
        }
    }
    String::from(t)
}

/// Semnul pus în locul unui nume de utilizator scris simplu în text.
pub const LOC_NUME: &str = "[utilizator]";

/// Fiecare apariție ca cuvânt întreg a unui nume din `nume` (cel mai lung întâi), cu `@` dinainte, devine [`LOC_NUME`].
pub fn inlocuieste_nume(t: &str, nume: &[String], inlocuite: &mut u64) -> String {
    let mut o = String::with_capacity(t.len());
    let mut i = 0;
    let inainte_ok = |o: &str| !o.chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_');
    'sus: while i < t.len() {
        if inainte_ok(&o) || o.ends_with('@') {
            for n in nume {
                if t[i..].starts_with(n.as_str())
                    && !t[i + n.len()..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    if o.ends_with('@') {
                        o.pop();
                    }
                    if inainte_ok(&o) {
                        o.push_str(LOC_NUME);
                        *inlocuite += 1;
                        i += n.len();
                        continue 'sus;
                    }
                }
            }
        }
        let c = t[i..].chars().next().unwrap();
        o.push(c);
        i += c.len_utf8();
    }
    o
}

/// Firele unei pagini (wikitext-ul ei întreg), cu numărătorile.
pub fn fire(wikitext_pagina: &str) -> (Vec<Fir>, Numaratori) {
    let text = wikitext::fara_comentarii(wikitext_pagina);
    let mut num = Numaratori::default();
    // numele tuturor utilizatorilor spre care duce o legătură în pagină (cele de cel puțin 3 litere), cel mai lung întâi
    let mut nume: Vec<String> = legaturi_utilizator(&text).into_iter().map(|(_, _, n)| n)
        .filter(|n| n.chars().count() >= 3 && n.chars().any(|c| c.is_alphabetic())).collect();
    nume.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    nume.dedup();
    // secțiunile de nivel 2: (titlu, rânduri)
    let mut sectiuni: Vec<(String, Vec<&str>)> = Vec::new();
    for r in text.split('\n') {
        let r = r.strip_suffix('\r').unwrap_or(r);
        match titlu_rand(r) {
            Some((1 | 2, t)) => sectiuni.push((String::from(t), Vec::new())),
            Some(_) => {
                if let Some(s) = sectiuni.last_mut() {
                    s.1.push(""); // un titlu mai mic închide replica, dar nu începe alt fir
                }
            }
            None => {
                if let Some(s) = sectiuni.last_mut() {
                    s.1.push(r);
                }
            }
        }
    }
    let mut out = Vec::new();
    for (titlu, randuri) in sectiuni {
        num.sectiuni += 1;
        let mut brute: Vec<Bruta> = Vec::new();
        let mut cur: Option<Bruta> = None;
        for r in randuri {
            if r.trim().is_empty() {
                continue;
            }
            if e_nota_mutare(r) {
                continue;
            }
            let ad = adancime(r);
            let (fara, nume, an, ns) = fara_semnaturi(r);
            num.semnaturi += ns;
            let lista = r.starts_with(['*', '#']);
            let schimba = match &cur {
                // în interiorul unui bloc deschis (cod, citat pe mai multe rânduri) sau la o listă fără `:` după un
                // început nesemnat, rândul ține de aceeași replică, oricare ar fi adâncimea
                Some(c) => {
                    c.adancime != ad && !bloc_deschis(&c.randuri) && !(lista && ad == 0)
                        && !(ad == 0 && bloc_deschis(&[String::from(r)]))
                }
                None => true,
            };
            if schimba {
                if let Some(c) = cur.take() {
                    brute.push(c);
                }
                cur = Some(Bruta { randuri: Vec::new(), adancime: ad, nume: None, an: None, semnata: false });
            }
            let c = cur.as_mut().unwrap();
            c.randuri.push(fara);
            if ns > 0 || e_nesemnat(r) {
                c.nume = nume;
                c.an = an;
                c.semnata = true;
                brute.push(cur.take().unwrap());
            }
        }
        if let Some(c) = cur.take() {
            brute.push(c);
        }
        // o bucată nesemnată care vine după o replică semnată de aceeași adâncime e o completare a aceluiași om
        // („PS: …”, „EDIT: …” scrise sub semnătură): se lipește de replica dinainte
        let mut lipite: Vec<Bruta> = Vec::new();
        for b in brute {
            match lipite.last_mut() {
                Some(p) if !b.semnata && p.semnata && p.adancime == b.adancime => p.randuri.extend(b.randuri),
                _ => lipite.push(b),
            }
        }
        let brute = lipite;
        let mut replici: Vec<(String, Bruta)> = Vec::new();
        for b in brute {
            let t = curata(&b.randuri, &nume, &mut num.nume_inlocuite);
            if t.is_empty() {
                num.replici_goale += 1;
                continue;
            }
            replici.push((t, b));
        }
        if replici.is_empty() {
            num.fara_intrebare += 1;
            continue;
        }
        let (intrebare, prima) = replici.remove(0);
        if replici.is_empty() {
            num.fara_raspuns += 1;
            continue;
        }
        let an = prima.an.or_else(|| replici.iter().find_map(|(_, b)| b.an));
        let cine = prima.nume.clone();
        let raspunsuri = replici
            .into_iter()
            .map(|(text, b)| Replica {
                de_la_intrebator: cine.is_some() && b.nume == cine,
                adancime: b.adancime,
                semnata: b.semnata,
                text,
            })
            .collect();
        out.push(Fir { nr: num.sectiuni as usize, titlu: curata(&[titlu], &nume, &mut num.nume_inlocuite), an, intrebare, raspunsuri });
    }
    (out, num)
}

/// Un rând din `fire.jsonl` (`json.dumps(…, ensure_ascii=False)` + `\n`): `id`, `pagina`, `titlu`, `an`,
/// `intrebare`, `raspunsuri` (fiecare `text`, `adancime`, `de_la_intrebator`).
pub fn rand_fir(id_pagina: &str, pagina: &str, f: &Fir) -> String {
    use crate::json::Json;
    let r: Vec<Json> = f
        .raspunsuri
        .iter()
        .map(|x| {
            Json::obiect(alloc::vec![
                ("text", Json::text(&x.text)),
                ("adancime", Json::Int(x.adancime as i64)),
                ("de_la_intrebator", Json::Bool(x.de_la_intrebator)),
            ])
        })
        .collect();
    let v = Json::obiect(alloc::vec![
        ("id", Json::Text(format!("{}#{}", id_pagina, f.nr))),
        ("pagina", Json::text(pagina)),
        ("titlu", Json::text(&f.titlu)),
        ("an", f.an.map(|a| Json::Int(a as i64)).unwrap_or(Json::Nul)),
        ("intrebare", Json::text(&f.intrebare)),
        ("raspunsuri", Json::Lista(r)),
    ]);
    let mut s = pyjson::scrie_pe_rand(&v);
    s.push('\n');
    s
}

/// Primul răspuns care nu e al celui care a întrebat (sau `None`).
pub fn primul_raspuns(f: &Fir) -> Option<&Replica> {
    f.raspunsuri.iter().find(|r| !r.de_la_intrebator)
}

/// `module.model_conversatie.intrebarea(text)`: „Întrebare: …⏎Răspuns:”.
pub fn intrebarea(text: &str) -> String {
    format!("Întrebare: {}\nRăspuns:", text.trim())
}

/// Un rând din `perechi.jsonl`, în forma pe care o citește veriga de conversație a lui Kronos
/// (`unelte/s217_conversatie_pas.py`: `prompt`, `raspuns`, `intrebare`, `fel`, `id`; textul antrenat =
/// `prompt + " " + raspuns.strip() + "\n<|endoftext|>\n"`), cu cheile perechilor C2 / C3 (`fel, tip, prompt,
/// intrebare, raspuns, cheie, subiect, id`).
pub fn rand_pereche(tip: &str, f: &Fir, r: &Replica, id: &str) -> String {
    use crate::json::Json;
    let v = Json::obiect(alloc::vec![
        ("fel", Json::text("discutie")),
        ("tip", Json::text(tip)),
        ("prompt", Json::Text(intrebarea(&f.intrebare))),
        ("intrebare", Json::text(&f.intrebare)),
        ("raspuns", Json::text(&r.text)),
        ("cheie", Json::Lista(Vec::new())),
        ("subiect", Json::text(&f.titlu)),
        ("id", Json::text(id)),
    ]);
    let mut s = pyjson::scrie_pe_rand(&v);
    s.push('\n');
    s
}
