//! Bucata nouă de Wikipedia (runda a noua, partea 2; `../WIKI-NOU.md`): din articolele unei arhive Wikipedia RO noi, deja
//! desfăcute în text (id, titlu, text, în ordinea arhivei), păstrează doar ce **nu** e în copia W2 (1 nov 2023), fără
//! titlurile ținute deoparte și fără textele care ating examenele, curățat exact ca `wikipedia_ro` din W2
//! (`curatare::normalizeaza`, `e_stricat`, `amprenta`, dovedite față de `unelte/curata_date_ws.py`, FORMAT.md §15).
//! Nu există o unealtă Kronos pentru pasul acesta: regula e propunerea noastră (WIKI-NOU.md §3), scrisă de două ori
//! (aici și în `proba/valori_wiki_nou.py`, cu funcțiile Kronos neschimbate), iar hotărârea e a lui Kronos.
//!
//! Ferestrele „de ferit” sunt cele ale uneltei Kronos `unelte/scurgeri_examen.py` (`amprente`, `coduri`), folosite de
//! `hrana_fineweb_rest.py` (S110) pentru același lucru la FineWeb-2: amprenta fiecărei bucăți de `lungime` litere la rând
//! (litere = coduri Unicode), `h = Σ (c + 1) · 1 000 003^(L−1−k)` modulo 2⁶⁴. Mulțimile (titluri, examene) vin din afară.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::curatare::{amprenta, e_stricat, normalizeaza, Fel, SEPARATOR};
use crate::json::Json;
use crate::text_py::strip;
use crate::tokenizer::Tokenizer;

/// `BAZA` din `scurgeri_examen.py`.
pub const BAZA: u64 = 1_000_003;
/// Lungimea ferestrei folosită de `hrana_fineweb_rest.py` (`LUNGIME`).
pub const FEREASTRA: usize = 50;
/// `minim` al sursei `wikipedia_ro`.
pub const MINIM: usize = 300;

/// `amprente(coduri(text), lungime)`: amprenta fiecărei ferestre de `lungime` litere, în ordine (gol dacă textul e mai scurt).
pub fn ferestre(text: &str, lungime: usize) -> Vec<u64> {
    let x: Vec<u64> = text.chars().map(|c| c as u64 + 1).collect();
    if lungime == 0 || x.len() < lungime {
        return Vec::new();
    }
    let mut sus = 1u64; // BAZA^(lungime-1)
    for _ in 1..lungime {
        sus = sus.wrapping_mul(BAZA);
    }
    let mut h = 0u64;
    for &c in &x[..lungime] {
        h = h.wrapping_mul(BAZA).wrapping_add(c);
    }
    let mut r = Vec::with_capacity(x.len() - lungime + 1);
    r.push(h);
    for i in 0..x.len() - lungime {
        h = h.wrapping_sub(x[i].wrapping_mul(sus)).wrapping_mul(BAZA).wrapping_add(x[i + lungime]);
        r.push(h);
    }
    r
}

/// `texte_validare(cale, None)` din `scurgeri_examen.py`: textele unui fișier curățat, despărțite de `<|endoftext|>`,
/// fiecare cu `strip("\n")`, fără cele goale după `strip()`.
pub fn texte_din_fisier(text: &str) -> Vec<&str> {
    text.split(SEPARATOR).filter(|t| !strip(t).is_empty()).map(|t| t.trim_matches('\n')).collect()
}

/// Toate șirurile dintr-un JSON (`siruri_din_json` din `hrana_fineweb_rest.py`), fără cele goale după `strip()`.
pub fn siruri_din_json<'a>(v: &'a Json, out: &mut Vec<&'a str>) {
    match v {
        Json::Text(t) => {
            if !strip(t).is_empty() {
                out.push(t)
            }
        }
        Json::Obiect(kv) => kv.iter().for_each(|(_, x)| siruri_din_json(x, out)),
        Json::Lista(xs) => xs.iter().for_each(|x| siruri_din_json(x, out)),
        _ => {}
    }
}

