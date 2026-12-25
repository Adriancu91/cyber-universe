//! `aduna`: pachetul unei nopți făcut din două dosare (runda a paisprezecea, FORMAT.md §37; programul `aduna_pachet`).
//!
//! Pentru noaptea brațului B (S232) Kronos dă doar fișierele care se schimbă (`reteta.json`, startul de 16 × 768,
//! `SHA256SUMS`), iar restul (`ferestre.bin`, `index.json`, `FORMAT.md`) rămân cele din pachetul vechi (S230), deja pe
//! stick. Aici se hotărăște, **doar din liste și sume**, ce fișier se ia de unde; programul face copia și apoi verifică
//! totul cu [`crate::noapte::verifica`].
//!
//! Reguli (fiecare încălcare e un refuz, și atunci programul nu scrie nimic):
//! 1. `SHA256SUMS` din dosarul **nou** hotărăște ce intră în pachet: exact fișierele listate acolo, plus el însuși.
//! 2. Dosarul nou trebuie să aibă `SHA256SUMS`, `reteta.json` și `start_f32.kgr` ([`DIN_NOU`]): altfel s-ar lua pe tăcute
//!    rețeta sau startul vechi (de 12 × 768). Nu are subdosare și nu are fișiere nelistate în `SHA256SUMS` lui.
//! 3. Un fișier listat se ia din dosarul nou dacă e acolo, altfel din cel vechi; dacă nu e în niciunul: refuz.
//! 4. Fiecare fișier ales are suma cerută de `SHA256SUMS` cel nou. Pentru cele luate din dosarul vechi, dacă acesta are
//!    un `SHA256SUMS` care le listează, suma de acolo trebuie să fie tot a fișierului (altfel dosarul vechi e stricat).
//! 5. Fișierele dosarului vechi care nu intră (rețeta veche, startul vechi, sumele vechi) rămân neatinse: doar se numesc.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::noapte::{citeste_sume, Fisier};

/// Fișierele pe care trebuie să le dea dosarul nou.
pub const DIN_NOU: [&str; 3] = ["SHA256SUMS", "reteta.json", "start_f32.kgr"];

/// De unde vine un fișier al pachetului.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sursa {
    Nou,
    Vechi,
}

/// Ce se ia de unde; dacă `refuzuri` nu e gol, nu se scrie nimic.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Fișierele pachetului (cu `SHA256SUMS`), în ordinea numelor, și sursa fiecăruia.
    pub fisiere: Vec<(String, Sursa)>,
    /// Fișierele dosarului vechi care nu intră.
    pub lasate: Vec<String>,
    pub bune: Vec<String>,
    pub refuzuri: Vec<String>,
}

impl Plan {
    pub fn bun(&self) -> bool {
        self.refuzuri.is_empty()
    }
    /// Sursa fișierului `n`, dacă intră în pachet.
    pub fn sursa(&self, n: &str) -> Option<Sursa> {
        self.fisiere.iter().find(|(x, _)| x == n).map(|(_, s)| *s)
    }
}

fn gaseste<'a>(l: &'a [Fisier], n: &str) -> Option<&'a Fisier> {
    l.iter().find(|f| f.nume == n)
}

fn scurt(h: &str) -> &str {
    &h[..h.len().min(12)]
}

