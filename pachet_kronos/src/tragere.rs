//! Tragerea ferestrelor, în aceeași ordine ca unealta lui Kronos (`unelte/pachet_os.py` → `tragator` + `trage_ferestre`,
//! care repetă `ModelDate.bucla_date`): un singur generator pornit cu sămânța, apoi `pasi × adunare` trageri a câte `lot`
//! ferestre. Două feluri (FORMAT.md §3):
//! - **uniform** (rularea fără `--amestec`): fiecare început = `randint(simboluri_total − context − K)`, grupa 255;
//! - **pe grupe** (cu `--amestec`): la fiecare lot, întâi grupa fiecărei ferestre (tragere după ponderi, cu înlocuire),
//!   apoi `lot` numere în [0, 1) pentru locul din grupă.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::generator::Mt19937;

/// Grupa scrisă când tragerea e uniformă (fără amestec).
pub const FARA_GRUPA: u8 = 255;

/// Grupele datelor W2, în ordinea din unealtă (`laborator_date.GRUPE`); ordinea contează: e indicele scris în fișier.
pub const GRUPE: [&str; 7] = ["en", "wiki", "web", "carti", "ro_alt", "cod", "numere"];

/// O grupă: sursele ei, fiecare `[început, sfârșit)` în simboluri, în ordinea din hartă.
#[derive(Clone, Debug, Default)]
pub struct Grupa {
    pub intervale: Vec<(u64, u64)>,
}

/// Ce trage o fereastră.
pub enum Tragere {
    /// Fără amestec: `simboluri_total` = lungimea șirului W2 (`harta.simboluri_total`).
    Uniform { simboluri_total: u64 },
    /// Cu amestec: o grupă pe fiecare nume din `nume_grupe` (aceeași ordine) și ponderile lor, deja împărțite la sumă.
    PeGrupe { grupe: Vec<Grupa>, ponderi: Vec<f64> },
}

/// Locurile de start valide ale unei grupe: pe fiecare sursă `max(0, sfârșit − început − lungime + 1)`, cumulate.
struct Locuri {
    inceputuri: Vec<u64>,
    cumul: Vec<u64>,
    valide: u64,
}

impl Locuri {
    fn new(g: &Grupa, lungime: u64) -> Result<Self, String> {
        let mut inceputuri = Vec::with_capacity(g.intervale.len());
        let mut cumul = Vec::with_capacity(g.intervale.len());
        let mut s = 0u64;
        for &(a, b) in &g.intervale {
            if b < a {
                return Err(format!("intervalul [{}, {}) e întors", a, b));
            }
            let n = (b - a + 1).saturating_sub(lungime);
            s = s.checked_add(n).ok_or("prea multe locuri")?;
            inceputuri.push(a);
            cumul.push(s);
        }
        Ok(Locuri { inceputuri, cumul, valide: s })
    }

    /// Locul `loc` (0 ≤ loc < valide) → poziția în șir: sursa = câte valori cumulate sunt ≤ loc (căutarea „la dreapta”).
    fn pozitie(&self, loc: u64) -> u64 {
        let sursa = self.cumul.partition_point(|&c| c <= loc);
        let inainte = if sursa > 0 { self.cumul[sursa - 1] } else { 0 };
        self.inceputuri[sursa] + loc - inainte
    }
}

/// Suma cumulată a ponderilor, împărțită la total, cu ultima valoare pusă 1 (FORMAT.md §4.3).
fn cumulata(ponderi: &[f64]) -> Result<Vec<f64>, String> {
    let mut s = 0.0f64;
    let mut c = Vec::with_capacity(ponderi.len());
    for &p in ponderi {
        if !(p >= 0.0) || !p.is_finite() {
            return Err(format!("ponderea {} nu e un număr nenegativ", p));
        }
        s += p;
        c.push(s);
    }
    if !(s > 0.0) {
        return Err(String::from("suma ponderilor e 0"));
    }
    for x in c.iter_mut() {
        *x /= s;
    }
    if let Some(u) = c.last_mut() {
        *u = 1.0;
    }
    Ok(c)
}

/// Prima grupă j cu `cumulata[j] ≥ u` (căutare binară, ca în PyTorch).
fn grupa_pentru(c: &[f64], u: f64) -> usize {
    let (mut st, mut dr) = (0usize, c.len());
    while dr > st {
        let mij = st + (dr - st) / 2;
        if c[mij] < u {
            st = mij + 1;
        } else {
            dr = mij;
        }
    }
    st
}

