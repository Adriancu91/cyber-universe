//! `noapte`: e bun dosarul unui pachet de pus pe stick pentru o noapte? (runda a treisprezecea, FORMAT.md §34;
//! programul `verifica_noapte`). Doar citire. Ce verifică, în ordine (fiecare refuz e un rând limpede):
//! 1. **Fișierele și sumele:** `SHA256SUMS` (rândurile ca la `sha256sum`: 64 hex + două spații sau „ *” + numele, nume
//!    simple, fără repetări) acoperă **toate** fișierele din dosar și nimic în plus; fiecare sumă = cea socotită; cele 5
//!    fișiere ale nopții sunt acolo (`FORMAT.md`, `ferestre.bin`, `reteta.json`, `start_f32.kgr`, `index.json`).
//! 2. **`index.json` ↔ `ferestre.bin`:** indexul se citește (versiunea 1, nu parțial, bucățile la rând și însumate =
//!    `simboluri_total`); `ferestre.bin` (KFE1) se citește; nicio fereastră în afara șirului (început ≥ 0 și
//!    început + context + K ≤ `simboluri_total`), grupele < G sau 255; intervalul începuturilor.
//! 3. **`reteta.json` față de FORMAT.md §5 / §12:** `comanda_windows` (ce citește OS-ul) = comanda făcută din `argumente`
//!    ([`crate::reteta::argv_din`]); `setari_model` = cea făcută din `argumente`; `faze` (bugetul = minute × 60, bucățile,
//!    K, lungimile ferestrelor); antetul KFE1 = rețeta (adunare, lot, context, K — `check_windows` al OS-ului);
//!    `ferestre` (fișierul, pașii, numărul, `pe_grupe` = numărate în `ferestre.bin`); `sha256` din rețetă = sumele
//!    fișierelor; `sir` (dacă e) = `index.json`. Așteptările date din afară (`minute`, forma) trebuie să se potrivească.
//! 4. **Startul:** KGR1, `kronos_gpt`, F32, cheile cerute de OS (`sursa`, `kronos.setari`, `kronos.vocabular`,
//!    `kronos.ordine`), forma (straturi, capete, lățime, context) = rețeta (iar rețeta = forma cerută), tensorii exact cei ai
//!    modelului (nume, forme, la rând, fără găuri) și **mărimea fișierului = antetul + 4 × parametrii** (12 × 768 și
//!    16 × 768: [`parametri_gpt`]); numere nefinite: 0.
//!
//! Fără `std`, fără dependențe: programul citește fișierele și socotește sumele, aici doar se judecă.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::bucati;
use crate::json::{self, Json};
use crate::kfe1::Ferestre;
use crate::kgr::{Kgr, F32};
use crate::pyjson::egal_python;
use crate::reteta;

/// Fișierele fără de care o noapte nu pornește (FORMAT.md §1 + `index.json` al șirului, ca la S225 / S230).
pub const FISIERE: [&str; 5] = ["FORMAT.md", "ferestre.bin", "reteta.json", "start_f32.kgr", "index.json"];

/// Un fișier din dosar, cu suma socotită de program.
#[derive(Clone, Debug)]
pub struct Fisier {
    pub nume: String,
    pub marime: u64,
    pub sha256: String,
}

/// Ce se cere din afară (de centru, pentru noaptea aceea).
#[derive(Clone, Debug, Default)]
pub struct Asteptari {
    /// Bugetul nopții, în minute (ex. 304).
    pub minute: Option<f64>,
    /// Forma startului (straturi, lățime), ex. (12, 768) sau (16, 768); fără ea: cea din rețetă.
    pub forma: Option<(u64, u64)>,
    /// Vocabularul startului (OS-ul pornește doar cu al plăcii, 16.384; [`VOCABULAR_PLACA`]); `None` = nu se cere.
    pub vocabular: Option<u64>,
    /// Suma hotărâtă a startului / a lui `ferestre.bin` (hex, întreagă sau primele ≥ 8 cifre), din `DECIZII.md`.
    pub start: Option<String>,
    pub ferestre: Option<String>,
    /// Pașii rândului de noapte (`--pasi-513`): lista trebuie să aibă cel puțin atâția.
    pub pasi: Option<u64>,
    /// Rețeta pe care o cere rândul nopții (P6-739): `None` / 1 = cu faza pe bucăți (`--faza-bucati`, rețeta 1, K 2–4);
    /// 0 = rândul fără bucăți (fără `--faza-bucati`, de obicei cu `--adunare-fara-acc`): rețeta 0, K 1 în rețetă și în antet.
    pub reteta: Option<i64>,
}

/// Vocabularul plăcii (tokenizerul W2): OS-ul îl cere startului la `--start-pachet` (`VERIFICA-NOAPTE.md` r. 24).
pub const VOCABULAR_PLACA: u64 = 16384;
/// Forma pe care o pornește din pachet OS-ul de azi (`cand-801k` și `main`, `train::M513`; `VERIFICA-NOAPTE.md` r. 23).
pub const FORMA_PLACA: (u64, u64) = (12, 768);