/// Mulțimea ferestrelor de ferit (sortată, fără repetări).
#[derive(Clone, Debug, Default)]
pub struct Ferit {
    pub lungime: usize,
    h: Vec<u64>,
    gata: bool,
    pub texte: u64,
}

impl Ferit {
    pub fn nou(lungime: usize) -> Self {
        Ferit { lungime, h: Vec::new(), gata: true, texte: 0 }
    }
    pub fn adauga(&mut self, text: &str) {
        self.h.extend(ferestre(text, self.lungime));
        self.texte += 1;
        self.gata = false;
    }
    fn pregateste(&mut self) {
        if !self.gata {
            self.h.sort_unstable();
            self.h.dedup();
            self.gata = true;
        }
    }
    /// Câte ferestre diferite are.
    pub fn ferestre(&mut self) -> usize {
        self.pregateste();
        self.h.len()
    }
    /// Are textul o fereastră comună cu textele de ferit?
    pub fn atinge(&mut self, text: &str) -> bool {
        self.pregateste();
        !self.h.is_empty() && ferestre(text, self.lungime).iter().any(|x| self.h.binary_search(x).is_ok())
    }
}

/// Copia W2: id-urile și titlurile (din `id_titlu.tsv`: „id⇥titlu” pe rând) și amprentele textelor curățate.
#[derive(Clone, Debug, Default)]
pub struct CopieW2 {
    pub ids: BTreeSet<String>,
    pub titluri: BTreeSet<String>,
    pub amprente: BTreeSet<[u8; 8]>,
    pub randuri: u64,
}

impl CopieW2 {
    /// Rândurile „id⇥titlu” (despărțite de `\n`; rândurile goale se sar; un `\r` de la capăt se scoate).
    pub fn adauga_id_titlu(&mut self, tsv: &str) -> Result<(), String> {
        for r in tsv.split('\n') {
            let r = r.strip_suffix('\r').unwrap_or(r);
            if r.is_empty() {
                continue;
            }
            let (id, t) = r.split_once('\t').ok_or_else(|| format!("rând fără tab în id_titlu: {}", r))?;
            self.ids.insert(String::from(id));
            self.titluri.insert(String::from(t));
            self.randuri += 1;
        }
        Ok(())
    }
    /// Amprentele textelor dintr-un fișier curățat al W2 (`antrenare.txt` / `validare.txt` din `wikipedia_ro`).
    /// Întoarce câte texte a citit.
    pub fn adauga_curat(&mut self, text: &str) -> u64 {
        let mut n = 0;
        for t in texte_din_fisier(text) {
            self.amprente.insert(amprenta(t));
            n += 1;
        }
        n
    }
}

/// Ce s-a întâmplat cu un articol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Soarta {
    InW2DupaId,
    TitluInW2,
    Deoparte,
    PreaScurt,
    Stricat,
    LaFelCaInW2,
    Duplicat,
    AtingeFerit,
    Antrenare(Vec<u8>),
    Validare(Vec<u8>),
}

/// Numărătorile din manifest, în ordinea lui.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numaratori {
    pub citite: u64,
    pub in_w2_dupa_id: u64,
    pub titlu_in_w2: u64,
    pub deoparte: u64,
    pub prea_scurte: u64,
    pub stricate: u64,
    pub la_fel_ca_in_w2: u64,
    pub duplicate: u64,
    pub atinge_textele_de_ferit: u64,
    pub sedile_inlocuite: u64,
    pub texte_antrenare: u64,
    pub texte_validare: u64,
    pub octeti_antrenare: u64,
    pub octeti_validare: u64,
    pub simboluri_antrenare: u64,
    pub simboluri_validare: u64,
}