/// Hotărăște pachetul din cele două dosare. `vechi` / `nou`: fișierele (fără subdosare), cu sumele socotite;
/// `*_sume`: conținutul lui `SHA256SUMS` din fiecare (dacă e); `subdosare_nou`: subdosarele dosarului nou.
pub fn planifica(vechi: &[Fisier], vechi_sume: Option<&[u8]>, nou: &[Fisier], nou_sume: Option<&[u8]>, subdosare_nou: &[String]) -> Plan {
    let mut p = Plan::default();
    for d in subdosare_nou {
        p.refuzuri.push(format!("dosarul nou are subdosarul „{}”: Kronos dă doar fișiere", d));
    }
    for n in DIN_NOU {
        if gaseste(nou, n).is_none() {
            p.refuzuri.push(format!("dosarul nou nu are {}: fără el s-ar lua pe tăcute cel vechi", n));
        }
    }
    let lista = match nou_sume.map(citeste_sume) {
        Some(Ok(l)) => l,
        Some(Err(e)) => {
            p.refuzuri.push(format!("dosarul nou: {}", e));
            return p;
        }
        None => return p, // refuzul e deja scris mai sus
    };
    if lista.iter().any(|(_, n)| n == "SHA256SUMS") {
        p.refuzuri.push(String::from("SHA256SUMS cel nou se listează pe el însuși"));
    }
    // sumele vechi: doar ca să prindem un dosar vechi stricat
    let lista_veche = match vechi_sume.map(citeste_sume) {
        Some(Ok(l)) => Some(l),
        Some(Err(e)) => {
            p.refuzuri.push(format!("dosarul vechi: {}", e));
            None
        }
        None => None,
    };
    for f in nou {
        if f.nume != "SHA256SUMS" && !lista.iter().any(|(_, n)| *n == f.nume) {
            p.refuzuri.push(format!("{} e în dosarul nou, dar nu e în SHA256SUMS cel nou", f.nume));
        }
    }
    let mut din_nou = 0usize;
    let mut din_vechi: Vec<String> = Vec::new();
    for (h, n) in &lista {
        if n == "SHA256SUMS" {
            continue;
        }
        if let Some(f) = gaseste(nou, n) {
            if f.sha256.to_ascii_lowercase() != *h {
                p.refuzuri.push(format!("{} (dosarul nou): suma {}…, SHA256SUMS cel nou cere {}…", n, scurt(&f.sha256), scurt(h)));
            }
            if let Some(v) = gaseste(vechi, n) {
                if v.sha256.eq_ignore_ascii_case(&f.sha256) {
                    p.bune.push(format!("{}: e și în dosarul vechi, la fel; îl iau din cel nou", n));
                } else {
                    p.bune.push(format!("{}: din dosarul nou (cel vechi e altul: {}… ≠ {}…)", n, scurt(&f.sha256), scurt(&v.sha256)));
                }
            }
            din_nou += 1;
            p.fisiere.push((n.clone(), Sursa::Nou));
        } else if let Some(v) = gaseste(vechi, n) {
            let s = v.sha256.to_ascii_lowercase();
            if s != *h {
                p.refuzuri.push(format!("{}: dosarul vechi are alt fișier ({}…) decât cere SHA256SUMS cel nou ({}…)", n, scurt(&s), scurt(h)));
            }
            if let Some(lv) = &lista_veche {
                if let Some((hv, _)) = lv.iter().find(|(_, x)| x == n) {
                    if *hv != s {
                        p.refuzuri.push(format!("{}: dosarul vechi e stricat (suma {}…, SHA256SUMS lui cere {}…)", n, scurt(&s), scurt(hv)));
                    }
                }
            }
            din_vechi.push(n.clone());
            p.fisiere.push((n.clone(), Sursa::Vechi));
        } else {
            p.refuzuri.push(format!("SHA256SUMS cel nou cere {}, dar nu e nici în dosarul nou, nici în cel vechi", n));
        }
    }
    p.fisiere.push((String::from("SHA256SUMS"), Sursa::Nou));
    p.fisiere.sort_by(|a, b| a.0.cmp(&b.0));
    for f in vechi {
        if p.sursa(&f.nume) != Some(Sursa::Vechi) {
            p.lasate.push(f.nume.clone());
        }
    }
    p.bune.push(format!("SHA256SUMS cel nou: {} fișiere; din dosarul nou {} + SHA256SUMS, din cel vechi {} ({})",
                        lista.len(), din_nou, din_vechi.len(), if din_vechi.is_empty() { String::from("niciunul") } else { din_vechi.join(", ") }));
    p
}
