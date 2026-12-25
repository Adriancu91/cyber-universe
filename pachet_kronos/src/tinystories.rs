//! Veriga 3 din `LANT-DATE.md`: pregătirea textului TinyStories (`date/tinystories_tot/antrenare.txt`, `validare.txt`,
//! `info.json`), ca `pregateste` din `module/date_tinystories.py` (Kronos, prin `DateTinyStories` și
//! `unelte/pregateste_tinystories_tot.py`), fără Python. Descărcarea nu e aici: crate-ul primește bucata de octeți pe
//! care unealta ar fi descărcat-o ([`Cerute::bucata_antrenare`] spune care e: de la ce octet, câți).
//!
//! Scris de noi, după ce face unealta (citită în `Adriancu91/cyberspace`, commit `7bad548`):
//! - bucata descărcată se citește ca UTF-8 sărind octeții greșiți (`errors="ignore"`), se taie la `<|endoftext|>`, se
//!   aruncă prima și ultima bucată (pot fi tăiate), fiecare poveste cu `strip()`, cele goale scoase;
//! - validarea: fie copia exactă a `validare.txt` dintr-un set pregătit (`validare_din`, citit ca text: `\r\n` → `\n`),
//!   fie o bucată din fișierul oficial de validare;
//! - se scot poveștile care apar identic în alte seturi (`fara_povestile_din`) și în validare (sau, fără
//!   `validare_din`, poveștile de validare care apar în antrenare);
//! - se scrie `"\n<|endoftext|>\n".join(povesti) + "\n"` cu `write_text` fără `newline=` (pe Windows: `\r\n`), iar
//!   `info.json` cu `json.dumps(indent=2, ensure_ascii=False)`, tot fără `newline=`.
//! Proba: `tests/tinystories.rs`.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::Json;
use crate::{cu_randuri, pyjson, text_py, Randuri};

pub const SEPARATOR: &str = "<|endoftext|>";
pub const SURSA: &str = "roneneldan/TinyStories (Hugging Face), licență CDLA-Sharing-1.0";
pub const VERSIUNE_PREGATIRE: i64 = 1;

/// Setările cerute (`cerute` din `DateTinyStories.__init__`). Numerele se scriu în `info.json` ca numere reale (cum vin
/// din configurarea TOML: `megaocteti = 2230.0`).
#[derive(Clone, Debug)]
pub struct Cerute {
    pub megaocteti: f64,
    pub procent_validare: f64,
    pub url_antrenare: String,
    pub url_validare: String,
    pub decalaj_antrenare_mo: f64,
    pub decalaj_validare_mo: f64,
    pub fara_povestile_din: Vec<String>,
    /// dosarul setului a cărui validare se copiază (gol = fără)
    pub validare_din: String,
}

impl Cerute {
    fn total(&self) -> f64 {
        self.megaocteti * 1_000_000.0
    }

    fn p(&self) -> f64 {
        if self.validare_din.is_empty() { self.procent_validare } else { 0.0 }
    }

    /// (decalaj, octeți) ai bucății din fișierul oficial de antrenare: `int(decalaj_mo · 10^6)`, `int(total · (1 − p))`.
    pub fn bucata_antrenare(&self) -> (u64, u64) {
        ((self.decalaj_antrenare_mo * 1_000_000.0) as u64, (self.total() * (1.0 - self.p())) as u64)
    }

    /// Bucata din fișierul oficial de validare, doar fără `validare_din`.
    pub fn bucata_validare(&self) -> Option<(u64, u64)> {
        if !self.validare_din.is_empty() {
            return None;
        }
        Some(((self.decalaj_validare_mo * 1_000_000.0) as u64, (self.total() * self.p()) as u64))
    }

    /// Verificările din `DateTinyStories.__init__` (fără cea a fișierului `validare_din`, care ține de disc).
    pub fn verifica(&self) -> Result<(), String> {
        if !(self.megaocteti > 0.0 && self.megaocteti <= 5000.0) {
            return Err(String::from("megaocteti trebuie să fie între 0 și 5000"));
        }
        if !(self.procent_validare > 0.0 && self.procent_validare < 0.5) {
            return Err(String::from("procent_validare trebuie să fie între 0 și 0.5"));
        }
        if self.decalaj_antrenare_mo < 0.0 || self.decalaj_validare_mo < 0.0 {
            return Err(String::from("decalajele nu pot fi negative"));
        }
        Ok(())
    }

