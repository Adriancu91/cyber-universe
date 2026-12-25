//! Veriga C4 a lanțului de conversație: `unelte/s217_conversatie_pas.py curata` (S217, copie în Git la S226 / Î10,
//! Kronos `7f95261`; citit, nu copiat; LANT-DATE.md, FORMAT.md §35). Din ieșirea C3 (`conversatie_chat6/antrenare.jsonl`)
//! scoate înregistrările care ating ce e ținut deoparte, apoi face șirul de simboluri `conv_ec1` (int16).
//!
//! Pentru fiecare înregistrare, în ordine, cu **memoria pe cheie** a uneltei (cheia = (prompt, raspuns.strip()); motivul
//! se hotărăște la prima apariție a cheii și se ia la fel la celelalte), primul motiv care se potrivește:
//! 1. rândul JSON e identic cu unul din cele 1.500 ținute deoparte (`copie_identica_din_cele_1500`);
//! 2. aceeași cheie ca una din cele 1.500;
//! 3. textul `prompt + raspunsul(raspuns)` conține `prompt + " " + raspuns.strip()` al uneia din cele 1.500;
//! 4. o bucată de 6 cuvinte (`bucati(t, 6)` din `intrebare`, `raspuns`, `text`) comună cu un examen (în ordinea
//!    `examen_chat`, `examen_calcule`, `examen_formulari`: bucățile tuturor textelor perechilor lui);
//! 5. o bucată de 6 comună cu întrebările R1; 6. `intrebare` / `raspuns` / `text` (fără spațiile de la capete) e un text
//!    de cel puțin 20 de litere al unei surse excluse; 7. „qwen” în rândul JSON (litere mici).
//! Un rând identic cu unul din cele 1.500 e scos ca „copie identică” chiar dacă memoria cheii zice altceva.
//! Apoi căutarea pe text (oprește totul dacă găsește ceva), apoi simbolurile: `prompt + " " + raspuns.strip() +
//! "\n<|endoftext|>\n"` al fiecărei înregistrări păstrate, în ordine, fiecare text unic codificat o dată.
//!
//! Examenele, R1, cele 1.500 și sursele excluse sunt **intrări date din afară** (fișierele lui Kronos): aici nu e niciunul.
//! Fără `std`, fără dependențe.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{self, Json};
use crate::text_py::{mici, strip};
use crate::tokenizer::Tokenizer;
use crate::wiki::bucati;

/// Mărimea bucăților (`N = 6`).
pub const N: usize = 6;
/// `module.model_conversatie.SFARSIT`.
pub const SFARSIT: &str = "\n<|endoftext|>\n";
/// Câte rânduri ținute deoparte cere unealta (`assert len(tinut) == 1500`).
pub const TINUTE: usize = 1500;

/// `str.splitlines()` din Python: rândurile, fără separatori (`\n`, `\r`, `\r\n`, `\v`, `\f`, `\x1c`–`\x1e`, `\x85`,
/// U+2028, U+2029).
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut inc = 0usize;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let sep = matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if sep {
            out.push(&s[inc..i]);
            let mut j = i + c.len_utf8();
            if c == '\r' {
                if let Some(&(k, '\n')) = it.peek() {
                    it.next();
                    j = k + 1;
                }
            }
            inc = j;
        }
    }
    if inc < s.len() {
        out.push(&s[inc..]);
    }
    out
}

/// Rândurile nevide (`if r.strip()`), ca text.
fn randuri<'a>(b: &'a [u8], ce: &str) -> Result<Vec<&'a str>, String> {
    let t = core::str::from_utf8(b).map_err(|_| format!("{} nu e UTF-8", ce))?;
    Ok(splitlines(t).into_iter().filter(|r| !strip(r).is_empty()).collect())
}

fn texte_din_json<'a>(v: &'a Json, out: &mut Vec<&'a str>) {
    match v {
        Json::Text(t) => out.push(t),
        Json::Obiect(kv) => kv.iter().for_each(|(_, x)| texte_din_json(x, out)),
        Json::Lista(xs) => xs.iter().for_each(|x| texte_din_json(x, out)),
        _ => {}
    }
}

