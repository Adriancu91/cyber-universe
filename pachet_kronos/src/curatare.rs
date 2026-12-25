//! Curățarea textului brut → text curat, ca `unelte/curata_date_ws.py` (Kronos), pentru sursele de proză și cod simplu
//! (`wikipedia_ro`, `wikisource_ro`, `fineweb2_ro`, `fabule_ro`, `cod_instruct`). Descrierea regulilor, cu rândurile din
//! unealtă: `../LANT-DATE.md` §3. Citirea fișierelor brute (parquet, zip) nu e aici: crate-ul primește textele pe rând,
//! în ordinea în care le dă unealta (vezi [`din_coloane`]).
//!
//! Ce iese e exact ce scrie unealta: `antrenare.txt` și `validare.txt` (fiecare text urmat de `\n<|endoftext|>\n`) și
//! numărătorile din `info.json` ([`Curatare::info_json`]; ora `curatat` o dă cine cheamă).

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::blake2b::blake2b_8;
use crate::json::Json;
use crate::text_py::{cuvinte, e_litera, e_spatiu, mici, nfc, strip};
use crate::unicode_clase::ALNUM;

pub const SEPARATOR: &str = "<|endoftext|>";

/// Felul sursei (`SURSE[...]["fel"]` din unealtă).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fel {
    /// proză: se verifică și câte litere are
    Proza,
    /// cod din perechi sarcină–cod (`cod_instruct`): fără verificarea literelor
    Cod,
    /// perechi engleză–română OPUS (`texte_perechi`): fără verificarea literelor
    Perechi,
    /// fișiere de cod din The Stack (`fisiere_cod`): alt drum de curățare, cu atribuiri
    CodFisiere,
}

impl Fel {
    fn nume(self) -> &'static str {
        match self {
            Fel::Proza => "proza",
            Fel::Cod => "cod",
            Fel::Perechi => "perechi",
            Fel::CodFisiere => "cod_fisiere",
        }
    }
}

/// O sursă din tabelul `SURSE` al unealtei.
#[derive(Clone, Debug)]
pub struct Sursa {
    pub nume: &'static str,
    pub fel: Fel,
    /// `minim`: textele mai scurte (în caractere) se aruncă
    pub minim: usize,
    /// `limita_gb`: după ce antrenare + validare ajung la `limita_gb × 1e9` octeți, curățarea se oprește
    pub limita_gb: Option<f64>,
    /// coloanele din parquet, unite cu `\n\n` (vezi [`din_coloane`])
    pub coloane: &'static [&'static str],
}

/// Sursele de proză și cod simplu, cu valorile din `SURSE` (`unelte/curata_date_ws.py`, rândurile 63–74).
pub const SURSE: [Sursa; 8] = [
    Sursa { nume: "wikipedia_ro", fel: Fel::Proza, minim: 300, limita_gb: None, coloane: &["text"] },
    Sursa { nume: "wikisource_ro", fel: Fel::Proza, minim: 200, limita_gb: None, coloane: &["text"] },
    Sursa { nume: "fineweb2_ro", fel: Fel::Proza, minim: 300, limita_gb: Some(3.0), coloane: &["text"] },
    Sursa { nume: "fabule_ro", fel: Fel::Proza, minim: 200, limita_gb: None, coloane: &["fable"] },
    Sursa { nume: "cod_instruct", fel: Fel::Cod, minim: 80, limita_gb: None, coloane: &["instruction", "response"] },
    // runda a patra: restul tabelului
    Sursa { nume: "cod_stack", fel: Fel::CodFisiere, minim: COD_MINIM, limita_gb: Some(0.68), coloane: &[] },
    Sursa { nume: "tatoeba_en_ro", fel: Fel::Perechi, minim: 3, limita_gb: None, coloane: &[] },
    Sursa { nume: "europarl_en_ro", fel: Fel::Perechi, minim: 15, limita_gb: None, coloane: &[] },
];

pub fn sursa(nume: &str) -> Option<&'static Sursa> {
    SURSE.iter().find(|s| s.nume == nume)
}

