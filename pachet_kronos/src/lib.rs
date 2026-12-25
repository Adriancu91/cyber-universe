//! `pachet_kronos`: scrie și verifică pachetul de antrenare al lui Kronos (dosarul pe care OS-ul îl citește cu
//! `antrenare copiaza-pachet`, `--ferestre-pachet`, `--start-pachet`), fără Python și fără Windows.
//!
//! Ce face (descrierea completă, câmp cu câmp: `../FORMAT.md`):
//! - [`tragere::trage`]: începuturile și grupele ferestrelor, exact ca `unelte/pachet_os.py` (același generator, aceeași
//!   ordine a tragerilor);
//! - [`kfe1::Ferestre`]: `ferestre.bin` (KFE1 v1), scris și citit;
//! - [`format_md`]: `FORMAT.md`, textul fix pe care îl scrie unealta;
//! - [`sha256sums`] / [`verifica_sume`]: `SHA256SUMS` (SHA-256 scris de noi, [`sha256`]);
//! - [`tokenizer::Tokenizer`]: textul → simboluri (BPE, regulile `ws` ale datelor W2) și înapoi;
//! - [`bucati`]: șirul de simboluri pe bucăți, `bucata_NNNNN.bin` + `index.json` (`unelte/date_bucati.py`);
//! - [`reteta::pachet_os`]: pachetul întreg cu `reteta.json` (`unelte/pachet_os.py --fara-start`);
//! - [`s219`]: șirul unic W2 + conversație și pachetul lui (`unelte/pachet_os_amestec.py`), cu generatorul lui Python
//!   ([`pyrandom`]); [`pyjson`]: JSON și numerele scrise exact ca Python.
//! - [`curatare`]: textul brut → text curat (`unelte/curata_date_ws.py`, proză și cod simplu), cu NFC, `lower()`
//!   ([`text_py`]) și BLAKE2b ([`blake2b`]) scrise de noi.
//! - [`rex`]: expresiile regulate ale uneltelor Kronos (ca `re` din Python 3.12); [`wiki`]: filtrul articolelor Wikipedia
//!   al conversației (`unelte/conversatie_wikipedia.py`, `pereche_din`); [`fapte`]: faptele și perechile de chat C2
//!   (`unelte/conversatie_chat.py` `fapte_din` și pasul `perechi`, cu `Random(1126)`); [`formulari`]: C3, generatoarele
//!   și amestecul pasului `formulari4` (cu `Random(1131)`), cu examenele date ca mulțimi.
//! - [`wiki_nou`]: bucata nouă de Wikipedia; [`bz2`] (dezarhivarea), [`xml_wiki`] (paginile arhivei) și [`wikitext`]
//!   (wikitext → text, regulile din `../WIKITEXT.md`): de la arhiva `.xml.bz2` la bucată, fără nimic din afară.
//!
//! - [`a2`]: a doua noapte pe ferestre nevăzute (`unelte/pachet_os_a2.py`: `reordoneaza`, `verifica`), cu cititorul
//!   `KGR1` al startului ([`kgr`]).
//!
//! - [`numara`]: tabelul „memoriei numărate” (S229) direct din pachet, pe felii `MEMFELv1` (formatul lui `e25-memoria`).
//! - [`numara_taiat`]: același tabel, dar direct tăiat (`MEMNUMv2`), pe intervale ale ultimului simbol, fără felii.
//! - [`c4`]: veriga C4 a conversației (`unelte/s217_conversatie_pas.py curata`): scoaterea celor ținute deoparte și șirul `conv_ec1`.
//! - [`noapte`]: e bun un dosar de pachet de pus pe stick pentru o noapte (programul `verifica_noapte`).
//! - [`parquet`]: cititorul nostru de Parquet (Thrift compact, Snappy), pentru lista id ⇥ titlu a copiei W2.
//!
//! Nu face: `start_f32.kgr` (greutățile de start se trag pe placă, cu generatorul plăcii; vezi `../FORMAT.md` §7, Î5).
//! Fără `std`, fără dependențe: se poate lega în nucleul OS-ului.

#![no_std]

extern crate alloc;