/// Toate începuturile și grupele: `pasi × adunare` loturi a câte `lot` ferestre, cu ferestre de `lungime` = context + K.
pub fn trage(t: &Tragere, samanta: u64, pasi: u64, adunare: u32, lot: u32, lungime: u64) -> Result<(Vec<i64>, Vec<u8>), String> {
    let loturi = pasi.checked_mul(adunare as u64).ok_or("prea mulți pași")?;
    let total = loturi.checked_mul(lot as u64).ok_or("prea mulți pași")?;
    let total = usize::try_from(total).map_err(|_| String::from("prea multe ferestre"))?;
    let mut g = Mt19937::new(samanta);
    let mut inc = Vec::with_capacity(total);
    let mut grupe = Vec::with_capacity(total);
    match t {
        Tragere::Uniform { simboluri_total } => {
            let interval = simboluri_total.checked_sub(lungime).filter(|&x| x > 0)
                .ok_or_else(|| format!("șirul are {} simboluri: prea puțin pentru ferestre de {}", simboluri_total, lungime))?;
            for _ in 0..total {
                inc.push(g.randint(interval) as i64);
                grupe.push(FARA_GRUPA);
            }
        }
        Tragere::PeGrupe { grupe: gr, ponderi } => {
            if gr.len() != ponderi.len() || gr.is_empty() || gr.len() > 255 {
                return Err(format!("{} grupe și {} ponderi", gr.len(), ponderi.len()));
            }
            if lot < 2 {
                // Cu o singură tragere PyTorch ia alt drum (`multinomial` cu n = 1); nu e descris aici (FORMAT.md §6).
                return Err(String::from("lot 1 cu amestec: drumul acela al PyTorch nu e făcut în crate"));
            }
            let locuri = gr.iter().map(|x| Locuri::new(x, lungime)).collect::<Result<Vec<_>, _>>()?;
            for (i, (l, &p)) in locuri.iter().zip(ponderi).enumerate() {
                if p > 0.0 && l.valide == 0 {
                    return Err(format!("grupa {} are pondere {}, dar niciun loc de start valid", i, p));
                }
            }
            let c = cumulata(ponderi)?;
            let mut alese = Vec::with_capacity(lot as usize);
            for _ in 0..loturi {
                alese.clear();
                for _ in 0..lot {
                    alese.push(grupa_pentru(&c, g.f64_0_1()));
                }
                for &gi in &alese {
                    let u = g.f64_0_1();
                    let l = &locuri[gi];
                    if l.valide == 0 {
                        return Err(format!("grupa {} trasă fără niciun loc valid", gi));
                    }
                    // int(u × valide) în float64, apoi tăiat spre 0; cel mult valide − 1.
                    let loc = ((u * l.valide as f64) as u64).min(l.valide - 1);
                    inc.push(l.pozitie(loc) as i64);
                    grupe.push(gi as u8);
                }
            }
        }
    }
    Ok((inc, grupe))
}

/// Ponderile din textul `--amestec` („natural” sau „en=0.4,wiki=0.1,…”), ca `laborator_date.citeste_amestec`: lipsă = 0,
/// suma (adunată în ordinea grupelor) trebuie să fie 1 ± 1e-6, apoi fiecare se împarte la sumă. `naturale` = ponderile
/// „natural” din hartă (`parte_reala`), cerute doar pentru „natural” (acolo nu se împart).
pub fn citeste_amestec(text: &str, nume: &[&str], naturale: Option<&[f64]>) -> Result<Vec<f64>, String> {
    if text.trim() == "natural" {
        return naturale.map(|n| n.to_vec()).ok_or_else(|| String::from("„natural” cere ponderile din hartă"));
    }
    let mut p = alloc::vec![0.0f64; nume.len()];
    for bucata in text.split(',') {
        if bucata.trim().is_empty() {
            continue;
        }
        let (g, v) = bucata.split_once('=').ok_or_else(|| format!("„{}”: scrie grupa=pondere", bucata))?;
        let (g, v) = (g.trim(), v.trim());
        let i = nume.iter().position(|x| *x == g).ok_or_else(|| format!("grupa „{}” nu există", g))?;
        let x: f64 = v.parse().map_err(|_| format!("„{}” nu e un număr", v))?;
        if x < 0.0 || !x.is_finite() {
            return Err(format!("ponderea lui „{}” trebuie să fie un număr nenegativ", g));
        }
        p[i] = x;
    }
    let s = suma_python(&p);
    if (s - 1.0).abs() > 1e-6 {
        return Err(format!("suma ponderilor e {}, trebuie 1", s));
    }
    Ok(p.iter().map(|x| x / s).collect())
}

/// `sum(...)` din Python 3.12+ pe numere reale: adunarea compensată Neumaier, cu corecția adăugată la sfârșit dacă e
/// nenulă și finită (documentația Python 3.12, „sum”: „uses compensated summation”). Contează la ultima cifră.
pub fn suma_python(xs: &[f64]) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for &x in xs {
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
