//! Pachetul pe șirul unic W2 + conversație (`unelte/pachet_os_amestec.py`, S219), fără start: `sir` (șirul unic din
//! mai multe șiruri pe bucăți) și `pachet` (o parte din ferestrele unui pachet vechi mutate în ultima sursă, alese cu
//! generatorul lui Python, [`crate::pyrandom`]). Identic la octet cu unealta pe aceleași intrări (`tests/pachet_intreg.rs`).
//! Descrierea: `../FORMAT.md` §13.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bucati::{self, nume_bucata};
use crate::json::{self, Json};
use crate::kfe1::Ferestre;
use crate::pyjson::{self, egal_python, format_g, nume_cale};
use crate::pyrandom::PyRandom;
use crate::reteta::sume_fisiere;
use crate::sha256::{self, Sha256};
use crate::Randuri;

pub const GRUPA_NOUA: &str = "conversatie";

/// Textul fix `pachet_os_amestec.FORMAT_MD`, cu rânduri `\n`.
pub const FORMAT_MD: &str = include_str!("FORMAT_S219.md");

/// O sursă a șirului unic: calea (cum o scrie unealta: `_rel`, față de rădăcina Kronos), `index.json` și octeții
/// bucăților, în ordinea din index.
pub struct Sursa<'a> {
    pub cale: &'a str,
    pub index: &'a [u8],
    pub bucati: Vec<&'a [u8]>,
}

/// Câmpurile `index.json` care nu vin din date: felul legării (`hard link` / `copiere`), `scris_la`, `secunde`.
pub struct MetaSir {
    pub legare: String,
    pub scris_la: String,
    pub secunde: f64,
}

/// O bucată a șirului unic: numele nou, din ce sursă și din ce bucată a ei vine.
#[derive(Clone, Debug, PartialEq)]
pub struct Legatura {
    pub fisier: String,
    pub sursa: usize,
    pub bucata: usize,
}

/// `pachet_os_amestec.leaga_sir`: numele bucăților în șirul unic și `index.json` lui.
pub fn leaga_sir(surse: &[Sursa], m: &MetaSir, r: Randuri) -> Result<(Vec<Legatura>, Vec<u8>), String> {
    if surse.is_empty() {
        return Err(String::from("nicio sursă"));
    }
    let mut ix = Vec::new();
    for s in surse {
        let i = bucati::citeste_index(s.index)?;
        if i.partial {
            return Err(format!("{}: șir parțial", s.cale));
        }
        bucati::verifica(&i, &s.bucati)?;
        ix.push(i);
    }
    let tok0 = ix[0].json.cheie("tokenizer").cloned().unwrap_or(Json::Nul);
    for i in &ix[1..] {
        let t = i.json.cheie("tokenizer").cloned().unwrap_or(Json::Nul);
        if i.tip != ix[0].tip || !egal_python(&t, &tok0) {
            return Err(String::from("sursele au tipuri / tokenizere diferite"));
        }
    }
    let mut leg = Vec::new();
    let mut granite = Vec::new();
    let mut lista = Vec::new();
    let mut folosite = BTreeSet::new();
    let (mut inceput, mut nr) = (0u64, 0u64);
    let mut tot = Sha256::new();
    for (si, (s, i)) in surse.iter().zip(&ix).enumerate() {
        granite.push(Json::obiect(alloc::vec![
            ("sursa", Json::text(s.cale)), ("inceput", Json::Int(inceput as i64)),
            ("simboluri", Json::Int(i.simboluri_total as i64)), ("sha256_tot", Json::text(&i.sha256_tot)),
        ]));
        for (bi, b) in i.bucati.iter().enumerate() {
            let mut nume = b.fisier.clone();
            if folosite.contains(&nume) {
                nume = nume_bucata(nr);
            }
            if folosite.contains(&nume) {
                return Err(format!("nume dublu {}", nume));
            }
            let n: u64 = nume.get(7..12).and_then(|x| x.parse().ok()).ok_or_else(|| format!("nume de bucată {}", nume))?;
            folosite.insert(nume.clone());
            nr = nr.max(n + 1);
            tot.actualizeaza(s.bucati[bi]);
            lista.push(Json::obiect(alloc::vec![
                ("fisier", Json::text(&nume)), ("inceput", Json::Int(inceput as i64)),
                ("simboluri", Json::Int(b.simboluri as i64)), ("sha256", Json::text(&b.sha256)),
                ("din", Json::Text(format!("{}/{}", s.cale, b.fisier))),
            ]));
            leg.push(Legatura { fisier: nume, sursa: si, bucata: bi });
            inceput += b.simboluri;
        }
    }
    let marime = ix[0].json.cheie("marime_bucata").cloned().unwrap_or(Json::Nul);
    let index = Json::obiect(alloc::vec![
        ("versiune", Json::Int(1)), ("tip", Json::text(ix[0].tip.nume())), ("ordine_octeti", Json::text("little")),
        ("marime_bucata", marime), ("simboluri_total", Json::Int(inceput as i64)),
        ("simboluri_sursa", Json::Int(inceput as i64)), ("partial", Json::Bool(false)),
        ("sha256_tot", Json::Text(sha256::hex(&tot.termina()))),
        ("sursa", Json::obiect(alloc::vec![
            ("fel", Json::text("șir unic (S219)")), ("surse", Json::Lista(granite)), ("legare", Json::text(&m.legare)),
        ])),
        ("tokenizer", tok0), ("bucati", Json::Lista(lista)), ("scris_la", Json::text(&m.scris_la)),
        ("secunde", Json::Real(m.secunde)),
    ]);
    Ok((leg, crate::cu_randuri(&pyjson::scrie(&index), r)))
}

