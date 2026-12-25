//! Veriga 9 din `LANT-DATE.md`: harta surselor din W2 (`lucru/laborator/harta_surse_w2.json`), ca `construieste` din
//! `unelte/harta_surse_w2.py` (Kronos), fără Python și fără numpy.
//!
//! Scris de noi, după ce face unealta (citită în `Adriancu91/cyberspace`, commit `7bad548`): granițele surselor sunt
//! octeții din `info.json` minus `\r\n`-urile fiecărei surse (textul a fost codificat după `read_text`), căutate exact în
//! suma cumulată a lungimilor simbolurilor; apoi verificările (totaluri, `\r` singur, ordinea, începuturile decodate =
//! începutul fișierului sursei = textul din amestec, suma părților = 1). Rezultatul e JSON-ul unealtei, câmp cu câmp, în
//! aceeași ordine (`json.dumps(indent=1, ensure_ascii=False)`). Proba: `tests/harta.rs`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::amestec::AMESTEC;
use crate::json::Json;
use crate::pyjson;
use crate::tokenizer::Tokenizer;

pub const CARACTERE_VERIFICARE: usize = 200;
pub const BUCATI: &str = "lucru/bucati/w2_amestec_be12";
pub const AMESTEC_TXT: &str = "date/ws/amestec/antrenare.txt";
pub const INFO: &str = "date/ws/amestec/info.json";
pub const TOKENIZER: &str = "date/ws/bpe_16384.json";

/// `GRUPE`: grupa → sursele ei.
pub const GRUPE: [(&str, &[&str]); 7] = [
    ("en", &["date/tinystories_tot/antrenare.txt"]),
    ("wiki", &["wikipedia_ro"]),
    ("web", &["fineweb2_ro"]),
    ("carti", &["wikisource_ro"]),
    ("ro_alt", &["fabule_ro", "europarl_en_ro", "tatoeba_en_ro"]),
    ("cod", &["cod_stack", "cod_instruct"]),
    ("numere", &["numere"]),
];

/// Ce primește harta (în locul fișierelor de pe disc).
pub struct Intrare<'a> {
    /// `date/ws/amestec/info.json`, ca text
    pub info_json: &'a str,
    /// `date/ws/amestec/antrenare.txt`
    pub amestec: &'a [u8],
    /// `index.json` al bucăților, ca text, și octeții fiecărei bucăți, în ordinea din index
    pub index_json: &'a str,
    pub bucati: Vec<&'a [u8]>,
    pub tok: &'a Tokenizer,
    /// începutul fișierului fiecărei surse (cel puțin `2 · 200 + 2` caractere, sau tot fișierul); `None` = lipsește
    pub sursa: &'a dyn Fn(&str) -> Option<Vec<u8>>,
}

/// `sum(...)` din Python 3.12 pe numere reale: adunarea compensată Neumaier, iar compensarea se adaugă la sfârșit doar
/// dacă e nenulă și finită.
pub fn suma_python(v: &[f64]) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for &x in v {
        let t = s + x;
        if s.abs() >= x.abs() {
            c += (s - t) + x;
        } else {
            c += (x - t) + s;
        }
        s = t;
    }
    if c != 0.0 && c.is_finite() {
        s += c;
    }
    s
}

/// `tradu`: `\r\n` → `\n`, `\r` → `\n`.
fn tradu(t: &str) -> String {
    t.replace("\r\n", "\n").replace('\r', "\n")
}

fn primele(t: &str, n: usize) -> String {
    t.chars().take(n).collect()
}

/// `inceput_fisier`: primele `n` caractere după traducere (se citesc `2n + 2` caractere fără traducere, UTF-8 strict).
fn inceput_fisier(b: &[u8], n: usize) -> Result<String, String> {
    let s = match core::str::from_utf8(b) {
        Ok(s) => s,
        Err(e) => {
            // un fișier tăiat de cine cheamă poate avea o literă ruptă la capăt; un octet greșit înainte e eroare
            if e.error_len().is_some() {
                return Err(String::from("sursa nu e UTF-8 corect"));
            }
            core::str::from_utf8(&b[..e.valid_up_to()]).unwrap()
        }
    };
    let citit: String = s.chars().take(2 * n + 2).collect();
    Ok(primele(&tradu(&citit), n))
}

/// `text_din_amestec`: de la octetul dat, `8n + 8` octeți, decodați cu „replace”, traduși, primele `n` caractere.
fn text_din_amestec(b: &[u8], octet: usize, n: usize) -> String {
    let a = octet.min(b.len());
    let z = (octet + 8 * n + 8).min(b.len());
    primele(&tradu(&String::from_utf8_lossy(&b[a..z])), n)
}