/// Ce citește OS-ul din `comanda_windows` (după `KronosArgs::from_command` din Cyber-GPU, `run_recipe.rs`, citit; scris de noi).
#[derive(Clone, Debug, PartialEq)]
pub struct ComandaOs {
    pub reteta: i64,
    pub minute: f64,
    pub k: i64,
    pub minute_bucati: f64,
    pub straturi: i64,
    pub capete: i64,
    pub n_emb: i64,
    pub context: i64,
    pub lot: i64,
    pub adunare: i64,
}

/// Comanda citită cu regulile OS-ului: cuvintele după `…laborator_date.py`, despărțite de spații; opțiunile cunoscute cu
/// valoare (ultima valoare câștigă), cele care nu schimbă bucla (`--iesire`, `--harta`, `--amestec`, `--samanta`,
/// `--dispozitiv`, `--memorie-max-gb` cu valoare; `--martori`, `--fara-r1`, `--fara-examene` fără), amestecul după ceas
/// (`--amestec-2`, `--minut-schimb`) refuzat, orice alt cuvânt refuzat; `--reteta` obligatoriu, 0 sau 1; rețeta 1 cere
/// K ≥ 2 și minute pe bucăți > 0; mărimile > 0, minutele ≥ 0. Implicitele sunt ale lui `laborator_date`.
pub fn comanda_os(text: &str) -> Result<ComandaOs, String> {
    let cuv: Vec<&str> = text.split_whitespace().collect();
    let de_la = cuv.iter().position(|w| w.ends_with("laborator_date.py")).map_or(0, |i| i + 1);
    let mut c = ComandaOs { reteta: -1, minute: 60.0, k: 4, minute_bucati: 40.0, straturi: 12, capete: 12, n_emb: 768, context: 512,
                            lot: 12, adunare: 8 };
    let mut it = cuv[de_la..].iter().copied();
    let intreg = |v: Option<&str>, o: &str| -> Result<i64, String> {
        let v = v.ok_or_else(|| format!("{} fără valoare", o))?;
        v.parse::<u64>().map(|x| x as i64).map_err(|_| format!("{} {}: nu e un număr întreg", o, v))
    };
    let numar = |v: Option<&str>, o: &str| -> Result<f64, String> {
        let v = v.ok_or_else(|| format!("{} fără valoare", o))?;
        v.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| format!("{} {}: nu e un număr", o, v))
    };
    while let Some(w) = it.next() {
        match w {
            "--reteta" => {
                c.reteta = intreg(it.next(), w)?;
                if c.reteta > 1 {
                    return Err(String::from("--reteta trebuie să fie 0 sau 1"));
                }
            }
            "--minute" => c.minute = numar(it.next(), w)?,
            "--k" => c.k = intreg(it.next(), w)?,
            "--minute-bucati" => c.minute_bucati = numar(it.next(), w)?,
            "--straturi" => c.straturi = intreg(it.next(), w)?,
            "--capete" => c.capete = intreg(it.next(), w)?,
            "--n-emb" => c.n_emb = intreg(it.next(), w)?,
            "--context" => c.context = intreg(it.next(), w)?,
            "--lot" => c.lot = intreg(it.next(), w)?,
            "--adunare" => c.adunare = intreg(it.next(), w)?,
            "--rata" | "--incalzire-minute" | "--racire-minute" | "--secunde-intre-randuri" => {
                numar(it.next(), w)?;
            }
            "--iesire" | "--harta" | "--amestec" | "--samanta" | "--dispozitiv" | "--memorie-max-gb" => {
                it.next().ok_or_else(|| format!("{} fără valoare", w))?;
            }
            "--martori" | "--fara-r1" | "--fara-examene" => {}
            "--amestec-2" | "--minut-schimb" => return Err(format!("{}: amestecul după ceas nu e primit de OS", w)),
            _ => return Err(format!("cuvântul „{}” nu e cunoscut de OS", w)),
        }
    }
    if c.reteta < 0 {
        return Err(String::from("lipsește --reteta"));
    }
    if c.reteta == 1 && (c.k < 2 || c.minute_bucati <= 0.0) {
        return Err(String::from("rețeta 1 cere --k ≥ 2 și --minute-bucati > 0"));
    }
    if [c.straturi, c.capete, c.n_emb, c.context, c.lot, c.adunare].contains(&0) {
        return Err(String::from("o mărime e 0"));
    }
    if c.minute < 0.0 || c.minute_bucati < 0.0 {
        return Err(String::from("minute negative"));
    }
    Ok(c)
}

/// Suma dată pe linia de comandă (hex, ≥ 8 cifre) se potrivește cu suma fișierului?
pub fn suma_potrivita(ceruta: &str, a_fisierului: &str) -> bool {
    let c = ceruta.trim().trim_end_matches('…').to_ascii_lowercase();
    c.len() >= 8 && c.bytes().all(|b| b.is_ascii_hexdigit()) && a_fisierului.to_ascii_lowercase().starts_with(&c)
}