    fn ca_json(&self) -> Vec<(String, Json)> {
        let mut v = Vec::from([
            (String::from("versiune"), Json::Int(VERSIUNE_PREGATIRE)),
            (String::from("megaocteti"), Json::Real(self.megaocteti)),
            (String::from("procent_validare"), Json::Real(self.procent_validare)),
            (String::from("url_antrenare"), Json::text(&self.url_antrenare)),
            (String::from("url_validare"), Json::text(&self.url_validare)),
        ]);
        if self.decalaj_antrenare_mo != 0.0 || self.decalaj_validare_mo != 0.0 || !self.fara_povestile_din.is_empty() {
            v.push((String::from("decalaj_antrenare_mo"), Json::Real(self.decalaj_antrenare_mo)));
            v.push((String::from("decalaj_validare_mo"), Json::Real(self.decalaj_validare_mo)));
            v.push((String::from("fara_povestile_din"),
                    Json::Lista(self.fara_povestile_din.iter().map(|d| Json::text(d)).collect())));
        }
        if !self.validare_din.is_empty() {
            v.push((String::from("validare_din"), Json::text(&self.validare_din)));
        }
        v
    }
}

/// Bucata `[decalaj, decalaj + octeti)` dintr-un fișier întreg (cât ar citi unealta dintr-un fișier local sau cu Range).
pub fn felie(fisier: &[u8], (decalaj, octeti): (u64, u64)) -> &[u8] {
    let a = (decalaj as usize).min(fisier.len());
    let b = (decalaj.saturating_add(octeti) as usize).min(fisier.len());
    &fisier[a..b]
}

/// `octeti.decode("utf-8", errors="ignore")`: octeții care nu fac parte dintr-o literă UTF-8 corectă se sar.
pub fn utf8_ignore(mut b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len());
    loop {
        match core::str::from_utf8(b) {
            Ok(s) => {
                out.push_str(s);
                return out;
            }
            Err(e) => {
                let bun = e.valid_up_to();
                out.push_str(core::str::from_utf8(&b[..bun]).unwrap());
                match e.error_len() {
                    Some(n) => b = &b[bun + n..],
                    None => return out, // literă tăiată la capăt
                }
            }
        }
    }
}

/// `Path.read_text(encoding="utf-8")`: UTF-8 strict, rândurile „universale” (`\r\n` și `\r` → `\n`).
pub fn citeste_text(b: &[u8]) -> Result<String, String> {
    let s = core::str::from_utf8(b).map_err(|e| format!("UTF-8 greșit la octetul {}", e.valid_up_to()))?;
    Ok(s.replace("\r\n", "\n").replace('\r', "\n"))
}

/// `_povesti_intregi`: poveștile dintr-o bucată descărcată, fără prima și ultima.
pub fn povesti_intregi(octeti: &[u8]) -> Vec<String> {
    let text = utf8_ignore(octeti);
    let bucati: Vec<&str> = text.split(SEPARATOR).collect();
    if bucati.len() < 2 {
        return Vec::new();
    }
    bucati[1..bucati.len() - 1].iter().map(|p| text_py::strip(p)).filter(|p| !p.is_empty()).map(String::from).collect()
}

fn povesti_din_text(t: &str) -> Vec<String> {
    t.split(SEPARATOR).map(|p| text_py::strip(p)).filter(|p| !p.is_empty()).map(String::from).collect()
}

/// `_scrie`: textul fișierului (înainte de traducerea rândurilor) și octeții lui UTF-8, cât îi numără unealta.
fn text_povesti(povesti: &[String]) -> String {
    let mut t = povesti.join(&format!("\n{}\n", SEPARATOR));
    t.push('\n');
    t
}