pub mod a2;
pub mod aduna;
pub mod amestec;
pub mod blake2b;
pub mod bpe;
pub mod bucati;
pub mod bz2;
pub mod c4;
pub mod curatare;
pub mod discutii;
pub mod fapte;
pub mod formulari;
mod formulari_date;
mod fapte_date;
pub mod generator;
pub mod harta;
pub mod inflate;
pub mod json;
pub mod kfe1;
pub mod kgr;
pub mod numara;
pub mod numara_taiat;
pub mod noapte;
pub mod numere;
pub mod ortografie;
pub mod parquet;
pub mod pyjson;
pub mod pyrandom;
pub mod reteta;
pub mod rex;
pub mod s219;
pub mod sha1;
pub mod sha256;
pub mod simboluri;
pub mod tinystories;
pub mod tokenizer;
pub mod text_py;
pub mod tragere;
pub mod unicode_clase;
pub mod unicode_nfc;
pub mod unicode_ascii;
mod unicode_fapte;
pub mod unicode_sus;
pub mod wiki;
pub mod wiki_nou;
pub mod wikitext;
pub mod xml_wiki;
pub mod zstd;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub use kfe1::Ferestre;
pub use tragere::{Grupa, Tragere, FARA_GRUPA, GRUPE};

/// Felul în care se termină rândurile în fișierele text ale pachetului. Unealta Python scrie cu `Path.write_text`, care
/// pe Windows face din fiecare `\n` un `\r\n`: pachetele reale (făcute pe Windows) au `\r\n` (de aceea `FORMAT.md` are
/// 1.262 de octeți și suma `4df1d0d9…`); aceeași unealtă pe Linux scrie `\n` (1.238 de octeți).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Randuri {
    /// `\r\n`, ca pachetele făcute pe Windows (cele de până acum).
    Windows,
    /// `\n`, ca unealta rulată pe Linux.
    Linux,
}

pub(crate) fn cu_randuri(text: &str, r: Randuri) -> Vec<u8> {
    match r {
        Randuri::Linux => text.as_bytes().to_vec(),
        Randuri::Windows => {
            let mut b = Vec::with_capacity(text.len() + text.len() / 32);
            for c in text.bytes() {
                if c == b'\n' {
                    b.push(b'\r');
                }
                b.push(c);
            }
            b
        }
    }
}

/// Textul fix din unealtă (`pachet_os.FORMAT_MD`), cu rânduri `\n`.
pub const FORMAT_MD: &str = include_str!("FORMAT_KFE1.md");

/// `FORMAT.md` al pachetului, octet cu octet.
pub fn format_md(r: Randuri) -> Vec<u8> {
    cu_randuri(FORMAT_MD, r)
}

/// Parametrii unei liste de ferestre (cei din `reteta.json` → `argumente` / `setari_model` și `ferestre.pasi`).
#[derive(Clone, Debug)]
pub struct Parametri {
    pub samanta: u64,
    pub pasi: u64,
    pub adunare: u32,
    pub lot: u32,
    pub context: u32,
    /// K: 1 la rețeta 0, `--k` la rețeta 1.
    pub k: u32,
}

/// Lista de ferestre a unei rulări: trasă, gata de scris. Numele grupelor sunt mereu cele 7 din [`GRUPE`] (și la
/// tragerea uniformă, unde nicio fereastră nu are grupă).
pub fn ferestre(p: &Parametri, t: &Tragere) -> Result<Ferestre, String> {
    if p.adunare == 0 || p.lot == 0 || p.pasi == 0 {
        return Err(String::from("pași, adunare și lot trebuie să fie cel puțin 1"));
    }
    if let Tragere::PeGrupe { grupe, .. } = t {
        if grupe.len() != GRUPE.len() {
            return Err(format!("{} grupe; datele W2 au {}", grupe.len(), GRUPE.len()));
        }
    }
    let lungime = p.context as u64 + p.k as u64;
    let (inceputuri, grupe) = tragere::trage(t, p.samanta, p.pasi, p.adunare, p.lot, lungime)?;
    if let Tragere::Uniform { simboluri_total } = t {
        verifica_in_sir(&inceputuri, lungime, *simboluri_total)?;
    }
    Ok(Ferestre {
        pasi: p.pasi,
        adunare: p.adunare,
        lot: p.lot,
        context: p.context,
        k: p.k,
        nume_grupe: GRUPE.iter().map(|g| String::from(*g)).collect(),
        inceputuri,
        grupe,
    })
}

/// Fiecare fereastră (`lungime` simboluri) încape în șir; aceeași verificare ca unealta înainte să scrie.
pub fn verifica_in_sir(inceputuri: &[i64], lungime: u64, simboluri_total: u64) -> Result<(), String> {
    for (i, &x) in inceputuri.iter().enumerate() {
        if x < 0 || (x as u64).saturating_add(lungime) > simboluri_total {
            return Err(format!("fereastra {} (la {}) iese din șirul de {} simboluri", i, x, simboluri_total));
        }
    }
    Ok(())
}

