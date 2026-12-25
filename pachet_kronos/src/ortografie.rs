//! Filtrul de ortografie al conversației Kronos (`unelte/ortografie_ro.py`), scris de noi din citirea uneltei
//! (`../FORMAT.md` §23): lista cuvintelor cunoscute făcută din textele românești curățate (Wikipedia, Wikisource),
//! formele fără diacritice scrise greșit și cuvintele necunoscute dintr-un text. Pe motorul [`crate::rex`].

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::rex::Regex;
use crate::text_py::{mici, strip};
use crate::wiki::e_mare;

const CUVANT: &str = "[A-Za-zĂÂÎȘȚăâîșțÁÉÍÓÚÜÖáéíóúüöÇçÑñ]+";
const PROPOZITIE: &str = r"(?<=[.!?…:])\s+|\n+";

fn re(t: &str) -> Regex {
    Regex::nou(t, 0).unwrap_or_else(|e| panic!("tiparul {}: {}", t, e.mesaj))
}

/// `c.translate(FARA_DIACRITICE)`: „ăâîșț ĂÂÎȘȚ” → „aaist AAIST”.
pub fn fara_diacritice(c: &str) -> String {
    c.chars()
        .map(|x| match x {
            'ă' | 'â' => 'a',
            'î' => 'i',
            'ș' => 's',
            'ț' => 't',
            'Ă' | 'Â' => 'A',
            'Î' => 'I',
            'Ș' => 'S',
            'Ț' => 'T',
            _ => x,
        })
        .collect()
}

/// `construieste(surse, minim, bucata)`: fiecare sursă e citită ca text (`\r\n`, `\r` → `\n`) pe bucăți de `bucata`
/// caractere (un cuvânt tăiat de marginea unei bucăți se numără ca două, ca la unealtă); cuvintele cu litere mici;
/// rămân cele cu cel puțin `minim` apariții.
pub fn construieste(surse: &[&str], minim: u64, bucata: usize) -> BTreeMap<String, u64> {
    let cuv = re(CUVANT);
    let mut n: BTreeMap<String, u64> = BTreeMap::new();
    for s in surse {
        let t: Vec<char> = s.replace("\r\n", "\n").replace('\r', "\n").chars().collect();
        for b in t.chunks(bucata.max(1)) {
            for m in cuv.finditer(b) {
                *n.entry(mici(&m.text(0, b).unwrap_or_default())).or_insert(0) += 1;
            }
        }
    }
    n.retain(|_, v| *v >= minim);
    n
}

/// Fișierul listei: `"".join(f"{c}\t{n}\n" for c, n in sorted(...))`, cu `\n` (pe Windows unealta scrie `\r\n`:
/// [`crate::cu_randuri`]).
pub fn scrie_lista(n: &BTreeMap<String, u64>) -> String {
    let mut s = String::new();
    for (c, v) in n {
        s.push_str(&format!("{}\t{}\n", c, v));
    }
    s
}

/// `str.splitlines()` din Python (separatorii: `\n \r \r\n \x0b \x0c \x1c \x1d \x1e \x85 \u2028 \u2029`).
pub fn splitlines(t: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = t.as_bytes();
    let (mut start, mut i) = (0, 0);
    while i < t.len() {
        let c = t[i..].chars().next().unwrap();
        let l = c.len_utf8();
        if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            out.push(&t[start..i]);
            i += l;
            if c == '\r' && b.get(i) == Some(&b'\n') {
                i += 1;
            }
            start = i;
        } else {
            i += l;
        }
    }
    if start < t.len() {
        out.push(&t[start..]);
    }
    out
}

/// Cuvintele cunoscute (`Cunoscute`): numărătorile și formele fără diacritice de cel puțin `raport` ori mai rare decât
/// cea mai deasă formă cu diacritice, care nu se socotesc cunoscute.
pub struct Cunoscute {
    pub numarate: BTreeMap<String, u64>,
    pub fara_diacritice_gresit: BTreeSet<String>,
}

impl Cunoscute {
    pub fn nou(numarate: BTreeMap<String, u64>, raport: u64) -> Cunoscute {
        let mut dese: BTreeMap<String, u64> = BTreeMap::new();
        for (c, &n) in &numarate {
            let f = fara_diacritice(c);
            if *c != f {
                let e = dese.entry(f).or_insert(0);
                *e = (*e).max(n);
            }
        }
        let gresit = numarate
            .iter()
            .filter(|(c, &n)| **c == fara_diacritice(c) && dese.get(*c).copied().unwrap_or(0) >= raport * n)
            .map(|(c, _)| c.clone())
            .collect();
        Cunoscute { numarate, fara_diacritice_gresit: gresit }
    }

    /// `cuvant in cunoscute`.
    pub fn contine(&self, c: &str) -> bool {
        self.numarate.contains_key(c) && !self.fara_diacritice_gresit.contains(c)
    }
}

/// `citeste_lista`: textul fișierului (citit ca text) → `Cunoscute` cu raportul 20. Eroare la un număr care nu e întreg.
pub fn citeste_lista(text: &str) -> Result<Cunoscute, String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut n = BTreeMap::new();
    for r in splitlines(&t) {
        if strip(r).is_empty() {
            continue;
        }
        let (c, v) = r.split_once('\t').unwrap_or((r, ""));
        let v = if v.is_empty() {
            1
        } else {
            let v = strip(v).replace('_', "");
            v.parse::<u64>().map_err(|_| format!("rândul „{}”: numărul nu e întreg", r))?
        };
        n.insert(String::from(c), v);
    }
    Ok(Cunoscute::nou(n, 20))
}

/// `citeste_exceptii`: rândurile nevide care nu încep cu `#`, cu `strip().lower()`.
pub fn citeste_exceptii(text: &str) -> BTreeSet<String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    splitlines(&t).into_iter().filter(|r| !strip(r).is_empty() && !r.starts_with('#')).map(|r| mici(strip(r))).collect()
}

/// Tiparele filtrului, compilate o dată.
pub struct Ortografie {
    cuvant: Regex,
    propozitie: Regex,
}

impl Default for Ortografie {
    fn default() -> Self {
        Self::nou()
    }
}

impl Ortografie {
    pub fn nou() -> Ortografie {
        Ortografie { cuvant: re(CUVANT), propozitie: re(PROPOZITIE) }
    }

    /// `necunoscute(text, cunoscute, exceptii)`: cuvintele necunoscute, în ordine, fără repetări (numele proprii —
    /// literă mare, nu primul în propoziție — se sar).
    pub fn necunoscute(&self, text: &str, cunoscute: &Cunoscute, exceptii: &BTreeSet<String>) -> Vec<String> {
        let mut gasite: Vec<String> = Vec::new();
        let t: Vec<char> = text.chars().collect();
        for p in self.propozitie.split(&t) {
            let p: Vec<char> = p.unwrap_or_default().chars().collect();
            for (i, m) in self.cuvant.finditer(&p).into_iter().enumerate() {
                let c = m.text(0, &p).unwrap_or_default();
                if i > 0 && c.chars().next().is_some_and(e_mare) {
                    continue;
                }
                let mic = mici(&c);
                if !cunoscute.contine(&mic) && !exceptii.contains(&mic) && !gasite.contains(&c) {
                    gasite.push(c);
                }
            }
        }
        gasite
    }
}