/// `round(x)` din Python pe un număr real ≥ 0 (la jumătate, spre par).
fn round_par(x: f64) -> Result<u64, String> {
    if !(0.0..9.0e15).contains(&x) {
        return Err(String::from("număr de ferestre în afara intervalului"));
    }
    let t = x as u64;
    let f = x - t as f64;
    Ok(if f > 0.5 || (f == 0.5 && t % 2 == 1) { t + 1 } else { t })
}

/// `pachet_os_amestec.amesteca`: (începuturi, grupe, indicii mutați, crescători).
pub fn amesteca(inceputuri: &[i64], grupe: &[u8], procent: f64, samanta: i64, lo: i64, hi: i64, grupa_noua: u8)
                -> Result<(Vec<i64>, Vec<u8>, Vec<u64>), String> {
    let n = inceputuri.len() as u64;
    let m = round_par(n as f64 * procent / 100.0)?;
    if hi < lo {
        return Err(String::from("sursa nouă e mai scurtă decât o fereastră"));
    }
    let mut rng = PyRandom::new(samanta as i128);
    let mut idx = rng.sample(n, m)?;
    idx.sort();
    let mut noi = Vec::with_capacity(m as usize);
    for _ in 0..m {
        noi.push(rng.randint(lo, hi)?);
    }
    let (mut poz, mut gr) = (inceputuri.to_vec(), grupe.to_vec());
    for (j, &i) in idx.iter().enumerate() {
        poz[i as usize] = noi[j];
        gr[i as usize] = grupa_noua;
    }
    Ok((poz, gr, idx))
}

/// Intrările lui `pachet_os_amestec.pachet` fără `--start`.
pub struct Intrare<'a> {
    /// `_rel(din_pachet)` și `_rel(sir)`: cum le scrie unealta în rețetă.
    pub din_pachet: &'a str,
    pub sir: &'a str,
    /// `ferestre.bin` și `reteta.json` din pachetul vechi.
    pub ferestre_vechi: &'a [u8],
    pub reteta_veche: &'a [u8],
    /// `index.json` al șirului unic.
    pub index_sir: &'a [u8],
    pub procent: f64,
    pub samanta: i64,
    /// Sumele tuturor fișierelor din dosarul șirului (nume, SHA-256, octeți); `None` = fără sumele datelor.
    pub date: Option<Vec<(String, String, u64)>>,
}