/// `SHA256SUMS`: câte un rând „<suma>  <nume>” pentru fiecare fișier, în ordinea numelor (ca `sorted` din Python, pe
/// octeții UTF-8), cu rândurile `r`.
pub fn sha256sums(fisiere: &[(&str, &[u8])], r: Randuri) -> Vec<u8> {
    let mut f: Vec<&(&str, &[u8])> = fisiere.iter().collect();
    f.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut t = String::new();
    for (n, b) in f {
        t.push_str(&sha256::sha256_hex(b));
        t.push_str("  ");
        t.push_str(n);
        t.push('\n');
    }
    cu_randuri(&t, r)
}

/// Citește `SHA256SUMS` (rânduri `\n` sau `\r\n`) → (suma, nume).
pub fn citeste_sume(b: &[u8]) -> Result<Vec<(String, String)>, String> {
    let t = core::str::from_utf8(b).map_err(|_| String::from("SHA256SUMS nu e text UTF-8"))?;
    let mut out = Vec::new();
    for (i, rand) in t.split('\n').enumerate() {
        let rand = rand.strip_suffix('\r').unwrap_or(rand);
        if rand.is_empty() {
            continue;
        }
        let (h, n) = rand.split_once("  ").ok_or_else(|| format!("SHA256SUMS, rândul {}: lipsesc cele două spații", i + 1))?;
        if h.len() != 64 || !h.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
            return Err(format!("SHA256SUMS, rândul {}: suma nu are 64 de cifre hexazecimale mici", i + 1));
        }
        out.push((String::from(h), String::from(n)));
    }
    Ok(out)
}

/// Fiecare fișier dat trebuie să fie în `SHA256SUMS`, cu aceeași sumă; întoarce numele fișierelor din `SHA256SUMS` care
/// n-au fost date (de exemplu `start_f32.kgr`, prea mare ca să fie citit aici).
pub fn verifica_sume(sume: &[u8], fisiere: &[(&str, &[u8])]) -> Result<Vec<String>, String> {
    let s = citeste_sume(sume)?;
    for (n, b) in fisiere {
        let (h, _) = s.iter().find(|(_, x)| x == n).ok_or_else(|| format!("{} lipsește din SHA256SUMS", n))?;
        if *h != sha256::sha256_hex(b) {
            return Err(format!("{}: SHA-256 nu e cel din SHA256SUMS", n));
        }
    }
    Ok(s.into_iter().filter(|(_, x)| !fisiere.iter().any(|(n, _)| n == x)).map(|(_, x)| x).collect())
}

/// Verificarea unui `ferestre.bin` citit: antetul se potrivește cu parametrii, grupele sunt în listă (sau 255), iar la
/// tragerea uniformă toate grupele sunt 255; fiecare fereastră (context + K) încape în `simboluri_total`, dacă e dat.
pub fn verifica_ferestre(f: &Ferestre, p: Option<&Parametri>, simboluri_total: Option<u64>) -> Result<(), String> {
    if let Some(p) = p {
        if (f.pasi, f.adunare, f.lot, f.context, f.k) != (p.pasi, p.adunare, p.lot, p.context, p.k) {
            return Err(format!(
                "antetul spune {} pași × adunare {} × lot {}, context {}, K {}; rețeta: {} × {} × {}, {}, {}",
                f.pasi, f.adunare, f.lot, f.context, f.k, p.pasi, p.adunare, p.lot, p.context, p.k
            ));
        }
    }
    let ng = f.nume_grupe.len();
    if let Some(i) = f.grupe.iter().position(|&g| g != FARA_GRUPA && g as usize >= ng) {
        return Err(format!("fereastra {}: grupa {} nu e în lista de {} nume", i, f.grupe[i], ng));
    }
    if let Some(t) = simboluri_total {
        verifica_in_sir(&f.inceputuri, f.context as u64 + f.k as u64, t)?;
    }
    Ok(())
}

/// Fișierele pe care le scrie crate-ul pentru un pachet: `ferestre.bin` și `FORMAT.md` (restul: `../FORMAT.md` §5).
pub fn fisiere_pachet(p: &Parametri, t: &Tragere, r: Randuri) -> Result<Vec<(String, Vec<u8>)>, String> {
    let f = ferestre(p, t)?;
    Ok(alloc::vec![(String::from("FORMAT.md"), format_md(r)), (String::from("ferestre.bin"), f.scrie()?)])
}