/// Ce primește pregătirea: octeții pe care unealta i-ar citi.
pub struct Intrare<'a> {
    /// bucata din fișierul oficial de antrenare ([`Cerute::bucata_antrenare`], [`felie`])
    pub antrenare: &'a [u8],
    /// fără `validare_din`: bucata din fișierul oficial de validare ([`Cerute::bucata_validare`])
    pub validare: Option<&'a [u8]>,
    /// cu `validare_din`: conținutul fișierului `<validare_din>/validare.txt`
    pub validare_din: Option<&'a [u8]>,
    /// conținutul fișierelor `antrenare.txt` și `validare.txt` care există în dosarele `fara_povestile_din`, în ordine
    pub alte: Vec<&'a [u8]>,
}

pub struct Iesire {
    pub antrenare: Vec<u8>,
    pub validare: Vec<u8>,
    pub info_json: Vec<u8>,
}

/// `pregateste(director, cerute)`.
pub fn pregateste(c: &Cerute, i: &Intrare, r: Randuri) -> Result<Iesire, String> {
    c.verifica()?;
    let antrenare_bruta = povesti_intregi(i.antrenare);
    let cu_validare_din = !c.validare_din.is_empty();
    let validare_bruta = if cu_validare_din {
        povesti_din_text(&citeste_text(i.validare_din.ok_or("lipsește validare.txt din validare_din")?)?)
    } else {
        povesti_intregi(i.validare.ok_or("lipsește bucata de validare")?)
    };
    let mut alte: BTreeSet<String> = BTreeSet::new();
    for f in i.alte.iter() {
        alte.extend(povesti_din_text(&citeste_text(f)?));
    }
    let mut antrenare: Vec<String> = antrenare_bruta.iter().filter(|p| !alte.contains(*p)).cloned().collect();
    let validare: Vec<String>;
    let mut scoase_ca_in_validare = 0usize;
    if cu_validare_din {
        let din_validare: BTreeSet<&String> = validare_bruta.iter().collect();
        let inainte = antrenare.len();
        antrenare.retain(|p| !din_validare.contains(p));
        scoase_ca_in_validare = inainte - antrenare.len();
        validare = validare_bruta.clone();
    } else {
        let din_antrenare: BTreeSet<&String> = antrenare.iter().collect();
        validare = validare_bruta.iter().filter(|p| !din_antrenare.contains(*p) && !alte.contains(*p)).cloned().collect();
    }
    if antrenare.is_empty() || validare.is_empty() {
        return Err(String::from(
            "Bucata descărcată din TinyStories nu are destule povești întregi; mărește megaocteti."));
    }
    let text_antrenare = text_povesti(&antrenare);
    let mut info = c.ca_json();
    info.push((String::from("sursa"), Json::text(SURSA)));
    info.push((String::from("povesti_antrenare"), Json::Int(antrenare.len() as i64)));
    info.push((String::from("povesti_validare"), Json::Int(validare.len() as i64)));
    info.push((String::from("scoase_din_antrenare"), Json::Int((antrenare_bruta.len() - antrenare.len()) as i64)));
    info.push((String::from("scoase_din_validare"), Json::Int((validare_bruta.len() - validare.len()) as i64)));
    info.push((String::from("octeti_antrenare"), Json::Int(text_antrenare.len() as i64)));
    let fisier_validare = if cu_validare_din {
        let copie = i.validare_din.unwrap().to_vec(); // `shutil.copyfile`: octet cu octet
        info.push((String::from("octeti_validare"), Json::Int(citeste_text(&copie)?.len() as i64)));
        info.push((String::from("scoase_ca_in_validare"), Json::Int(scoase_ca_in_validare as i64)));
        copie
    } else {
        let t = text_povesti(&validare);
        info.push((String::from("octeti_validare"), Json::Int(t.len() as i64)));
        cu_randuri(&t, r)
    };
    Ok(Iesire {
        antrenare: cu_randuri(&text_antrenare, r),
        validare: fisier_validare,
        info_json: cu_randuri(&pyjson::scrie_cu_indent(&Json::Obiect(info), 2), r),
    })
}