/// Bucata în lucru: articolele se dau pe rând, în ordinea arhivei.
pub struct BucataNoua<'a> {
    pub w2: &'a CopieW2,
    pub deoparte: &'a BTreeSet<String>,
    pub ferit: &'a mut Ferit,
    pub tok: Option<&'a Tokenizer>,
    pub n: Numaratori,
    vazute: BTreeSet<[u8; 8]>,
    /// Primele 10 titluri scrise (antrenare sau validare).
    pub primele_titluri: Vec<String>,
}

impl<'a> BucataNoua<'a> {
    pub fn noua(w2: &'a CopieW2, deoparte: &'a BTreeSet<String>, ferit: &'a mut Ferit, tok: Option<&'a Tokenizer>) -> Self {
        BucataNoua { w2, deoparte, ferit, tok, n: Numaratori::default(), vazute: BTreeSet::new(), primele_titluri: Vec::new() }
    }

    /// Un articol (id și titlu ca în arhivă, textul deja desfăcut din wikitext).
    pub fn adauga(&mut self, id: &str, titlu: &str, text: &str) -> Soarta {
        self.n.citite += 1;
        if self.w2.ids.contains(id) {
            self.n.in_w2_dupa_id += 1;
            return Soarta::InW2DupaId;
        }
        if self.w2.titluri.contains(titlu) {
            self.n.titlu_in_w2 += 1;
            return Soarta::TitluInW2;
        }
        if self.deoparte.contains(titlu) {
            self.n.deoparte += 1;
            return Soarta::Deoparte;
        }
        // `texte_parquet` cu o singură coloană: `strip()`; apoi `normalizeaza`, ca la `wikipedia_ro`
        let (t, sedile) = normalizeaza(strip(text));
        if t.chars().count() < MINIM {
            self.n.prea_scurte += 1;
            return Soarta::PreaScurt;
        }
        if e_stricat(&t, Fel::Proza) {
            self.n.stricate += 1;
            return Soarta::Stricat;
        }
        let cheie = amprenta(&t);
        if self.w2.amprente.contains(&cheie) {
            self.n.la_fel_ca_in_w2 += 1;
            return Soarta::LaFelCaInW2;
        }
        if !self.vazute.insert(cheie) {
            self.n.duplicate += 1;
            return Soarta::Duplicat;
        }
        if self.ferit.atinge(&t) {
            self.n.atinge_textele_de_ferit += 1;
            return Soarta::AtingeFerit;
        }
        self.n.sedile_inlocuite += sedile;
        let mut o = Vec::with_capacity(t.len() + SEPARATOR.len() + 2);
        o.extend_from_slice(t.as_bytes());
        o.push(b'\n');
        o.extend_from_slice(SEPARATOR.as_bytes());
        o.push(b'\n');
        let simb = match self.tok {
            Some(tok) => tok.codifica(core::str::from_utf8(&o).unwrap_or("")).len() as u64,
            None => 0,
        };
        if self.primele_titluri.len() < 10 {
            self.primele_titluri.push(String::from(titlu));
        }
        if u32::from_be_bytes([cheie[0], cheie[1], cheie[2], cheie[3]]) % 100 == 0 {
            self.n.texte_validare += 1;
            self.n.octeti_validare += o.len() as u64;
            self.n.simboluri_validare += simb;
            Soarta::Validare(o)
        } else {
            self.n.texte_antrenare += 1;
            self.n.octeti_antrenare += o.len() as u64;
            self.n.simboluri_antrenare += simb;
            Soarta::Antrenare(o)
        }
    }
}

/// Un fișier de intrare, pentru manifest: numele, SHA-256 și câte rânduri / texte are.
#[derive(Clone, Debug)]
pub struct Intrare {
    pub nume: String,
    pub sha256: String,
    pub cate: u64,
}

fn intrari(v: &[Intrare], cheie: &str) -> Json {
    Json::Lista(
        v.iter()
            .map(|x| {
                Json::obiect(vec![("nume", Json::text(&x.nume)), ("sha256", Json::text(&x.sha256)), (cheie, Json::Int(x.cate as i64))])
            })
            .collect(),
    )
}