/// Ce a citit programul.
#[derive(Clone, Debug, Default)]
pub struct Intrare<'a> {
    /// Toate fișierele obișnuite din dosar (fără subdosare).
    pub fisiere: Vec<Fisier>,
    /// Subdosarele găsite (nu au ce căuta într-un pachet).
    pub subdosare: Vec<String>,
    pub sume: Option<&'a [u8]>,
    pub ferestre: Option<&'a [u8]>,
    pub reteta: Option<&'a [u8]>,
    pub index: Option<&'a [u8]>,
    /// Începutul lui `start_f32.kgr` (cel puțin cheile și tabelul tensorilor).
    pub start_antet: Option<&'a [u8]>,
    /// Câte numere F32 nefinite are zona de date a startului (socotite de program din mers), dacă s-au numărat.
    pub start_nefinite: Option<u64>,
    pub asteptari: Asteptari,
}

/// Rezultatul: rândurile bune, atenționările (nu schimbă verdictul) și refuzurile.
#[derive(Clone, Debug, Default)]
pub struct Raport {
    pub bune: Vec<String>,
    pub atentie: Vec<String>,
    pub refuzuri: Vec<String>,
}

impl Raport {
    pub fn bun(&self) -> bool {
        self.refuzuri.is_empty()
    }
    fn ok(&mut self, s: String) {
        self.bune.push(s);
    }
    fn nu(&mut self, s: String) {
        self.refuzuri.push(s);
    }
}

/// Parametrii modelului lui Kronos (`module.model_gpt._GPT`, cap legat de încorporare): V·E + ctx·E + L·(12E² + 13E) + 2E.
pub fn parametri_gpt(straturi: u64, n_emb: u64, vocabular: u64, context: u64) -> u64 {
    let e = n_emb;
    vocabular * e + context * e + straturi * (12 * e * e + 13 * e) + 2 * e
}

/// Tensorii modelului, în ordinea din fișier (ca `integrare/kronos/vectori/mic_f32.kgr` și `ordinea_tensorilor`).
pub fn tensori_asteptati(straturi: u64, n_emb: u64, vocabular: u64, context: u64) -> Vec<(String, Vec<u64>)> {
    let e = n_emb;
    let mut t: Vec<(String, Vec<u64>)> =
        alloc::vec![(String::from("emb_token.weight"), alloc::vec![vocabular, e]), (String::from("emb_pozitie.weight"), alloc::vec![context, e])];
    for i in 0..straturi {
        for (n, f) in [
            ("ln1.weight", alloc::vec![e]), ("ln1.bias", alloc::vec![e]),
            ("atentie.in_proj_weight", alloc::vec![3 * e, e]), ("atentie.in_proj_bias", alloc::vec![3 * e]),
            ("atentie.out_proj.weight", alloc::vec![e, e]), ("atentie.out_proj.bias", alloc::vec![e]),
            ("ln2.weight", alloc::vec![e]), ("ln2.bias", alloc::vec![e]),
            ("mlp.0.weight", alloc::vec![4 * e, e]), ("mlp.0.bias", alloc::vec![4 * e]),
            ("mlp.2.weight", alloc::vec![e, 4 * e]), ("mlp.2.bias", alloc::vec![e]),
        ] {
            t.push((format!("straturi.{}.{}", i, n), f));
        }
    }
    t.push((String::from("ln.weight"), alloc::vec![e]));
    t.push((String::from("ln.bias"), alloc::vec![e]));
    t
}

/// Rândurile lui `SHA256SUMS` (aceleași reguli ca `antrenare pachet` al OS-ului): (suma, numele).
pub fn citeste_sume(text: &[u8]) -> Result<Vec<(String, String)>, String> {
    let t = core::str::from_utf8(text).map_err(|_| String::from("SHA256SUMS nu e text UTF-8"))?;
    let mut out: Vec<(String, String)> = Vec::new();
    for l in t.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty()) {
        let sp = l.find(' ').ok_or_else(|| format!("SHA256SUMS: rând fără nume: „{}”", l))?;
        let (h, rest) = l.split_at(sp);
        let nume = rest.strip_prefix(" *").or_else(|| rest.strip_prefix("  "))
            .ok_or_else(|| format!("SHA256SUMS: rând stricat (după sumă vin două spații sau „ *”): „{}”", l))?;
        if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("SHA256SUMS: suma lui {} nu are 64 de cifre hex", nume));
        }
        if nume.is_empty() || nume.contains('/') || nume.contains('\\') || nume == "." || nume == ".." {
            return Err(format!("SHA256SUMS: nume nepermis: „{}”", nume));
        }
        if out.iter().any(|(_, n)| n == nume) {
            return Err(format!("SHA256SUMS: {} apare de două ori", nume));
        }
        out.push((h.to_ascii_lowercase(), String::from(nume)));
    }
    Ok(out)
}

fn int(j: &Json, drum: &str) -> Result<i64, String> {
    let mut v = j;
    for k in drum.split('.') {
        v = v.cheie(k).ok_or_else(|| format!("reteta.json: lipsește {}", drum))?;
    }
    match v {
        Json::Real(x) if x.is_finite() && (*x as i64) as f64 == *x => Ok(*x as i64),
        _ => v.ca_i64().ok_or_else(|| format!("reteta.json: {} nu e un întreg", drum)),
    }
}