/// Textul unui rând din parquet: valorile coloanelor, fiecare cu `strip()`, unite cu `\n\n` (`texte_parquet`).
/// Unealta sare rândurile în care o valoare nu e text (`None`); asta o face cine citește fișierul.
pub fn din_coloane(valori: &[&str]) -> String {
    let mut out = String::new();
    for (i, v) in valori.iter().enumerate() {
        if i > 0 {
            out.push_str("\n\n");
        }
        out.push_str(strip(v));
    }
    out
}

fn e_control(c: char) -> bool {
    // CONTROL = [\x00-\x08\x0b\x0c\x0e-\x1f\x7f\u200b\ufeff]
    matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}' | '\u{200b}' | '\u{feff}')
}

/// `SPATII_LA_CAPAT.sub("\n", ...)` apoi `RANDURI_GOALE.sub("\n\n", ...)`, apoi `strip()`.
fn randuri(text: &str) -> String {
    let mut a = String::with_capacity(text.len());
    let mut asteapta = String::new(); // spații / tab-uri care încă nu știm dacă sunt înaintea unui „\n”
    for c in text.chars() {
        match c {
            ' ' | '\t' => asteapta.push(c),
            '\n' => {
                asteapta.clear();
                a.push('\n');
            }
            _ => {
                a.push_str(&asteapta);
                asteapta.clear();
                a.push(c);
            }
        }
    }
    a.push_str(&asteapta);
    let mut b = String::with_capacity(a.len());
    let mut n = 0usize;
    for c in a.chars() {
        if c == '\n' {
            n += 1;
            continue;
        }
        for _ in 0..(if n >= 3 { 2 } else { n }) {
            b.push('\n');
        }
        n = 0;
        b.push(c);
    }
    for _ in 0..(if n >= 3 { 2 } else { n }) {
        b.push('\n');
    }
    String::from(strip(&b))
}

/// `normalizeaza(text)`: (textul curățat, câte litere cu sedilă s-au înlocuit).
pub fn normalizeaza(text: &str) -> (String, u64) {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let t = nfc(&t);
    let mut sedile = 0u64;
    let mut u = String::with_capacity(t.len());
    for c in t.chars() {
        let c = match c {
            'ş' => { sedile += 1; 'ș' }
            'ţ' => { sedile += 1; 'ț' }
            'Ş' => { sedile += 1; 'Ș' }
            'Ţ' => { sedile += 1; 'Ț' }
            _ => c,
        };
        if !e_control(c) {
            u.push(c);
        }
    }
    let u = u.replace(SEPARATOR, "");
    (randuri(&u), sedile)
}

/// Curățarea unui fișier de cod (`curata`, ramura cu atribuire): ca [`normalizeaza`], dar fără înlocuirea sedilelor.
pub fn normalizeaza_cod(text: &str) -> String {
    let t = nfc(&text.replace("\r\n", "\n").replace('\r', "\n"));
    let u: String = t.chars().filter(|c| !e_control(*c)).collect();
    randuri(&u.replace(SEPARATOR, ""))
}

/// Câte potriviri are `STRICATE` (urmele unei codificări greșite), fără suprapuneri, de la stânga la dreapta.
pub fn stricate(v: &[char]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < v.len() {
        let urm = v.get(i + 1).copied();
        let lung = match (v[i], urm) {
            ('Ã', Some(b)) if ('\u{80}'..='\u{bf}').contains(&b) => 2,
            ('Ä', Some('ƒ' | '‚')) => 2,
            ('È', Some('™' | '›' | '˜' | 'š')) => 2,
            ('Å', Some('£' | 'Ÿ' | 'ž' | 'ş')) => 2,
            ('â', Some('€')) => match v.get(i + 2) {
                Some('œ' | 'ž' | 'š' | '™' | '˜' | '¦' | '”') => 3,
                _ => 0,
            },
            _ => 0,
        };
        if lung > 0 {
            n += 1;
            i += lung;
        } else {
            i += 1;
        }
    }
    n
}