fn text<'a>(p: &'a Json, k: &str) -> Result<&'a str, String> {
    p.cheie(k).and_then(|x| x.ca_text()).ok_or_else(|| format!("o înregistrare n-are câmpul text „{}”", k))
}

/// `p.get(c, "") or ""`: textul câmpului, sau "" dacă lipsește / e null / e gol.
fn camp<'a>(p: &'a Json, k: &str) -> Result<&'a str, String> {
    match p.cheie(k) {
        None | Some(Json::Nul) => Ok(""),
        Some(Json::Text(t)) => Ok(t),
        Some(Json::Bool(false)) => Ok(""),
        Some(_) => Err(format!("câmpul „{}” nu e text", k)),
    }
}

/// `module.model_conversatie.raspunsul`: „ ” + răspunsul fără spațiile de la capete + SFARSIT.
pub fn raspunsul(r: &str) -> String {
    format!(" {}{}", strip(r), SFARSIT)
}

/// Ce intră: octeții fișierelor, așa cum le citește unealta.
pub struct Intrari<'a> {
    /// `lucru/conversatie_chat6/antrenare.jsonl`.
    pub sursa: &'a [u8],
    /// `docs/conversatie/ec1/conv_tinut_deoparte.jsonl` (1.500 de rânduri).
    pub tinut: &'a [u8],
    /// Cele trei examene, în ordinea uneltei: (numele fără `.json`, octeții) — `examen_chat`, `examen_calcule`,
    /// `examen_formulari`; din fiecare contează `perechi`.
    pub examene: Vec<(String, &'a [u8])>,
    /// `lucru/romana_raspunsuri/ascuns.jsonl` (R1): contează `intrebare`.
    pub r1: &'a [u8],
    /// Fișierele surselor excluse (cele numite în `date/conversatie/surse_excluse.txt`, în ordine), octeții lor.
    pub excluse: Vec<&'a [u8]>,
}

/// Căutarea pe text dinaintea codificării.
#[derive(Clone, Debug, PartialEq)]
pub struct Cautare {
    pub rand_json_identic: usize,
    pub cheie_identica: usize,
    pub prompt_si_raspuns_ca_subsir: usize,
    /// Primele 10 `id` găsite ca subșir.
    pub exemple_subsir: Vec<Json>,
}

/// Ce iese.
#[derive(Clone, Debug)]
pub struct Iesire {
    pub inregistrari: usize,
    /// `scoase_pe_motiv`, în ordinea în care a apărut fiecare motiv (`Counter`).
    pub motive: Vec<(String, u64)>,
    pub pastrate: usize,
    pub pastrate_unice: usize,
    /// `Counter(fel).most_common()`: după număr descrescător, la egalitate în ordinea primei apariții.
    pub pastrate_pe_fel: Vec<(String, u64)>,
    pub informativ_r1_text: usize,
    pub cautare: Cautare,
    /// Dacă e `false`, căutarea a găsit rânduri din cele 1.500: unealta se oprește (cod 1), fără simboluri.
    pub curat: bool,
    pub simboluri: Vec<u16>,
    pub endoftext: usize,
    pub id_endoftext: u32,
    pub texte_unice: usize,
}

fn adauga(c: &mut Vec<(String, u64)>, k: &str) {
    match c.iter_mut().find(|(x, _)| x == k) {
        Some(p) => p.1 += 1,
        None => c.push((String::from(k), 1)),
    }
}