fn real(j: &Json, drum: &str) -> Result<f64, String> {
    let mut v = j;
    for k in drum.split('.') {
        v = v.cheie(k).ok_or_else(|| format!("reteta.json: lipsește {}", drum))?;
    }
    v.ca_f64().ok_or_else(|| format!("reteta.json: {} nu e un număr", drum))
}

fn mici(x: &str) -> String {
    x.to_ascii_lowercase()
}

/// Judecă dosarul. Raportul are întâi rândurile bune, apoi refuzurile.
pub fn verifica(i: &Intrare) -> Raport {
    let mut r = Raport::default();
    let suma_de = |n: &str| i.fisiere.iter().find(|f| f.nume == n).map(|f| mici(&f.sha256));
    // 1. fișierele și sumele
    for d in &i.subdosare {
        r.nu(format!("dosarul are subdosarul „{}”: un pachet are doar fișiere, toate în SHA256SUMS", d));
    }
    match i.sume.map(citeste_sume) {
        None => r.nu(String::from("lipsește SHA256SUMS")),
        Some(Err(e)) => r.nu(e),
        Some(Ok(lista)) => {
            let mut bune = 0usize;
            for f in FISIERE {
                if !lista.iter().any(|(_, n)| n == f) {
                    r.nu(format!("{} lipsește din SHA256SUMS", f));
                }
            }
            for (h, n) in &lista {
                match suma_de(n) {
                    None => r.nu(format!("SHA256SUMS cere {}, dar fișierul nu e în dosar", n)),
                    Some(s) if &s != h => r.nu(format!("{}: suma SHA-256 diferită (în SHA256SUMS {}…, socotită {}…)", n, &h[..12], &s[..12])),
                    Some(_) => bune += 1,
                }
            }
            for f in &i.fisiere {
                if f.nume != "SHA256SUMS" && !lista.iter().any(|(_, n)| *n == f.nume) {
                    r.nu(format!("{} e în dosar, dar nu e în SHA256SUMS", f.nume));
                }
            }
            if lista.iter().any(|(_, n)| n == "SHA256SUMS") {
                r.nu(String::from("SHA256SUMS se listează pe el însuși"));
            }
            let oct: u64 = i.fisiere.iter().map(|f| f.marime).sum();
            r.ok(format!("SHA256SUMS: {} din {} sume la fel, {} fișiere în dosar ({} octeți)", bune, lista.len(), i.fisiere.len(), oct));
        }
    }
    for f in FISIERE {
        if suma_de(f).is_none() {
            r.nu(format!("lipsește {} din dosar", f));
        }
    }
    // perechea hotărâtă (VERIFICA-NOAPTE.md r. 29): startul și ferestrele sunt chiar cele cerute
    for (n, ceruta) in [("start_f32.kgr", &i.asteptari.start), ("ferestre.bin", &i.asteptari.ferestre)] {
        if let (Some(c), Some(s)) = (ceruta, suma_de(n)) {
            if suma_potrivita(c, &s) {
                r.ok(format!("{}: suma {}… e cea hotărâtă", n, &s[..16]));
            } else {
                r.nu(format!("{}: suma {}… nu e cea hotărâtă ({})", n, &s[..16], c));
            }
        }
    }
    // 2. index.json și ferestre.bin
    let ix = match i.index.map(bucati::citeste_index) {
        Some(Ok(ix)) => {
            let mut bun = true;
            if ix.partial {
                r.nu(String::from("index.json: șirul e parțial (nu toate bucățile au fost scrise)"));
                bun = false;
            }
            let mut p = 0u64;
            for b in &ix.bucati {
                if b.inceput != p {
                    r.nu(format!("index.json: {} începe la {}, așteptam {}", b.fisier, b.inceput, p));
                    bun = false;
                }
                p = b.inceput + b.simboluri;
                if let Some(s) = suma_de(&b.fisier) {
                    if s != mici(&b.sha256) {
                        r.nu(format!("{}: altă sumă decât în index.json", b.fisier));
                        bun = false;
                    }
                }
            }
            if p != ix.simboluri_total {
                r.nu(format!("index.json: bucățile au {} simboluri, simboluri_total = {}", p, ix.simboluri_total));
                bun = false;
            }
            if bun {
                r.ok(format!("index.json: {} simboluri ({}), {} bucăți, sha256_tot {}…", ix.simboluri_total, ix.tip.nume(), ix.bucati.len(),
                             &ix.sha256_tot[..ix.sha256_tot.len().min(12)]));
            }
            Some(ix)
        }
        Some(Err(e)) => {
            r.nu(format!("index.json nu se citește: {}", e));
            None
        }
        None => None,
    };
    let fe = match i.ferestre.map(Ferestre::citeste) {
        Some(Ok(fe)) => Some(fe),
        Some(Err(e)) => {
            r.nu(format!("ferestre.bin nu se citește: {}", e));
            None
        }
        None => None,
    };
    if let Some(fe) = &fe {
        let n = fe.inceputuri.len();
        let l = fe.context as i64 + fe.k as i64;
        let (mut lo, mut hi) = (i64::MAX, i64::MIN);
        let mut neg = 0u64;
        for &s in &fe.inceputuri {
            lo = lo.min(s);
            hi = hi.max(s);
            if s < 0 {
                neg += 1;
            }
        }
        let g = fe.nume_grupe.len();
        let rele = fe.grupe.iter().filter(|&&x| x != 255 && x as usize >= g).count();
        if n == 0 {
            r.nu(String::from("ferestre.bin: nicio fereastră"));
        }
        if neg > 0 {
            r.nu(format!("ferestre.bin: {} ferestre încep înainte de 0", neg));
        }
        if rele > 0 {
            r.nu(format!("ferestre.bin: {} ferestre au grupa ≥ {} (și nu 255)", rele, g));
        }
        match &ix {
            Some(ix) if n > 0 => {
                let afara = fe.inceputuri.iter().filter(|&&s| s >= 0 && s as u64 + l as u64 > ix.simboluri_total).count();
                if afara > 0 {
                    r.nu(format!("ferestre.bin: {} ferestre ies din șir (început + {} > {} simboluri; cea mai departe începe la {})",
                                 afara, l, ix.simboluri_total, hi));
                } else if neg == 0 {
                    r.ok(format!("ferestre.bin: {} pași × {} × {} = {} ferestre de {} + {}, începuturile {} … {} (ultima se termină la {} ≤ {})",
                                 fe.pasi, fe.adunare, fe.lot, n, fe.context, fe.k, lo, hi, hi + l, ix.simboluri_total));
                }
            }
            _ if n > 0 => r.ok(format!("ferestre.bin: {} ferestre, începuturile {} … {} (fără index.json: nu pot spune dacă încap în șir)", n, lo, hi)),
            _ => {}
        }
    }
    // 3. reteta.json
    let ret = match i.reteta.map(|b| core::str::from_utf8(b).map_err(|_| String::from("nu e text UTF-8")).and_then(json::citeste)) {
        Some(Ok(j)) if matches!(j, Json::Obiect(_)) => Some(j),
        Some(Ok(_)) => {
            r.nu(String::from("reteta.json nu e un obiect JSON"));
            None
        }
        Some(Err(e)) => {
            r.nu(format!("reteta.json nu se citește: {}", e));
            None
        }
        None => None,
    };
    let mut forma: Option<(u64, u64, u64, u64)> = None; // straturi, capete, n_emb, context
    if let Some(j) = &ret {
        let n0 = r.refuzuri.len();
        if let Err(e) = verifica_reteta(j, fe.as_ref(), ix.as_ref(), &i.fisiere, &i.asteptari, &mut r, &mut forma) {
            r.nu(e);
        }
        if r.refuzuri.len() == n0 {
            if let Some((l, h, e, c)) = forma {
                let a = j.cheie("argumente").unwrap();
                r.ok(format!("reteta.json: rețeta {}, {} straturi × {} ({} capete), context {}, lot {} × adunare {}, {} minute (bucăți {} min, K {}); comanda = argumentele",
                             int(a, "reteta").unwrap_or(-1), l, e, h, c, int(a, "lot").unwrap_or(0), int(a, "adunare").unwrap_or(0),
                             real(a, "minute").unwrap_or(0.0), real(a, "minute_bucati").unwrap_or(0.0),
                             int(j, "setari_model.k_bucata").unwrap_or(0)));
            }
        }
    }
    // 4. startul
    if let Some(b) = i.start_antet {
        let marime = i.fisiere.iter().find(|f| f.nume == "start_f32.kgr").map_or(b.len() as u64, |f| f.marime);
        // startul are forma rețetei (OS-ul o cere); forma cerută de noapte e verificată la rețetă
        let (fl, fe_) = match (forma, i.asteptari.forma) {
            (Some((l, _, e, _)), _) => (Some(l), Some(e)),
            (None, Some((l, e))) => (Some(l), Some(e)),
            _ => (None, None),
        };
        verifica_start(b, marime, fl, fe_, forma.map(|f| f.1), forma.map(|f| f.3), i.asteptari.vocabular, i.start_nefinite, &mut r);
    }
    // forma pe care o pornește OS-ul de azi (VERIFICA-NOAPTE.md r. 23): doar atenționare
    if let Some((l, _, e, _)) = forma {
        if (l, e) != FORMA_PLACA {
            r.atentie.push(format!("rețeta e {} × {}: OS-ul de azi (main / cand-801k) pornește din pachet (--start-pachet) doar {} × {}; \
                                    BUN aici nu înseamnă că noaptea pornește — trebuie candidatul care ia forma din rețetă (L2)", l, e, FORMA_PLACA.0, FORMA_PLACA.1));
        }
    }
    r
}

