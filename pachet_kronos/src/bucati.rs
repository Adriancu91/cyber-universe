//! Șirul de simboluri pe bucăți (`FORMAT.md` §11): `bucata_NNNNN.bin` + `index.json`, ca `unelte/date_bucati.py scrie`.
//!
//! - fiecare bucată = `marime` simboluri (ultima, restul), octeții little-endian ai tipului (`int16` sau `int32`);
//! - `index.json` = `json.dumps(index, indent=1, ensure_ascii=False)`, cheile în ordinea din unealtă.
//!
//! Câteva câmpuri din `index.json` țin de mașina și de ceasul celui care scrie, nu de simboluri: `sursa.fisier` (calea
//! fișierului `.pt`), `sursa.octeti` (mărimea lui), `scris_la`, `secunde`, `ram_varf_mb`. Crate-ul le primește în
//! [`Metadate`]; cu aceleași metadate, `index.json` e identic la octet cu cel al unealtei (`tests/pachet_intreg.rs`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{self, Json};
use crate::pyjson;
use crate::sha256::{self, Sha256};
use crate::Randuri;

pub const VERSIUNE: i64 = 1;

/// Tipul simbolurilor din șir (al tensorului din `lucru/cache`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip {
    Int16,
    Int32,
}

impl Tip {
    pub fn nume(self) -> &'static str {
        match self {
            Tip::Int16 => "int16",
            Tip::Int32 => "int32",
        }
    }
    pub fn octeti(self) -> usize {
        match self {
            Tip::Int16 => 2,
            Tip::Int32 => 4,
        }
    }
    pub fn din_nume(n: &str) -> Result<Tip, String> {
        match n {
            "int16" => Ok(Tip::Int16),
            "int32" => Ok(Tip::Int32),
            _ => Err(format!("tip necunoscut {}", n)),
        }
    }
}

/// Câmpurile care nu vin din simboluri (vezi descrierea modulului).
#[derive(Clone, Debug)]
pub struct Metadate {
    /// `str(sursa).replace("\\", "/")`: calea fișierului `.pt`, cum a fost dată.
    pub sursa_fisier: String,
    /// Mărimea fișierului `.pt`, în octeți.
    pub sursa_octeti: u64,
    /// Tokenizerul: calea (cum a fost dată, cu `/`) și SHA-256 al fișierului (`sha256::sha256_hex` pe octeții lui).
    pub tokenizer: Option<(String, String)>,
    /// `time.strftime("%Y-%m-%dT%H:%M:%S")`.
    pub scris_la: String,
    /// `round(timpul, 2)`.
    pub secunde: f64,
    /// RAM-ul de vârf în MB, dacă unealta l-a putut afla (pe Windows da, altfel `null`).
    pub ram_varf_mb: Option<i64>,
    /// Dacă discul nu ajungea: câte bucăți încap și pragul `--minim-liber-gb` (pentru `nota_partial`).
    pub doar_primele: Option<(u64, f64)>,
}

/// O bucată scrisă: numele, începutul în șir, simbolurile, SHA-256.
#[derive(Clone, Debug, PartialEq)]
pub struct Bucata {
    pub fisier: String,
    pub inceput: u64,
    pub simboluri: u64,
    pub sha256: String,
}