/// `e_stricat(text, fel)`.
pub fn e_stricat(text: &str, fel: Fel) -> bool {
    let v: Vec<char> = text.chars().collect();
    if v.contains(&'\u{fffd}') || stricate(&v) * 500 > v.len() {
        return true;
    }
    if fel == Fel::Proza {
        let m = v.len().min(5000);
        let litere = v[..m].iter().filter(|&&c| e_litera(c) || e_spatiu(c)).count();
        // litere < 0.75 * m, exact (0,75 × m e exact în virgulă mobilă)
        return litere * 4 < 3 * m;
    }
    false
}

/// `amprenta(text)`: BLAKE2b de 8 octeți peste `" ".join(text.lower().split())`.
pub fn amprenta(text: &str) -> [u8; 8] {
    let m = mici(text);
    let mut s = String::with_capacity(m.len());
    for (i, w) in cuvinte(&m).enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(w);
    }
    blake2b_8(s.as_bytes())
}

/// Ce s-a întâmplat cu un text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rezultat {
    PreaScurt,
    Stricat,
    Duplicat,
    /// octeții de adăugat la `antrenare.txt`
    Antrenare(Vec<u8>),
    /// octeții de adăugat la `validare.txt`
    Validare(Vec<u8>),
}

/// Numărătorile din `info.json`, în ordinea unealtei.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numaratori {
    pub citite: u64,
    pub prea_scurte: u64,
    pub stricate: u64,
    pub duplicate: u64,
    pub sedile_inlocuite: u64,
    pub texte_antrenare: u64,
    pub texte_validare: u64,
    pub octeti_antrenare: u64,
    pub octeti_validare: u64,
}

/// O curățare în curs, pentru o sursă: textele se dau pe rând, în ordinea unealtei.
pub struct Curatare {
    pub sursa: Sursa,
    pub n: Numaratori,
    vazute: BTreeSet<[u8; 8]>,
    oprita: bool,
    /// The Stack: `aruncate["citite"]` (toate fișierele văzute; `None` până la primul)
    cod_citite: Option<u64>,
    /// The Stack: motivele de aruncare, în ordinea primei apariții
    cod_aruncate: Vec<(&'static str, u64)>,
}

impl Curatare {
    pub fn noua(sursa: &Sursa) -> Self {
        Curatare { sursa: sursa.clone(), n: Numaratori::default(), vazute: BTreeSet::new(), oprita: false, cod_citite: None,
            cod_aruncate: Vec::new() }
    }

    /// Adevărat după ce s-a atins `limita_gb`: unealta se oprește (`break`) și nu mai citește alt text.
    pub fn oprita(&self) -> bool {
        self.oprita
    }

    /// Un text brut (ca din [`din_coloane`]). După oprire nu mai primește nimic (`None`).
    pub fn adauga(&mut self, brut: &str) -> Option<Rezultat> {
        if self.oprita {
            return None;
        }
        self.n.citite += 1;
        let (text, sedile) = normalizeaza(brut);
        self.accepta(text, sedile)
    }

    /// Restul buclei din `curata`, după normalizare: prea scurt, stricat, duplicat, validare / antrenare, limita.
    fn accepta(&mut self, text: String, sedile: u64) -> Option<Rezultat> {
        if text.chars().count() < self.sursa.minim {
            self.n.prea_scurte += 1;
            return Some(Rezultat::PreaScurt);
        }
        if e_stricat(&text, self.sursa.fel) {
            self.n.stricate += 1;
            return Some(Rezultat::Stricat);
        }
        let cheie = amprenta(&text);
        if !self.vazute.insert(cheie) {
            self.n.duplicate += 1;
            return Some(Rezultat::Duplicat);
        }
        self.n.sedile_inlocuite += sedile;
        let validare = u32::from_be_bytes([cheie[0], cheie[1], cheie[2], cheie[3]]) % 100 == 0;
        let mut octeti = Vec::with_capacity(text.len() + SEPARATOR.len() + 2);
        octeti.extend_from_slice(text.as_bytes());
        octeti.push(b'\n');
        octeti.extend_from_slice(SEPARATOR.as_bytes());
        octeti.push(b'\n');
        let lung = octeti.len() as u64;
        let r = if validare {
            self.n.texte_validare += 1;
            self.n.octeti_validare += lung;
            Rezultat::Validare(octeti)
        } else {
            self.n.texte_antrenare += 1;
            self.n.octeti_antrenare += lung;
            Rezultat::Antrenare(octeti)
        };
        let limita = self.sursa.limita_gb.unwrap_or(0.0) * 1e9;
        if limita != 0.0 && (self.n.octeti_antrenare + self.n.octeti_validare) as f64 >= limita {
            self.oprita = true;
        }
        Some(r)
    }