/// Ce mai intră în manifest, în afară de numărători.
pub struct DateManifest<'a> {
    /// Numele arhivei din care s-au desfăcut articolele (de ex. `rowiki-20261201-pages-articles.xml.bz2`) și suma ei.
    pub sursa: &'a str,
    pub sha256_sursa: &'a str,
    /// Cum a fost desfăcut wikitext-ul (numele uneltei / versiunea; textul îl scrie cine o rulează).
    pub desfacere: &'a str,
    pub articole: Intrare,
    pub w2_id_titlu: Vec<Intrare>,
    pub w2_curat: Vec<Intrare>,
    pub deoparte: Vec<Intrare>,
    pub ferit: Vec<Intrare>,
    pub ferestre_de_ferit: u64,
    pub sha256_antrenare: &'a str,
    pub sha256_validare: &'a str,
}

/// `manifest.json`, scris ca `json.dumps(m, ensure_ascii=False, indent=1)` (fără rând nou la sfârșit).
pub fn manifest(b: &BucataNoua, d: &DateManifest) -> String {
    let n = &b.n;
    let i = |x: u64| Json::Int(x as i64);
    let m = Json::obiect(vec![
        ("format", Json::text("wiki_nou")),
        ("versiune", i(1)),
        ("sursa", Json::text(d.sursa)),
        ("sha256_sursa", Json::text(d.sha256_sursa)),
        ("desfacere", Json::text(d.desfacere)),
        ("licenta", Json::text("CC BY-SA 4.0 + GFDL (textul contribuitorilor Wikipedia în română)")),
        ("citite", i(n.citite)),
        ("in_w2_dupa_id", i(n.in_w2_dupa_id)),
        ("titlu_in_w2", i(n.titlu_in_w2)),
        ("deoparte", i(n.deoparte)),
        ("prea_scurte", i(n.prea_scurte)),
        ("stricate", i(n.stricate)),
        ("la_fel_ca_in_w2", i(n.la_fel_ca_in_w2)),
        ("duplicate", i(n.duplicate)),
        ("atinge_textele_de_ferit", i(n.atinge_textele_de_ferit)),
        ("sedile_inlocuite", i(n.sedile_inlocuite)),
        ("texte_antrenare", i(n.texte_antrenare)),
        ("texte_validare", i(n.texte_validare)),
        ("octeti_antrenare", i(n.octeti_antrenare)),
        ("octeti_validare", i(n.octeti_validare)),
        ("simboluri_antrenare", i(n.simboluri_antrenare)),
        ("simboluri_validare", i(n.simboluri_validare)),
        ("minim_caractere", i(MINIM as u64)),
        ("fereastra_de_ferit", i(b.ferit.lungime as u64)),
        ("ferestre_de_ferit", i(d.ferestre_de_ferit)),
        ("intrari", Json::obiect(vec![
            ("articole", intrari(core::slice::from_ref(&d.articole), "articole")),
            ("w2_id_titlu", intrari(&d.w2_id_titlu, "randuri")),
            ("w2_curat", intrari(&d.w2_curat, "texte")),
            ("deoparte", intrari(&d.deoparte, "titluri")),
            ("ferit", intrari(&d.ferit, "texte")),
        ])),
        ("primele_titluri", Json::Lista(b.primele_titluri.iter().map(|t| Json::text(t)).collect())),
        ("sha256_antrenare", Json::text(d.sha256_antrenare)),
        ("sha256_validare", Json::text(d.sha256_validare)),
    ]);
    crate::pyjson::scrie(&m)
}

/// Titlurile ținute deoparte dintr-un fișier cu câte un titlu pe rând (rândurile goale se sar, `\r` de la capăt scos).
pub fn titluri_pe_randuri(text: &str) -> BTreeSet<String> {
    text.split('\n').map(|r| r.strip_suffix('\r').unwrap_or(r)).filter(|r| !r.is_empty()).map(String::from).collect()
}