/// Octeții little-endian ai unor simboluri, în tipul dat (refuză un simbol care nu încape).
pub fn octeti(simboluri: &[u32], tip: Tip) -> Result<Vec<u8>, String> {
    let mut b = Vec::with_capacity(simboluri.len() * tip.octeti());
    for (i, &s) in simboluri.iter().enumerate() {
        match tip {
            Tip::Int16 => {
                let v = i16::try_from(s).map_err(|_| format!("simbolul {} ({}) nu încape în int16", i, s))?;
                b.extend_from_slice(&v.to_le_bytes());
            }
            Tip::Int32 => {
                let v = i32::try_from(s).map_err(|_| format!("simbolul {} ({}) nu încape în int32", i, s))?;
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    Ok(b)
}

pub fn nume_bucata(i: u64) -> String {
    format!("bucata_{:05}.bin", i)
}

/// `index.json` din bucățile scrise, ca `date_bucati.scrie`.
#[allow(clippy::too_many_arguments)]
pub fn index_json(tip: Tip, marime: u64, simboluri_sursa: u64, bucati: &[Bucata], sha256_tot: &str, m: &Metadate,
                  partial: bool, r: Randuri) -> Vec<u8> {
    let scrise: u64 = bucati.iter().map(|b| b.simboluri).sum();
    let mut kv = alloc::vec![
        ("versiune", Json::Int(VERSIUNE)),
        ("tip", Json::text(tip.nume())),
        ("ordine_octeti", Json::text("little")),
        ("marime_bucata", Json::Int(marime as i64)),
        ("simboluri_total", Json::Int(scrise as i64)),
        ("simboluri_sursa", Json::Int(simboluri_sursa as i64)),
        ("partial", Json::Bool(partial)),
        ("sha256_tot", Json::text(sha256_tot)),
        ("sursa", Json::obiect(alloc::vec![
            ("fisier", Json::text(&m.sursa_fisier)),
            ("octeti", Json::Int(m.sursa_octeti as i64)),
        ])),
        ("tokenizer", match &m.tokenizer {
            None => Json::Nul,
            Some((cale, suma)) => Json::obiect(alloc::vec![("fisier", Json::text(cale)), ("sha256", Json::text(suma))]),
        }),
        ("bucati", Json::Lista(bucati.iter().map(|b| Json::obiect(alloc::vec![
            ("fisier", Json::text(&b.fisier)),
            ("inceput", Json::Int(b.inceput as i64)),
            ("simboluri", Json::Int(b.simboluri as i64)),
            ("sha256", Json::text(&b.sha256)),
        ])).collect())),
        ("scris_la", Json::text(&m.scris_la)),
        ("secunde", Json::Real(m.secunde)),
        ("ram_varf_mb", m.ram_varf_mb.map(Json::Int).unwrap_or(Json::Nul)),
    ];
    if partial {
        let (incap, prag) = m.doar_primele.unwrap_or((0, 0.0));
        let total = simboluri_sursa.div_ceil(marime);
        kv.push(("nota_partial", Json::Text(format!(
            "scrise {}/{} bucăți: restul ar fi lăsat discul sub {} GB liberi", incap.min(total), total, pyjson::repr_f64(prag)))));
    }
    crate::cu_randuri(&pyjson::scrie(&Json::obiect(kv)), r)
}

/// Șirul întreg pe bucăți: `(fișierele bucăților, index.json)`.
pub fn scrie_sir(simboluri: &[u32], tip: Tip, marime: u64, m: &Metadate, r: Randuri)
                 -> Result<(Vec<(String, Vec<u8>)>, Vec<u8>), String> {
    if marime == 0 {
        return Err(String::from("--marime trebuie să fie pozitivă"));
    }
    let total = simboluri.len() as u64;
    let nr = total.div_ceil(marime);
    let de_scris = match m.doar_primele {
        Some((incap, _)) => incap.min(nr),
        None => nr,
    };
    let partial = de_scris < nr;
    let mut tot = Sha256::new();
    let mut fisiere = Vec::new();
    let mut bucati = Vec::new();
    for i in 0..de_scris {
        let a = (i * marime) as usize;
        let b = ((i + 1) * marime).min(total) as usize;
        let o = octeti(&simboluri[a..b], tip)?;
        tot.actualizeaza(&o);
        let nume = nume_bucata(i);
        bucati.push(Bucata { fisier: nume.clone(), inceput: i * marime, simboluri: (b - a) as u64,
                             sha256: sha256::sha256_hex(&o) });
        fisiere.push((nume, o));
    }
    let st = sha256::hex(&tot.termina());
    let index = index_json(tip, marime, total, &bucati, &st, m, partial, r);
    Ok((fisiere, index))
}

/// Ce trebuie din `index.json` ca să citești / verifici șirul.
#[derive(Clone, Debug)]
pub struct Index {
    pub tip: Tip,
    pub simboluri_total: u64,
    pub partial: bool,
    pub sha256_tot: String,
    pub bucati: Vec<Bucata>,
    /// Tot obiectul, în ordinea din fișier.
    pub json: Json,
}

fn camp<'a>(j: &'a Json, k: &str) -> Result<&'a Json, String> {
    j.cheie(k).ok_or_else(|| format!("index.json: lipsește {}", k))
}

fn intreg(j: &Json, k: &str) -> Result<u64, String> {
    camp(j, k)?.ca_i64().filter(|x| *x >= 0).map(|x| x as u64).ok_or_else(|| format!("index.json: {} nu e un întreg ≥ 0", k))
}

fn text_camp(j: &Json, k: &str) -> Result<String, String> {
    camp(j, k)?.ca_text().map(String::from).ok_or_else(|| format!("index.json: {} nu e text", k))
}

/// Citirea lui `index.json` (`CititorBucati`: versiunea trebuie să fie 1, tipul `int16` / `int32`).
pub fn citeste_index(b: &[u8]) -> Result<Index, String> {
    let t = core::str::from_utf8(b).map_err(|_| String::from("index.json nu e UTF-8"))?;
    let j = json::citeste(t)?;
    if camp(&j, "versiune")?.ca_i64() != Some(VERSIUNE) {
        return Err(String::from("index.json: versiune necunoscută"));
    }
    let tip = Tip::din_nume(&text_camp(&j, "tip")?)?;
    let mut bucati = Vec::new();
    match camp(&j, "bucati")? {
        Json::Lista(xs) => {
            for x in xs {
                bucati.push(Bucata { fisier: text_camp(x, "fisier")?, inceput: intreg(x, "inceput")?,
                                     simboluri: intreg(x, "simboluri")?, sha256: text_camp(x, "sha256")? });
            }
        }
        _ => return Err(String::from("index.json: bucati nu e o listă")),
    }
    let partial = matches!(camp(&j, "partial")?, Json::Bool(true));
    Ok(Index { tip, simboluri_total: intreg(&j, "simboluri_total")?, partial, sha256_tot: text_camp(&j, "sha256_tot")?,
               bucati, json: j })
}

/// `date_bucati.py verifica`: fiecare bucată dată are suma din index și mărimea potrivită, iar toate la un loc au
/// `sha256_tot`. `bucati` = octeții fiecărei bucăți, în ordinea din index.
pub fn verifica(ix: &Index, bucati: &[&[u8]]) -> Result<(), String> {
    if bucati.len() != ix.bucati.len() {
        return Err(format!("{} bucăți date, indexul are {}", bucati.len(), ix.bucati.len()));
    }
    let mut tot = Sha256::new();
    let mut inceput = 0u64;
    for (b, o) in ix.bucati.iter().zip(bucati) {
        if sha256::sha256_hex(o) != b.sha256 {
            return Err(format!("{}: SHA diferit", b.fisier));
        }
        if o.len() as u64 != b.simboluri * ix.tip.octeti() as u64 {
            return Err(format!("{}: {} octeți, indexul zice {} simboluri", b.fisier, o.len(), b.simboluri));
        }
        if b.inceput != inceput {
            return Err(format!("{}: începe la {}, după bucățile de dinainte ar fi {}", b.fisier, b.inceput, inceput));
        }
        inceput += b.simboluri;
        tot.actualizeaza(o);
    }
    if sha256::hex(&tot.termina()) != ix.sha256_tot {
        return Err(String::from("(tot șirul): SHA diferit"));
    }
    if inceput != ix.simboluri_total {
        return Err(String::from("simboluri_total nu e suma bucăților"));
    }
    Ok(())
}

/// Simbolurile unei bucăți (little-endian, tipul din index).
pub fn simboluri(o: &[u8], tip: Tip) -> Result<Vec<i64>, String> {
    let w = tip.octeti();
    if o.len() % w != 0 {
        return Err(String::from("bucata nu are un număr întreg de simboluri"));
    }
    Ok(o.chunks_exact(w).map(|c| match tip {
        Tip::Int16 => i16::from_le_bytes([c[0], c[1]]) as i64,
        Tip::Int32 => i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as i64,
    }).collect())
}