/// Pachetul: `[(nume, octeți)]` pentru `FORMAT.md`, `ferestre.bin`, `index.json`, `reteta.json`, `SHA256SUMS`.
pub fn pachet(i: &Intrare, r: Randuri) -> Result<Vec<(String, Vec<u8>)>, String> {
    let ix = json::citeste(core::str::from_utf8(i.index_sir).map_err(|_| "index.json nu e UTF-8")?)?;
    let surse = ix.cheie("sursa").and_then(|s| s.cheie("surse")).cloned().ok_or("index.json: lipsește sursa.surse")?;
    let Json::Lista(sl) = &surse else { return Err(String::from("index.json: surse nu e o listă")) };
    let (prima, ultima) = (sl.first().ok_or("nicio sursă")?, sl.last().unwrap());
    let num = |j: &Json, k: &str| j.cheie(k).and_then(|v| v.ca_i64()).ok_or_else(|| format!("index.json: {}", k));
    let vechi = Ferestre::citeste(i.ferestre_vechi)?;
    let lung = vechi.context as i64 + vechi.k as i64;
    let capat = num(prima, "inceput")? + num(prima, "simboluri")?;
    if vechi.inceputuri.iter().any(|&x| x + lung > capat) {
        return Err(String::from("pachetul vechi are ferestre în afara primei surse"));
    }
    let lo = num(ultima, "inceput")?;
    let hi = lo + num(ultima, "simboluri")? - lung;
    let g_noua = u8::try_from(vechi.nume_grupe.len()).ok().filter(|g| *g < 255).ok_or("prea multe grupe")?;
    let (poz, gr, idx) = amesteca(&vechi.inceputuri, &vechi.grupe, i.procent, i.samanta, lo, hi, g_noua)?;
    let mut nume_grupe = vechi.nume_grupe.clone();
    nume_grupe.push(String::from(GRUPA_NOUA));
    let f = Ferestre { inceputuri: poz, grupe: gr, nume_grupe: nume_grupe.clone(), ..vechi.clone() };
    let fb = f.scrie()?;
    let fm = crate::cu_randuri(FORMAT_MD, r);

    let mut reteta = json::citeste(core::str::from_utf8(i.reteta_veche).map_err(|_| "reteta.json nu e UTF-8")?)?;
    let pe_grupe = Json::Obiect(nume_grupe.iter().enumerate().map(|(gi, n)| {
        (n.clone(), Json::Int(f.grupe.iter().filter(|&&x| x as usize == gi).count() as i64))
    }).collect());
    let pg = format_g(i.procent);
    reteta.pune("ce_este", Json::Text(format!(
        "S219 (C-205, K-C1): rețeta pachetului 1.9 de noapte, pe ȘIRUL UNIC W2 + conversație, cu {} % din ferestre în \
         conversație și startul antrenat", pg)));
    reteta.pune("din_pachet", Json::text(i.din_pachet));
    let sha_u = ultima.cheie("sha256_tot").and_then(|v| v.ca_text()).ok_or("index.json: sha256_tot")?;
    let sursa_u = ultima.cheie("sursa").and_then(|v| v.ca_text()).ok_or("index.json: sursa")?;
    let primele8: String = sha_u.chars().take(8).collect();
    reteta.pune("amestec_conversatie", Json::obiect(alloc::vec![
        ("text", Json::Text(format!("{} % {} ({}…), {} % w2", pg, nume_cale(sursa_u), primele8, format_g(100.0 - i.procent)))),
        ("procent", Json::Real(i.procent)), ("samanta", Json::Int(i.samanta)),
        ("generator", Json::text("random.Random(samanta): sample(indici), apoi randint")),
        ("ferestre_mutate", Json::Int(idx.len() as i64)), ("grupa", Json::text(GRUPA_NOUA)),
        ("interval_inceputuri", Json::Lista(alloc::vec![Json::Int(lo), Json::Int(hi)])),
        ("pierderea", Json::text("pe tot textul ferestrei (nu doar pe răspunsuri), ca la W2")),
    ]));
    reteta.pune("sir", Json::obiect(alloc::vec![
        ("director", Json::text(i.sir)), ("index", Json::text("index.json")),
        ("simboluri_total", ix.cheie("simboluri_total").cloned().unwrap_or(Json::Nul)),
        ("sha256_tot", ix.cheie("sha256_tot").cloned().unwrap_or(Json::Nul)), ("surse", surse.clone()),
    ]));
    let mut fer = match reteta.cheie("ferestre") {
        Some(o @ Json::Obiect(_)) => o.clone(),
        _ => Json::Obiect(Vec::new()),
    };
    fer.pune("pasi", Json::Int(vechi.pasi as i64));
    fer.pune("ferestre", Json::Int(f.inceputuri.len() as i64));
    fer.pune("pe_grupe", pe_grupe);
    reteta.pune("ferestre", fer);
    reteta.pune("start", Json::Nul);
    if let Some(d) = &i.date {
        let mut dj = match reteta.cheie("date") {
            Some(o @ Json::Obiect(_)) => o.clone(),
            _ => Json::Obiect(Vec::new()),
        };
        dj.pune("director_bucati", Json::text(i.sir));
        dj.pune("bucati", sume_fisiere(d));
        reteta.pune("date", dj);
    }
    reteta.pune("sha256", Json::obiect(alloc::vec![
        ("FORMAT.md", Json::Text(sha256::sha256_hex(&fm))), ("ferestre.bin", Json::Text(sha256::sha256_hex(&fb))),
        ("index.json", Json::Text(sha256::sha256_hex(i.index_sir))),
    ]));
    let rj = crate::cu_randuri(&pyjson::scrie(&reteta), r);
    let ss = crate::sha256sums(&[("FORMAT.md", &fm), ("ferestre.bin", &fb), ("index.json", i.index_sir),
                                 ("reteta.json", &rj)], r);
    Ok(alloc::vec![(String::from("FORMAT.md"), fm), (String::from("ferestre.bin"), fb),
                   (String::from("index.json"), i.index_sir.to_vec()), (String::from("reteta.json"), rj),
                   (String::from("SHA256SUMS"), ss)])
}
