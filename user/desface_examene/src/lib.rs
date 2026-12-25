//! `desface_examene` — programele `construieste.py` ale celor patru examene noi ale lui Kronos (RAT-1 raționament,
//! PLAN-1 planificare, context lung, COD-1 cod), scrise de noi în Rust după regulile citite din
//! `examene/<examen>/program/construieste.py` + `comun.py` (+ `aduna.decizii` la planificare). Din fișierele examenului
//! (`EXAMEN/`) face fișierele desfăcute (`itemi_*.jsonl`, `generare_cod.jsonl`) **identice la octet** cu cele scrise de
//! Python, cu aceleași refuzuri și cu aceleași rânduri scrise pe ecran.
//!
//! `no_std + alloc`, fără dependențe. Fișierele le dă cel care cheamă (`Disc`); ieșirea merge pe bucăți la `Scrie`, cu
//! suma SHA-256 calculată pe drum (C1 are 113 MB). Ce NU e aici: rularea testelor autorilor la cod (`ruleaza_teste`),
//! citirea fișierului parquet FineWeb-2 la C2/C3 (crate-ul primește textele documentelor, deja scoase din parquet).

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod clase;
pub mod cod;
pub mod context;
pub mod json;
pub mod mt;
pub mod planificare;
pub mod py;
pub mod rationament;
pub mod sha256;

use alloc::string::String;
use alloc::vec::Vec;

use json::V;
use sha256::Sha256;

/// De ce se oprește desfacerea, la fel ca programul Python.
#[derive(Debug, Clone, PartialEq)]
pub enum Eroare {
    /// `raise SystemExit("REFUZ: …")`: textul e exact mesajul.
    Refuz(String),
    /// O excepție Python necontrolată (numele ei: `KeyError`, `ValueError`, `FileNotFoundError`, `JSONDecodeError`…).
    Python(&'static str),
}

impl Eroare {
    pub fn mesaj(&self) -> String {
        match self {
            Eroare::Refuz(s) => s.clone(),
            Eroare::Python(n) => String::from(*n),
        }
    }
}

pub(crate) fn refuz(s: String) -> Eroare {
    Eroare::Refuz(s)
}

/// Fișierele dosarului `EXAMEN/`: `None` dacă fișierul nu există.
pub trait Disc {
    fn citeste(&self, nume: &str) -> Option<Vec<u8>>;
}

/// Unde merg octeții fișierelor desfăcute (numele fișierului, o bucată). Pentru doar sume: `|_, _| {}`.
pub type Scrie<'a> = dyn FnMut(&str, &[u8]) + 'a;

/// Ce a ieșit: ce ar fi scris Python pe ecran (stdout), sumele fișierelor desfăcute, codul de ieșire.
#[derive(Debug, Clone, PartialEq)]
pub struct Rezultat {
    pub ecran: String,
    /// (nume, sha256, rânduri, octeți), în ordinea scrierii.
    pub fisiere: Vec<(String, String, usize, usize)>,
    /// `Ok(cod de ieșire)` sau eroarea (refuzul / excepția) la care s-a oprit.
    pub iesire: Result<i32, Eroare>,
}

/// Un fișier desfăcut în scriere: `scrie_jsonl` (un `json.dumps(…, ensure_ascii=False, sort_keys=True)` + `\n` pe rând).
pub struct Jsonl<'s, 'a> {
    nume: &'static str,
    sha: Sha256,
    pub n: usize,
    octeti: usize,
    scrie: &'s mut Scrie<'a>,
}

impl<'s, 'a> Jsonl<'s, 'a> {
    pub fn nou(nume: &'static str, scrie: &'s mut Scrie<'a>) -> Self {
        Jsonl { nume, sha: Sha256::new(), n: 0, octeti: 0, scrie }
    }
    pub fn rand(&mut self, v: &V) -> Result<(), Eroare> {
        let mut s = json::dumps(v)?;
        s.push('\n');
        self.sha.adauga(s.as_bytes());
        self.octeti += s.len();
        self.n += 1;
        (self.scrie)(self.nume, s.as_bytes());
        Ok(())
    }
    pub fn gata(self) -> (String, String, usize, usize) {
        (String::from(self.nume), self.sha.hex(), self.n, self.octeti)
    }
}

/// Un rând desfăcut: un dicționar cu cheile date (ordinea nu contează: se scrie sortat).
pub(crate) fn rand<const N: usize>(perechi: [(&str, V); N]) -> V {
    V::Obiect(perechi.into_iter().map(|(k, v)| (String::from(k), v)).collect())
}

/// `verifica_examen` (raționament, planificare, cod): fiecare fișier din `MANIFEST.json` → `fisiere` trebuie să existe și
/// să aibă suma și mărimea scrise. Întoarce manifestul.
pub(crate) fn verifica_examen(disc: &dyn Disc) -> Result<V, Eroare> {
    let man = json::citeste(&disc.citeste("MANIFEST.json").ok_or(Eroare::Python("FileNotFoundError"))?)?;
    let fisiere = man.cheie("fisiere")?;
    let V::Obiect(lista) = fisiere else { return Err(Eroare::Python("AttributeError")) };
    for (nume, s) in lista {
        let bun = match disc.citeste(nume) {
            None => false,
            Some(b) => {
                egal_text(&sha256::sha256_hex(&b), s.cheie("sha256")?) && json::egal_int(b.len() as i64, s.cheie("octeti")?)
            }
        };
        if !bun {
            return Err(refuz(alloc::format!("REFUZ: {} lipsește sau nu are suma din MANIFEST.json", nume)));
        }
    }
    Ok(man)
}

pub(crate) fn egal_text(s: &str, v: &V) -> bool {
    matches!(v, V::Text(t) if t == s)
}

/// `str(x)` / `f"{x}"` pentru valorile care apar ca identificatori.
pub(crate) fn py_str(v: &V) -> Result<String, Eroare> {
    match v {
        V::Text(s) => Ok(s.clone()),
        V::Int(n) => Ok(alloc::format!("{}", n)),
        V::Bool(true) => Ok(String::from("True")),
        V::Bool(false) => Ok(String::from("False")),
        V::Nul => Ok(String::from("None")),
        _ => Err(Eroare::Python("nesuportat: identificator care nu e text sau întreg")),
    }
}

/// Citește un fișier JSONL al examenului (`FileNotFoundError` dacă lipsește).
pub(crate) fn jsonl(disc: &dyn Disc, nume: &str) -> Result<Vec<V>, Eroare> {
    json::citeste_jsonl(&disc.citeste(nume).ok_or(Eroare::Python("FileNotFoundError"))?)
}

/// Capătul lui `main()` la raționament și planificare: dacă manifestul s-a verificat, fișierul desfăcut trebuie să aibă
/// suma și numărul de rânduri din `desfacute`; apoi „ok”.
pub(crate) fn verifica_desfacut(man: Option<&V>, nume: &str, suma: &str, n: usize, ecran: &mut String) -> Result<(), Eroare> {
    if let Some(man) = man {
        let astept = man.cheie("desfacute")?.cheie(nume)?;
        let s = astept.cheie("sha256")?;
        if !egal_text(suma, s) || !json::egal_int(n as i64, astept.cheie("randuri")?) {
            return Err(refuz(alloc::format!("REFUZ: {} nu are suma din MANIFEST.json ({})", nume, py_str(s)?)));
        }
        ecran.push_str("ok\n");
    }
    Ok(())
}