/// `curata()`: scoaterea, căutarea și codificarea.
pub fn curata(x: &Intrari, tok: &Tokenizer) -> Result<Iesire, String> {
    let rs = randuri(x.sursa, "sursa")?;
    let mut perechi = Vec::with_capacity(rs.len());
    for r in &rs {
        perechi.push(json::citeste(r)?);
    }
    let tr = randuri(x.tinut, "cele 1.500")?;
    let mut tinut = Vec::with_capacity(tr.len());
    for r in &tr {
        tinut.push(json::citeste(r)?);
    }
    if tinut.len() != TINUTE {
        return Err(format!("ținute deoparte: {} rânduri, unealta cere exact {}", tinut.len(), TINUTE));
    }
    let tinut_text: BTreeSet<&str> = tr.iter().copied().collect();
    let cheie = |p: &Json| -> Result<(String, String), String> {
        Ok((String::from(text(p, "prompt")?), String::from(strip(text(p, "raspuns")?))))
    };
    let mut tinut_chei = BTreeSet::new();
    let mut tinut_siruri = Vec::new();
    for p in &tinut {
        let k = cheie(p)?;
        tinut_siruri.push(format!("{} {}", k.0, k.1));
        tinut_chei.insert(k);
    }
    // bucățile de 6 ale examenelor (toate textele perechilor) și ale întrebărilor R1
    let mut b_ex: Vec<(String, BTreeSet<String>)> = Vec::new();
    for (nume, b) in &x.examene {
        let t = core::str::from_utf8(b).map_err(|_| format!("{} nu e UTF-8", nume))?;
        let j = json::citeste(t)?;
        let mut s = BTreeSet::new();
        match j.cheie("perechi") {
            Some(Json::Lista(ps)) => {
                for p in ps {
                    let mut ts = Vec::new();
                    texte_din_json(p, &mut ts);
                    for t in ts {
                        s.extend(bucati(t, N));
                    }
                }
            }
            _ => return Err(format!("{}: lipsește lista „perechi”", nume)),
        }
        b_ex.push((nume.clone(), s));
    }
    let mut b_r1 = BTreeSet::new();
    let mut b_r1_tot = BTreeSet::new();
    for r in randuri(x.r1, "R1")? {
        let p = json::citeste(r)?;
        b_r1.extend(bucati(text(&p, "intrebare")?, N));
        let mut ts = Vec::new();
        texte_din_json(&p, &mut ts);
        for t in ts {
            b_r1_tot.extend(bucati(t, N));
        }
    }
    // sursele excluse: textele lor de cel puțin 20 de litere, fără spațiile de la capete
    let mut texte_excluse: BTreeSet<String> = BTreeSet::new();
    for b in &x.excluse {
        let t = core::str::from_utf8(b).map_err(|_| String::from("o sursă exclusă nu e UTF-8"))?;
        for r in splitlines(t) {
            if strip(r).is_empty() {
                continue;
            }
            let j = json::citeste(r)?;
            let mut ts = Vec::new();
            texte_din_json(&j, &mut ts);
            for t in ts {
                let s = strip(t);
                if s.chars().count() >= 20 {
                    texte_excluse.insert(String::from(s));
                }
            }
        }
    }
    // scoaterea
    let mut motive: Vec<(String, u64)> = Vec::new();
    let mut memo: BTreeMap<(String, String), (Option<String>, bool)> = BTreeMap::new();
    let mut pastrate: Vec<&Json> = Vec::new();
    let mut pastrate_randuri: Vec<&str> = Vec::new();
    for (r, p) in rs.iter().zip(perechi.iter()) {
        let k = cheie(p)?;
        if !memo.contains_key(&k) {
            let mut m: Option<String> = None;
            let mut bp = BTreeSet::new();
            if tinut_text.contains(r) {
                m = Some(String::from("copie_identica_din_cele_1500"));
            } else if tinut_chei.contains(&k) {
                m = Some(String::from("aceeasi_intrebare_si_raspuns_ca_una_din_cele_1500"));
            } else {
                let tt = format!("{}{}", k.0, raspunsul(text(p, "raspuns")?));
                if tinut_siruri.iter().any(|s| tt.contains(s.as_str())) {
                    m = Some(String::from("contine_una_din_cele_1500_ca_bucata_de_text"));
                } else {
                    for c in ["intrebare", "raspuns", "text"] {
                        bp.extend(bucati(camp(p, c)?, N));
                    }
                    for (nume, s) in &b_ex {
                        if bp.iter().any(|b| s.contains(b)) {
                            m = Some(format!("bucata_de_6_din_{}", nume));
                            break;
                        }
                    }
                    if m.is_none() && bp.iter().any(|b| b_r1.contains(b)) {
                        m = Some(String::from("bucata_de_6_din_intrebarile_R1"));
                    }
                    if m.is_none() {
                        for c in ["intrebare", "raspuns", "text"] {
                            if texte_excluse.contains(strip(camp(p, c)?)) {
                                m = Some(String::from("sursa_exclusa_traduceri"));
                                break;
                            }
                        }
                    }
                    if m.is_none() && mici(r).contains("qwen") {
                        m = Some(String::from("generat_de_qwen"));
                    }
                }
            }
            let info = m.is_none() && bp.iter().any(|b| b_r1_tot.contains(b));
            memo.insert(k.clone(), (m, info));
        }
        let mut m = memo.get(&k).unwrap().0.clone();
        if tinut_text.contains(r) && m.as_deref() != Some("copie_identica_din_cele_1500") {
            m = Some(String::from("copie_identica_din_cele_1500"));
        }
        match m {
            Some(m) => adauga(&mut motive, &m),
            None => {
                pastrate.push(p);
                pastrate_randuri.push(r);
            }
        }
    }
    let mut informativ = 0usize;
    for p in &pastrate {
        if memo.get(&cheie(p)?).unwrap().1 {
            informativ += 1;
        }
    }
    // căutarea pe text
    let mut texte: Vec<String> = Vec::with_capacity(pastrate.len());
    for p in &pastrate {
        texte.push(format!("{}{}", text(p, "prompt")?, raspunsul(text(p, "raspuns")?)));
    }
    let sir: String = texte.concat();
    let mut cautare = Cautare {
        rand_json_identic: pastrate_randuri.iter().filter(|r| tinut_text.contains(*r)).count(),
        cheie_identica: 0,
        prompt_si_raspuns_ca_subsir: 0,
        exemple_subsir: Vec::new(),
    };
    for p in &pastrate {
        if tinut_chei.contains(&cheie(p)?) {
            cautare.cheie_identica += 1;
        }
    }
    let mut sub = Vec::new();
    for (p, s) in tinut.iter().zip(tinut_siruri.iter()) {
        if sir.contains(s.as_str()) {
            sub.push(p.cheie("id").cloned().ok_or("o înregistrare ținută deoparte n-are „id”")?);
        }
    }
    cautare.prompt_si_raspuns_ca_subsir = sub.len();
    cautare.exemple_subsir = sub.into_iter().take(10).collect();
    let mut unice = BTreeSet::new();
    for p in &pastrate {
        unice.insert(cheie(p)?);
    }
    let mut pe_fel: Vec<(String, u64)> = Vec::new();
    for p in &pastrate {
        adauga(&mut pe_fel, text(p, "fel")?);
    }
    // most_common: sortare stabilă după număr descrescător
    pe_fel.sort_by(|a, b| b.1.cmp(&a.1));
    let curat = cautare.rand_json_identic == 0 && cautare.cheie_identica == 0 && cautare.prompt_si_raspuns_ca_subsir == 0;
    let mut out = Iesire {
        inregistrari: perechi.len(), motive, pastrate: pastrate.len(), pastrate_unice: unice.len(), pastrate_pe_fel: pe_fel,
        informativ_r1_text: informativ, cautare, curat, simboluri: Vec::new(), endoftext: 0, id_endoftext: 0, texte_unice: 0,
    };
    if !curat {
        return Ok(out);
    }
    // codificarea: fiecare text unic o dată
    let eot = tok.codifica("<|endoftext|>");
    if eot.len() != 1 {
        return Err(String::from("tokenizerul n-are simbolul <|endoftext|>"));
    }
    let mut cod: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    let mut ids: Vec<u16> = Vec::new();
    for t in &texte {
        let c = cod.entry(t.as_str()).or_insert_with(|| tok.codifica(t));
        for &x in c.iter() {
            if x >= 32768 {
                return Err(format!("simbolul {} nu încape în int16", x));
            }
            ids.push(x as u16);
        }
    }
    if tok.marime() > 32768 {
        return Err(String::from("vocabularul nu încape în int16"));
    }
    out.endoftext = ids.iter().filter(|&&x| x as u32 == eot[0]).count();
    out.id_endoftext = eot[0];
    out.texte_unice = cod.len();
    out.simboluri = ids;
    Ok(out)
}

/// Șirul ca octeți `int16` little-endian (ce dă `tensor.numpy().astype("<i2").tobytes()`).
pub fn octeti_int16(s: &[u16]) -> Vec<u8> {
    let mut o = Vec::with_capacity(2 * s.len());
    for &x in s {
        o.extend_from_slice(&x.to_le_bytes());
    }
    o
}