fn i(x: u64) -> Json {
    Json::Int(x as i64)
}

fn opt(x: Option<u64>) -> Json {
    match x {
        Some(v) => i(v),
        None => Json::Nul,
    }
}

/// `construieste()`: (JSON-ul hărții ca valoare, `toate_ok`). Erorile sunt cele la care unealta se oprește cu excepție
/// (fișier lipsă, bucăți care nu se leagă, amestec mai scurt decât sursele).
pub fn construieste(x: &Intrare) -> Result<(Json, bool), String> {
    let fisa = crate::json::citeste(x.info_json)?;
    let surse_info = match fisa.cheie("surse") {
        Some(Json::Obiect(kv)) => kv.clone(),
        _ => return Err(String::from("info.json fără „surse”")),
    };
    let ordine: Vec<String> = surse_info.iter().map(|(k, _)| k.clone()).collect();
    let ordine_amestec: Vec<String> =
        AMESTEC.iter().map(|s| String::from(s.2)).filter(|s| ordine.contains(s)).collect();
    let tok = x.tok;
    let lungimi: Vec<u64> = (0..tok.marime() as u32).map(|s| tok.octeti(s).unwrap().len() as u64).collect();
    // bucățile din index.json
    let index = crate::json::citeste(x.index_json)?;
    if index.cheie("tip").and_then(|v| v.ca_text()) != Some("int16")
        || index.cheie("ordine_octeti").and_then(|v| v.ca_text()) != Some("little")
    {
        return Err(String::from("bucățile trebuie să fie int16 little-endian"));
    }
    let lista = match index.cheie("bucati") {
        Some(Json::Lista(v)) => v.clone(),
        _ => return Err(String::from("index.json fără „bucati”")),
    };
    if lista.len() != x.bucati.len() {
        return Err(String::from("numărul bucăților nu se potrivește cu index.json"));
    }
    let mut bucati: Vec<(u64, Vec<u32>)> = Vec::new(); // (început, simboluri)
    for (b, octeti) in lista.iter().zip(x.bucati.iter()) {
        let inceput = b.cheie("inceput").and_then(|v| v.ca_i64()).ok_or("bucată fără „inceput”")? as u64;
        let n = b.cheie("simboluri").and_then(|v| v.ca_i64()).ok_or("bucată fără „simboluri”")? as usize;
        if octeti.len() < 2 * n {
            return Err(String::from("bucată mai scurtă decât spune index.json"));
        }
        let s: Vec<u32> = (0..n).map(|k| i16::from_le_bytes([octeti[2 * k], octeti[2 * k + 1]]) as u16 as u32).collect();
        bucati.push((inceput, s));
    }
    // octeții surselor, `\r\n`-urile lor, granițele
    let mut lungimi_surse = Vec::new();
    for (_, v) in surse_info.iter() {
        lungimi_surse.push(v.cheie("octeti").and_then(|o| o.ca_i64()).ok_or("sursă fără „octeti”")? as u64);
    }
    let mut cr_surse: Vec<(u64, u64)> = Vec::new(); // (crlf, cr_singur)
    let mut poz = 0usize;
    for &n in lungimi_surse.iter() {
        let z = poz + n as usize;
        if z > x.amestec.len() {
            return Err(String::from("amestecul se termină înainte de capătul surselor"));
        }
        let felie = &x.amestec[poz..z];
        let cr = felie.iter().filter(|&&b| b == b'\r').count() as u64;
        let crlf = felie.windows(2).filter(|w| w == b"\r\n").count() as u64;
        cr_surse.push((crlf, cr - crlf));
        poz = z;
    }
    let (mut granite, mut granite_traduse, mut acum, mut acum_t) = (Vec::from([0u64]), Vec::from([0u64]), 0u64, 0u64);
    for (n, c) in lungimi_surse.iter().zip(cr_surse.iter()) {
        acum += n;
        acum_t += n - c.0;
        granite.push(acum);
        granite_traduse.push(acum_t);
    }
    let total_crlf: u64 = cr_surse.iter().map(|c| c.0).sum();
    // cauta_granitele
    let mut gasite: Vec<Option<u64>> = alloc::vec![None; granite_traduse.len()];
    let (mut baza, mut total_simboluri) = (0u64, 0u64);
    for (inceput, s) in bucati.iter() {
        if *inceput != total_simboluri {
            return Err(format!("o bucată începe la {}, așteptam {}", inceput, total_simboluri));
        }
        let mut inceputuri = Vec::with_capacity(s.len());
        let mut acum_b = baza;
        for &sim in s.iter() {
            inceputuri.push(acum_b);
            acum_b += *lungimi.get(sim as usize).ok_or("simbol în afara tokenizerului")?;
        }
        let sfarsit = acum_b;
        for (k, &t) in granite_traduse.iter().enumerate() {
            if gasite[k].is_none() && baza <= t && t < sfarsit {
                let j = inceputuri.partition_point(|&v| v < t);
                if j < s.len() && inceputuri[j] == t {
                    gasite[k] = Some(inceput + j as u64);
                }
            }
        }
        baza = sfarsit;
        total_simboluri += s.len() as u64;
    }
    for (k, &t) in granite_traduse.iter().enumerate() {
        if gasite[k].is_none() && t == baza {
            gasite[k] = Some(total_simboluri);
        }
    }
    let total_octeti = baza;
    let marime_fisier = x.amestec.len() as u64;
    let octeti_info = fisa.cheie("octeti").and_then(|v| v.ca_i64()).ok_or("info.json fără „octeti”")? as u64;
    let total_octeti_ok = total_octeti == marime_fisier - total_crlf && marime_fisier - total_crlf == acum_t
        && marime_fisier == octeti_info && octeti_info == acum;
    let fara_cr_singur = cr_surse.iter().all(|c| c.1 == 0);
    let ordinea_ok = ordine == ordine_amestec;
    let mut verificari = Json::obiect(alloc::vec![
        ("total_octeti_simboluri", i(total_octeti)),
        ("marime_antrenare_txt", i(marime_fisier)),
        ("crlf_total", i(total_crlf)),
        ("marime_minus_crlf", i(marime_fisier - total_crlf)),
        ("octeti_info_json", i(octeti_info)),
        ("total_octeti_ok", Json::Bool(total_octeti_ok)),
        ("fara_cr_singur", Json::Bool(fara_cr_singur)),
        ("ordinea_ca_in_AMESTEC", Json::Bool(ordinea_ok)),
    ]);
    let simbolurile_de_la = |pozitie: u64, cate: usize| -> Vec<u32> {
        let mut rez = Vec::new();
        for (inceput, s) in bucati.iter() {
            let n = s.len() as u64;
            if inceput + n <= pozitie || rez.len() >= cate {
                continue;
            }
            let de_la = pozitie.saturating_sub(*inceput) as usize;
            let pana = (de_la + cate - rez.len()).min(s.len());
            rez.extend_from_slice(&s[de_la.min(s.len())..pana]);
        }
        rez
    };
    let granite_ok = gasite.iter().all(|p| p.is_some());
    let n_car = CARACTERE_VERIFICARE;
    let mut surse: Vec<Vec<(&str, Json)>> = Vec::new();
    let mut ok_octeti = true;
    let mut ok_inceput = true;
    for (k, (s, v)) in surse_info.iter().enumerate() {
        let (start, stop) = (gasite[k], gasite[k + 1]);
        let mut e: Vec<(&str, Json)> = alloc::vec![
            ("sursa", Json::text(s)),
            ("categorie", v.cheie("categorie").cloned().unwrap_or(Json::Nul)),
            ("octet_inceput", i(granite[k])),
            ("octet_sfarsit", i(granite[k + 1])),
            ("crlf", i(cr_surse[k].0)),
            ("cr_singur", i(cr_surse[k].1)),
            ("octet_tradus_inceput", i(granite_traduse[k])),
            ("octet_tradus_sfarsit", i(granite_traduse[k + 1])),
            ("simbol_inceput", opt(start)),
            ("simbol_sfarsit", opt(stop)),
        ];
        let om = start.is_some() && stop.is_some()
            && lungimi_surse[k] - cr_surse[k].0 == granite_traduse[k + 1] - granite_traduse[k];
        ok_octeti &= om;
        e.push(("octeti_minus_crlf_ok", Json::Bool(om)));
        match start {
            Some(st) => {
                let sim = simbolurile_de_la(st, n_car * 2 + 16);
                let mut b = Vec::new();
                for &q in sim.iter() {
                    b.extend_from_slice(tok.octeti(q).ok_or("simbol în afara tokenizerului")?);
                }
                let decodat = primele(&String::from_utf8_lossy(&b), n_car);
                let fisier = (x.sursa)(&crate::amestec::cale_sursa(s))
                    .ok_or_else(|| format!("lipsește fișierul sursei {} (unealta se oprește aici)", s))?;
                let din_sursa = inceput_fisier(&fisier, n_car)?;
                let din_amestec = text_din_amestec(x.amestec, granite[k] as usize, n_car);
                let bun = decodat == din_sursa && din_sursa == din_amestec;
                ok_inceput &= bun;
                e.push(("inceput_ok", Json::Bool(bun)));
                e.push(("inceput_decodat", Json::text(&primele(&decodat, 80))));
                if !bun {
                    e.push(("inceput_sursa", Json::text(&primele(&din_sursa, 80))));
                    e.push(("inceput_amestec", Json::text(&primele(&din_amestec, 80))));
                }
            }
            None => {
                ok_inceput = false;
                e.push(("inceput_ok", Json::Bool(false)));
            }
        }
        surse.push(e);
    }
    verificari.pune("granite_exacte", Json::Bool(granite_ok));
    verificari.pune("octeti_pe_surse_ok", Json::Bool(ok_octeti));
    verificari.pune("inceputuri_ok", Json::Bool(ok_inceput));
    let mut suma_ok = false;
    let mut simboluri_surse: Vec<u64> = Vec::new();
    if granite_ok {
        let mut parti = Vec::new();
        for (k, e) in surse.iter_mut().enumerate() {
            let n = gasite[k + 1].unwrap() - gasite[k].unwrap();
            simboluri_surse.push(n);
            let pr = n as f64 / total_simboluri as f64;
            parti.push(pr);
            e.push(("simboluri", i(n)));
            e.push(("parte_reala", Json::Real(pr)));
            e.push(("parte_octeti", Json::Real((granite[k + 1] - granite[k]) as f64 / marime_fisier as f64)));
        }
        let suma = suma_python(&parti);
        verificari.pune("suma_partilor", Json::Real(suma));
        suma_ok = (suma - 1.0).abs() < 1e-12 && simboluri_surse.iter().sum::<u64>() == total_simboluri;
    }
    verificari.pune("suma_partilor_ok", Json::Bool(suma_ok));
    let mut pe_grupe: Vec<(String, Json)> = Vec::new();
    let mut toate_in_grupe = None;
    if granite_ok {
        toate_in_grupe = Some(ordine.iter().all(|s| GRUPE.iter().any(|(_, m)| m.contains(&s.as_str()))));
        verificari.pune("toate_sursele_in_grupe", Json::Bool(toate_in_grupe.unwrap()));
        for (g, membri) in GRUPE.iter() {
            let idx: Vec<usize> = membri.iter().filter_map(|m| ordine.iter().position(|s| s == m)).collect();
            let sim: u64 = idx.iter().map(|&k| simboluri_surse[k]).sum();
            pe_grupe.push((String::from(*g), Json::obiect(alloc::vec![
                ("surse", Json::Lista(idx.iter().map(|&k| Json::text(&ordine[k])).collect())),
                ("intervale", Json::Lista(idx.iter().map(|&k| Json::Lista(alloc::vec![opt(gasite[k]), opt(gasite[k + 1])]))
                    .collect())),
                ("simboluri", i(sim)),
                ("parte_reala", Json::Real(sim as f64 / total_simboluri as f64)),
            ])));
        }
    }
    let toate_ok = total_octeti_ok && ordinea_ok && fara_cr_singur && ok_octeti && granite_ok && ok_inceput && suma_ok
        && toate_in_grupe.unwrap_or(false);
    verificari.pune("toate_ok", Json::Bool(toate_ok));
    let harta = Json::obiect(alloc::vec![
        ("ce_este", Json::text("S155 (C-175 D0): harta surselor din W2 în simboluri (lucru/bucati/w2_amestec_be12)")),
        ("regula", Json::text("(a) granițele în textul tradus: octeții sursei minus „\\r\\n”-urile ei (supraveghetor, 3 dec 23:15)")),
        ("simboluri_total", i(total_simboluri)),
        ("octeti_total", i(total_octeti)),
        ("crlf_total", i(total_crlf)),
        ("bucati", Json::obiect(alloc::vec![
            ("director", Json::text(BUCATI)),
            ("sha256_tot", index.cheie("sha256_tot").cloned().unwrap_or(Json::Nul)),
        ])),
        ("amestec", Json::obiect(alloc::vec![("fisier", Json::text(AMESTEC_TXT)), ("info", Json::text(INFO))])),
        ("tokenizer", Json::text(TOKENIZER)),
        ("ordinea_surselor", Json::Lista(ordine.iter().map(|s| Json::text(s)).collect())),
        ("surse", Json::Lista(surse.into_iter().map(Json::obiect).collect())),
        ("grupe", Json::Obiect(pe_grupe)),
        ("verificari", verificari),
    ]);
    Ok((harta, toate_ok))
}

/// `json.dumps(harta, ensure_ascii=False, indent=1)` (fără `secunde`, pe care îl pune doar `main`).
pub fn scrie(harta: &Json) -> String {
    pyjson::scrie(harta)
}