    /// `info.json` (`json.dumps(info, ensure_ascii=False, indent=1)`, fără rând nou la sfârșit), cu ora `curatat`
    /// (`datetime.now().isoformat(timespec="seconds")`) și sumele celor două fișiere date de cine cheamă.
    pub fn info_json(&self, curatat: &str, sha256_antrenare: &str, sha256_validare: &str) -> String {
        let n = &self.n;
        let i = |x: u64| Json::Int(x as i64);
        let e_cod = self.sursa.fel == Fel::CodFisiere;
        // The Stack: `n["citite"] = aruncate_cod.pop("citite", n["citite"])`, apoi `n["aruncate_cod"]` la coada lui `n`
        let citite = if e_cod { self.cod_citite.unwrap_or(n.citite) } else { n.citite };
        let mut v = Json::obiect(alloc::vec![
            ("sursa", Json::text(self.sursa.nume)),
            ("fel", Json::text(self.sursa.fel.nume())),
            ("curatat", Json::text(curatat)),
            ("citite", i(citite)),
            ("prea_scurte", i(n.prea_scurte)),
            ("stricate", i(n.stricate)),
            ("duplicate", i(n.duplicate)),
            ("sedile_inlocuite", i(n.sedile_inlocuite)),
            ("texte_antrenare", i(n.texte_antrenare)),
            ("texte_validare", i(n.texte_validare)),
            ("octeti_antrenare", i(n.octeti_antrenare)),
            ("octeti_validare", i(n.octeti_validare)),
        ]);
        if e_cod {
            v.pune("aruncate_cod", Json::Obiect(self.cod_aruncate.iter().map(|(k, x)| (String::from(*k), i(*x))).collect()));
        }
        v.pune("minim_caractere", i(self.sursa.minim as u64));
        v.pune("limita_gb", match self.sursa.limita_gb { Some(x) => Json::Real(x), None => Json::Nul });
        v.pune("sha256_antrenare", Json::text(sha256_antrenare));
        v.pune("sha256_validare", Json::text(sha256_validare));
        crate::pyjson::scrie(&v)
    }
}

/// Toată curățarea unei surse, în memorie: (`antrenare.txt`, `validare.txt`, numărătorile).
pub fn curata(sursa: &Sursa, texte: &[&str]) -> (Vec<u8>, Vec<u8>, Numaratori) {
    let mut c = Curatare::noua(sursa);
    let (mut a, mut v) = (Vec::new(), Vec::new());
    for t in texte {
        match c.adauga(t) {
            None => break,
            Some(Rezultat::Antrenare(o)) => a.extend_from_slice(&o),
            Some(Rezultat::Validare(o)) => v.extend_from_slice(&o),
            Some(_) => {}
        }
        if c.oprita() {
            break;
        }
    }
    (a, v, c.n)
}

// --- runda a patra: perechile OPUS și fișierele de cod din The Stack -------------------------------------------

/// Licențele permisive acceptate pentru cod (`LICENTE_PERMISIVE`).
pub const LICENTE_PERMISIVE: [&str; 11] = ["MIT", "Apache-2.0", "BSD-3-Clause", "BSD-2-Clause", "ISC", "Unlicense",
    "CC0-1.0", "0BSD", "Zlib", "BSD-3-Clause-Clear", "MIT-0"];
pub const COD_MINIM: usize = 200;
pub const COD_MAXIM: usize = 100_000;
pub const RAND_MAXIM: usize = 1000;
pub const RAND_MEDIU_MAXIM: usize = 100;

fn e_alnum(c: char) -> bool {
    let c = c as u32;
    let (mut lo, mut hi) = (0usize, ALNUM.len());
    while lo < hi {
        let m = (lo + hi) / 2;
        if ALNUM[m].1 < c {
            lo = m + 1;
        } else {
            hi = m;
        }
    }
    lo < ALNUM.len() && ALNUM[lo].0 <= c
}

/// `bytes.decode("utf-8", "replace")`: un „�” pentru fiecare subparte maximală greșită (regula Unicode).
pub fn utf8_inlocuit(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// O pereche OPUS din două rânduri (cu sfârșitul de rând, ca la citirea unui fișier binar): `EN: …\nRO: …`, sau `None`
/// dacă una e goală sau raportul lungimilor (în caractere) nu e strict între 0,3 și 3,3.
pub fn pereche(rand_en: &[u8], rand_ro: &[u8]) -> Option<String> {
    let (a, b) = (utf8_inlocuit(rand_en), utf8_inlocuit(rand_ro));
    let (a, b) = (strip(&a), strip(&b));
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let r = a.chars().count() as f64 / b.chars().count() as f64;
    if 0.3 < r && r < 3.3 { Some(format!("EN: {}\nRO: {}", a, b)) } else { None }
}

/// Rândurile unui fișier citit binar (`for rand in f`): tăiate după fiecare `\n`, păstrându-l.
pub fn randuri_binare(b: &[u8]) -> Vec<&[u8]> {
    let mut v = Vec::new();
    let mut start = 0;
    for (i, &x) in b.iter().enumerate() {
        if x == b'\n' {
            v.push(&b[start..=i]);
            start = i + 1;
        }
    }
    if start < b.len() {
        v.push(&b[start..]);
    }
    v
}

/// `texte_perechi` pentru o arhivă: perechile din fișierele `.en` și `.ro` (cât ține cel mai scurt, ca `zip`).
pub fn perechi(en: &[u8], ro: &[u8]) -> Vec<String> {
    randuri_binare(en).into_iter().zip(randuri_binare(ro)).filter_map(|(a, b)| pereche(a, b)).collect()
}

/// `GENERAT.search(...)` cu `re.IGNORECASE`: litera din tipar (mică, ASCII) față de una din text. Măsurat în Python
/// 3.12: pentru literele acestui tipar se potrivesc doar mica și mare ASCII, iar la „i” și „İ”, „ı”.
fn la_fel(tipar: char, c: char) -> bool {
    c == tipar || c.to_ascii_lowercase() == tipar && c.is_ascii() || (tipar == 'i' && (c == '\u{130}' || c == '\u{131}'))
}

fn potrivire_la(v: &[char], i: usize, tipar: &str) -> bool {
    let t: Vec<char> = tipar.chars().collect();
    i + t.len() <= v.len() && t.iter().enumerate().all(|(k, &p)| la_fel(p, v[i + k]))
}

/// `GENERAT`: auto-?generated | automatically generated | generated by | do not edit | @generated | autogenerated.
pub fn e_generat(text: &str) -> bool {
    let v: Vec<char> = text.chars().collect();
    (0..v.len()).any(|i| {
        potrivire_la(&v, i, "auto-generated") || potrivire_la(&v, i, "autogenerated")
            || potrivire_la(&v, i, "automatically generated") || potrivire_la(&v, i, "generated by")
            || potrivire_la(&v, i, "do not edit") || potrivire_la(&v, i, "@generated")
    })
}

/// `de_ce_nu_cod(continut, licente)`: motivul pentru care un fișier de cod se aruncă, sau `None`.
pub fn de_ce_nu_cod(continut: &str, licente: &[String]) -> Option<&'static str> {
    if licente.is_empty() || licente.iter().any(|l| !LICENTE_PERMISIVE.contains(&l.as_str())) {
        return Some("fara_licenta_permisiva");
    }
    let marime = continut.len(); // UTF-8 (un text Rust nu are surogate singure, deci `errors="replace"` nu schimbă nimic)
    if marime < COD_MINIM || marime > COD_MAXIM {
        return Some("marime_nepotrivita");
    }
    let randuri: Vec<&str> = continut.split('\n').collect();
    let mai_lung = randuri.iter().map(|x| x.chars().count()).max().unwrap_or(0);
    if mai_lung > RAND_MAXIM || marime > RAND_MEDIU_MAXIM * randuri.len() {
        return Some("randuri_prea_lungi");
    }
    if e_generat(&randuri[..randuri.len().min(8)].join("\n")) {
        return Some("generat_automat");
    }
    let m = continut.chars().count().min(5000);
    let alnum = continut.chars().take(5000).filter(|c| e_alnum(*c)).count();
    if alnum * 4 < m {
        return Some("prea_putine_litere");
    }
    None
}

/// Un rând din The Stack, cum îl dă `fisiere_cod` lui `unul` (`content`, licențele, depozitul, calea, `hexsha`).
#[derive(Clone, Debug)]
pub struct FisierCod {
    /// `None` = valoarea nu e text (se numără la `citite` și se sare, fără motiv)
    pub continut: Option<String>,
    pub licente: Vec<String>,
    pub depozit: Json,
    pub cale: Json,
    pub amprenta: Json,
    /// `cod_stack_smol` sau `cod_stack_dedup`
    pub sursa: String,
}

impl Curatare {
    /// Un fișier de cod din The Stack (doar pentru `Fel::CodFisiere`): (ce s-a întâmplat, rândul de atribuire de scris
    /// în `cod_stack_atribuiri.jsonl` dacă fișierul a intrat). `None` după oprire (unealta nu mai citește).
    pub fn adauga_fisier_cod(&mut self, f: &FisierCod) -> Option<(Option<Rezultat>, Option<String>)> {
        if self.oprita {
            return None;
        }
        *self.cod_citite.get_or_insert(0) += 1;
        let continut = match &f.continut {
            None => return Some((None, None)),
            Some(c) => c,
        };
        if let Some(motiv) = de_ce_nu_cod(continut, &f.licente) {
            match self.cod_aruncate.iter_mut().find(|(k, _)| *k == motiv) {
                Some(p) => p.1 += 1,
                None => self.cod_aruncate.push((motiv, 1)),
            }
            return Some((None, None));
        }
        self.n.citite += 1;
        let text = normalizeaza_cod(continut);
        let r = self.accepta(text, 0);
        let care = match &r {
            Some(Rezultat::Antrenare(_)) => "antrenare",
            Some(Rezultat::Validare(_)) => "validare",
            _ => return Some((r, None)),
        };
        let atribuire = Json::obiect(alloc::vec![
            ("sursa", Json::text(&f.sursa)),
            ("depozit", f.depozit.clone()),
            ("cale", f.cale.clone()),
            ("licente", Json::Lista(f.licente.iter().map(|l| Json::text(l)).collect())),
            ("amprenta", f.amprenta.clone()),
            ("in", Json::text(care)),
        ]);
        let mut rand = crate::pyjson::scrie_pe_rand(&atribuire);
        rand.push('\n');
        Some((r, Some(rand)))
    }
}

/// Curățarea întreagă a surselor de cod din The Stack, în memorie: (`antrenare.txt`, `validare.txt`,
/// `cod_stack_atribuiri.jsonl`, curățarea, pentru `info_json`).
pub fn curata_cod(sursa: &Sursa, fisiere: &[FisierCod]) -> (Vec<u8>, Vec<u8>, Vec<u8>, Curatare) {
    let mut c = Curatare::noua(sursa);
    let (mut a, mut v, mut atr) = (Vec::new(), Vec::new(), Vec::new());
    for f in fisiere {
        match c.adauga_fisier_cod(f) {
            None => break,
            Some((r, rand)) => {
                if let Some(rand) = rand {
                    atr.extend_from_slice(rand.as_bytes());
                }
                match r {
                    Some(Rezultat::Antrenare(o)) => a.extend_from_slice(&o),
                    Some(Rezultat::Validare(o)) => v.extend_from_slice(&o),
                    _ => {}
                }
            }
        }
        if c.oprita() {
            break;
        }
    }
    (a, v, atr, c)
}