#[allow(clippy::too_many_arguments)]
fn verifica_reteta(j: &Json, fe: Option<&Ferestre>, ix: Option<&bucati::Index>, fisiere: &[Fisier], ast: &Asteptari,
                   r: &mut Raport, forma: &mut Option<(u64, u64, u64, u64)>) -> Result<(), String> {
    let a = j.cheie("argumente").ok_or("reteta.json: lipsește argumente")?;
    if !matches!(a, Json::Obiect(_)) {
        return Err(String::from("reteta.json: argumente nu e un obiect"));
    }
    // ce citește OS-ul: comanda
    let cmd = j.cheie("comanda_windows").and_then(|x| x.ca_text()).ok_or("reteta.json: lipsește comanda_windows")?;
    let facuta = format!("python -X utf8 unelte/laborator_date.py {}", reteta::argv_din(a).join(" "));
    if cmd != facuta {
        r.nu(format!("reteta.json: comanda_windows nu e cea din argumente (OS-ul citește comanda): „{}” față de „{}”", cmd, facuta));
    }
    if cmd.contains('\\') {
        r.nu(String::from("reteta.json: comanda_windows are „\\” (OS-ul o refuză)"));
    }
    // comanda citită cum o citește OS-ul (VERIFICA-NOAPTE.md r. 14): cuvinte necunoscute, amestecul după ceas
    let os = match comanda_os(cmd) {
        Ok(c) => Some(c),
        Err(e) => {
            r.nu(format!("reteta.json: OS-ul ar refuza comanda_windows: {}", e));
            None
        }
    };
    let rt = int(a, "reteta")?;
    if rt != 0 && rt != 1 {
        r.nu(format!("reteta.json: rețeta {} (știu 0 și 1)", rt));
    }
    let (l, h, e, c) = (int(a, "straturi")?, int(a, "capete")?, int(a, "n_emb")?, int(a, "context")?);
    let (lot, ad) = (int(a, "lot")?, int(a, "adunare")?);
    let minute = real(a, "minute")?;
    let kb = if rt == 1 { int(a, "k")? } else { 1 };
    if let Some(o) = &os {
        let din_arg = ComandaOs { reteta: rt, minute, k: if rt == 1 { kb } else { o.k }, minute_bucati: if rt == 1 { real(a, "minute_bucati")? } else { o.minute_bucati },
                                  straturi: l, capete: h, n_emb: e, context: c, lot, adunare: ad };
        if *o != din_arg {
            r.nu(format!("reteta.json: OS-ul citește din comandă {:?}, argumentele spun {:?}", o, din_arg));
        }
    }
    // faza pe bucăți a nopții (`--faza-bucati`, VERIFICA-NOAPTE.md r. 17): rețeta 1, K de la 2 la 4 care împarte contextul.
    // P6-739: cu `ast.reteta = Some(0)` rândul nopții e fără bucăți (cu `--adunare-fara-acc`): rețeta 0, K 1 (`k_bucata` al
    // lui `KronosArgs`, `check_windows`); `faze.k_bucata` și antetul lui `ferestre.bin` se verifică mai jos față de K 1.
    let cerut = ast.reteta.unwrap_or(1);
    if cerut == 0 && rt == 0 {
        r.ok(String::from("reteta.json: rețeta 0, fără faza pe bucăți (K 1), cum cere --reteta 0 (rândul nopții fără --faza-bucati, P6-739)"));
    } else if cerut == 0 {
        r.nu(format!("reteta.json: rețeta {}: --reteta 0 (rândul nopții fără --faza-bucati, cu --adunare-fara-acc) cere rețeta 0, fără faza pe bucăți", rt));
    } else if rt != 1 {
        r.nu(format!("reteta.json: rețeta {}: noaptea (--faza-bucati) cere rețeta 1, cu faza pe bucăți (un rând fără bucăți se verifică cu --reteta 0, P6-739)", rt));
    } else if !(2..=4).contains(&kb) || c <= 0 || c % kb != 0 {
        r.nu(format!("reteta.json: K = {} la context {}: faza pe bucăți cere K de la 2 la 4, care împarte contextul", kb, c));
    } else if kb != 4 {
        r.atentie.push(format!("reteta.json: K = {}; un rând cu --rata-kronos cere K = 4", kb));
    }
    for (n, v) in [("straturi", l), ("capete", h), ("n_emb", e), ("context", c), ("lot", lot), ("adunare", ad)] {
        if v <= 0 {
            r.nu(format!("reteta.json: argumente.{} = {} (trebuie > 0)", n, v));
        }
    }
    if h > 0 && e % h != 0 {
        r.nu(format!("reteta.json: lățimea {} nu se împarte la {} capete", e, h));
    }
    if !(minute > 0.0) {
        r.nu(format!("reteta.json: minute = {} (trebuie > 0)", minute));
    }
    if let Some((fl, fe_)) = ast.forma {
        if (l as u64, e as u64) != (fl, fe_) {
            r.nu(format!("reteta.json: modelul e {} × {}, noaptea cere {} × {}", l, e, fl, fe_));
        }
    }
    if let Some(m) = ast.minute {
        if minute != m {
            r.nu(format!("reteta.json: {} minute, noaptea cere {}", minute, m));
        }
    }
    // setari_model = cea făcută din argumente (fără calea tokenizerului și dispozitiv, pe care le pune unealta)
    match (j.cheie("setari_model"), reteta::setari_model(a)) {
        (Some(s), Ok(f)) => {
            if let Json::Obiect(kv) = &f {
                for (k, v) in kv {
                    if k == "cale_tokenizer" || k == "dispozitiv" {
                        continue;
                    }
                    match s.cheie(k) {
                        Some(x) if egal_python(x, v) => {}
                        Some(x) => r.nu(format!("reteta.json: setari_model.{} = {:?}, din argumente iese {:?}", k, x, v)),
                        None => r.nu(format!("reteta.json: lipsește setari_model.{}", k)),
                    }
                }
            }
        }
        (None, _) => r.nu(String::from("reteta.json: lipsește setari_model")),
        (_, Err(e)) => r.nu(format!("reteta.json: argumentele nu dau setari_model: {}", e)),
    }
    // faze
    match j.cheie("faze") {
        None => r.nu(String::from("reteta.json: lipsește faze")),
        Some(_) => {
            let buget = real(j, "faze.buget_secunde")?;
            if buget != minute * 60.0 {
                r.nu(format!("reteta.json: faze.buget_secunde = {}, iar minute × 60 = {}", buget, minute * 60.0));
            }
            if int(j, "faze.k_bucata")? != kb {
                r.nu(format!("reteta.json: faze.k_bucata = {}, rețeta cere {}", int(j, "faze.k_bucata")?, kb));
            }
            if rt == 1 {
                let bs = real(j, "faze.bucati_secunde")?;
                let mb = real(a, "minute_bucati")?;
                if bs != mb * 60.0 {
                    r.nu(format!("reteta.json: faze.bucati_secunde = {}, iar minute_bucati × 60 = {}", bs, mb * 60.0));
                }
            }
            for (k, v) in [("lungime_fereastra_bucati", c + kb), ("lungime_fereastra_simboluri", c + 1)] {
                if let Some(x) = j.cheie("faze").and_then(|f| f.cheie(k)) {
                    if x.ca_i64() != Some(v) {
                        r.nu(format!("reteta.json: faze.{} = {:?}, așteptam {}", k, x, v));
                    }
                }
            }
        }
    }
    // antetul KFE1 = rețeta (ca check_windows al OS-ului) și lista ferestrelor
    if let Some(fe) = fe {
        for (n, v, w) in [("adunarea", fe.adunare as i64, ad), ("lotul", fe.lot as i64, lot), ("contextul", fe.context as i64, c),
                          ("K", fe.k as i64, kb)] {
            if v != w && n == "K" && rt == 0 {
                r.nu(format!("ferestre.bin: K = {}, rețeta 0 (fără faza pe bucăți) cere K 1 în antet (ca check_windows al OS-ului, P6-739)", v));
            } else if v != w {
                r.nu(format!("ferestre.bin: {} = {}, rețeta cere {}", n, v, w));
            }
        }
        match j.cheie("ferestre") {
            None => r.nu(String::from("reteta.json: lipsește ferestre")),
            Some(fj) => {
                if fj.cheie("fisier").and_then(|x| x.ca_text()) != Some("ferestre.bin") {
                    r.nu(String::from("reteta.json: ferestre.fisier nu e „ferestre.bin”"));
                }
                if let Some(p) = ast.pasi {
                    if (fe.pasi as u64) < p {
                        r.nu(format!("ferestre.bin: {} pași, rândul nopții cere {} (--pasi-513)", fe.pasi, p));
                    }
                }
                if int(j, "ferestre.pasi")? != fe.pasi as i64 {
                    r.nu(format!("reteta.json: ferestre.pasi = {}, ferestre.bin are {}", int(j, "ferestre.pasi")?, fe.pasi));
                }
                if int(j, "ferestre.ferestre")? != fe.inceputuri.len() as i64 {
                    r.nu(format!("reteta.json: ferestre.ferestre = {}, ferestre.bin are {}", int(j, "ferestre.ferestre")?, fe.inceputuri.len()));
                }
                if let Some(Json::Obiect(pg)) = fj.cheie("pe_grupe") {
                    let mut suma = 0i64;
                    for (g, v) in pg {
                        let v = v.ca_i64().unwrap_or(-1);
                        suma += v;
                        if let Some(gi) = fe.nume_grupe.iter().position(|x| x == g) {
                            let cate = fe.grupe.iter().filter(|&&x| x as usize == gi).count() as i64;
                            if cate != v {
                                r.nu(format!("reteta.json: ferestre.pe_grupe.{} = {}, în ferestre.bin sunt {}", g, v, cate));
                            }
                        }
                    }
                    // ferestrele trase uniform (grupa 255) nu intră în nicio grupă
                    let pe_grupa = fe.grupe.iter().filter(|&&x| x != 255).count() as i64;
                    if suma != pe_grupa {
                        r.nu(format!("reteta.json: ferestre.pe_grupe însumează {}, iar ferestre.bin are {} ferestre cu grupă", suma, pe_grupa));
                    }
                }
            }
        }
    }
    // sumele din rețetă și șirul
    if let Some(Json::Obiect(s)) = j.cheie("sha256") {
        for (n, h) in s {
            match (fisiere.iter().find(|f| &f.nume == n), h.ca_text()) {
                (None, _) => r.nu(format!("reteta.json: sha256 cere {}, care nu e în dosar", n)),
                (Some(f), Some(h)) if mici(h) == mici(&f.sha256) => {}
                (Some(_), _) => r.nu(format!("reteta.json: sha256.{} nu e suma fișierului din dosar", n)),
            }
        }
    }
    if let (Some(sj), Some(ix)) = (j.cheie("sir"), ix) {
        if let Some(t) = sj.cheie("simboluri_total").and_then(|x| x.ca_i64()) {
            if t as u64 != ix.simboluri_total {
                r.nu(format!("reteta.json: sir.simboluri_total = {}, index.json are {}", t, ix.simboluri_total));
            }
        }
        if let Some(t) = sj.cheie("sha256_tot").and_then(|x| x.ca_text()) {
            if mici(t) != mici(&ix.sha256_tot) {
                r.nu(String::from("reteta.json: sir.sha256_tot nu e cel din index.json"));
            }
        }
    }
    if l > 0 && h > 0 && e > 0 && c > 0 {
        *forma = Some((l as u64, h as u64, e as u64, c as u64));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn verifica_start(b: &[u8], marime: u64, straturi: Option<u64>, n_emb: Option<u64>, capete: Option<u64>, context: Option<u64>,
                  vocabular: Option<u64>, nefinite: Option<u64>, r: &mut Raport) {
    let k = match Kgr::citeste_antet(b, marime) {
        Ok(k) => k,
        Err(e) => {
            r.nu(format!("start_f32.kgr nu se citește: {}", e));
            return;
        }
    };
    let n0 = r.refuzuri.len();
    let text = |n: &str| k.cheie(n).and_then(|x| x.ca_text()).map(|s| s.to_string());
    let intc = |n: &str| k.cheie(n).and_then(|x| x.ca_i64());
    if text("arhitectura").as_deref() != Some("kronos_gpt") || text("fel").as_deref() != Some("f32") {
        r.nu(String::from("start_f32.kgr: nu e un model kronos_gpt F32 (cheile arhitectura / fel)"));
    }
    for c in ["sursa", "kronos.setari", "kronos.vocabular", "kronos.ordine"] {
        if text(c).is_none() {
            r.nu(format!("start_f32.kgr: lipsește cheia {} (o cere OS-ul)", c));
        }
    }
    for (n, v) in [("n_straturi", straturi), ("n_capete", capete), ("n_emb", n_emb), ("context", context)] {
        if let Some(v) = v {
            if intc(n) != Some(v as i64) {
                r.nu(format!("start_f32.kgr: {} = {:?}, rețeta / noaptea cere {}", n, intc(n), v));
            }
        }
    }
    let voc = match intc("vocabular") {
        Some(v) if v > 0 => v as u64,
        _ => {
            r.nu(String::from("start_f32.kgr: lipsește vocabularul"));
            0
        }
    };
    if let Some(v) = vocabular {
        if voc != 0 && voc != v {
            r.nu(format!("start_f32.kgr: vocabularul {}, placa pornește doar cu {} (alt tokenizer?)", voc, v));
        }
    }
    let (sl, se, sc) = (intc("n_straturi").unwrap_or(0) as u64, intc("n_emb").unwrap_or(0) as u64, intc("context").unwrap_or(0) as u64);
    let ast = tensori_asteptati(sl, se, voc, sc);
    let par = parametri_gpt(sl, se, voc, sc);
    let mut bun = true;
    if k.tensori.len() != ast.len() {
        r.nu(format!("start_f32.kgr: {} tensori, modelul {} × {} are {}", k.tensori.len(), sl, se, ast.len()));
        bun = false;
    }
    let mut loc = k.inceput_date;
    for (t, (n, f)) in k.tensori.iter().zip(ast.iter()) {
        if !bun {
            break;
        }
        if &t.nume != n || &t.forma != f {
            r.nu(format!("start_f32.kgr: tensorul {} {:?}, așteptam {} {:?}", t.nume, t.forma, n, f));
            bun = false;
        } else if t.fel != F32 {
            r.nu(format!("start_f32.kgr: tensorul {} nu e F32", t.nume));
            bun = false;
        } else if t.loc.0 != loc {
            r.nu(format!("start_f32.kgr: tensorul {} nu urmează imediat după cel dinainte", t.nume));
            bun = false;
        }
        loc = t.loc.0 + t.loc.1;
    }
    let asteptat = k.inceput_date as u64 + 4 * par;
    if marime != asteptat {
        r.nu(format!("start_f32.kgr: {} octeți; un model {} × {} (vocabular {}, context {}) are {} parametri = {} octeți cu antetul de {}",
                     marime, sl, se, voc, sc, par, asteptat, k.inceput_date));
    }
    match nefinite {
        Some(0) | None => {}
        Some(x) => r.nu(format!("start_f32.kgr: {} numere nefinite (NaN / infinit)", x)),
    }
    if r.refuzuri.len() == n0 {
        r.ok(format!("start_f32.kgr: kronos_gpt F32, {} straturi × {}, {} capete, context {}, vocabular {}: {} parametri, {} octeți = antet {} + 4 × parametri{}",
                     sl, se, intc("n_capete").unwrap_or(0), sc, voc, par, marime, k.inceput_date,
                     if nefinite == Some(0) { ", toate numerele finite" } else { "" }));
    }
}
