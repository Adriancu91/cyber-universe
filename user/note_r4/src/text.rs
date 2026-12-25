//! Textele lui `scurgeri.py`: `normal()` (ș/ț cu virgulă, `str.lower()`, `\s+` → un spațiu), amprentele de 64 de biți
//! ale bucăților de 50 de caractere și tăierea fișierelor de antrenare în bucăți, ca `bucati_txt` / `bucati_jsonl`
//! (citire în mod text: UTF-8 cu `errors="replace"`, capetele de rând `\r\n` și `\r` făcute `\n`).

use alloc::string::String;
use alloc::vec::Vec;

use crate::json::V;
use crate::litere::{CU_LITERA, IGNORABILE, MICI};
use crate::py::spatiu;

pub const LUNGIME: usize = 50;
pub const BAZA: u64 = 1_000_003;

fn in_tabel(t: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    let i = t.partition_point(|&(_, b)| b < c);
    t.get(i).is_some_and(|&(a, _)| a <= c)
}

/// `SEDILA`: ş Ş ţ Ţ (cu sedilă) → ș Ș ț Ț (cu virgulă).
pub fn sedila(c: char) -> char {
    match c {
        'ş' => 'ș',
        'Ş' => 'Ș',
        'ţ' => 'ț',
        'Ţ' => 'Ț',
        c => c,
    }
}

fn mica(c: char, r: &mut String) {
    if c == '\u{130}' {
        r.push_str("i\u{307}");
        return;
    }
    let cp = c as u32;
    match MICI.binary_search_by_key(&cp, |&(a, _)| a) {
        Ok(i) => r.push(char::from_u32(MICI[i].1).unwrap()),
        Err(_) => r.push(c),
    }
}

/// `str.lower()` al lui Python 3.12 (Unicode 15.0), cu sigma finală: Σ devine ς dacă înaintea ei (sărind peste
/// caracterele ignorabile) e un caracter „cu literă” și după ea (sărind la fel) nu e niciunul.
pub fn lower(s: &str) -> String {
    let mut r = String::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        if c != 'Σ' {
            mica(c, &mut r);
            continue;
        }
        let inainte = s[..i].chars().rev().find(|&x| !in_tabel(IGNORABILE, x));
        let mut finala = inainte.is_some_and(|x| in_tabel(CU_LITERA, x));
        if finala {
            let dupa = s[i + c.len_utf8()..].chars().find(|&x| !in_tabel(IGNORABILE, x));
            finala = dupa.is_none_or(|x| !in_tabel(CU_LITERA, x));
        }
        r.push(if finala { 'ς' } else { 'σ' });
    }
    r
}

/// `normal(text)`: `_SPATII.sub(" ", text.translate(SEDILA).lower())`, cu `\s+` al modulului `re`.
pub fn normal(text: &str) -> String {
    let t: String = text.chars().map(sedila).collect();
    let mic = lower(&t);
    let mut r = String::with_capacity(mic.len());
    let mut in_spatiu = false;
    for c in mic.chars() {
        if spatiu(c) {
            if !in_spatiu {
                r.push(' ');
            }
            in_spatiu = true;
        } else {
            r.push(c);
            in_spatiu = false;
        }
    }
    r
}

/// `amprente(text)`: pentru fiecare fereastră de 50 de caractere, Σ (cod + 1)·BAZA^(49−k), pe 64 de biți (cu depășire).
pub fn amprente(text: &str) -> Vec<u64> {
    let x: Vec<u64> = text.chars().map(|c| c as u64 + 1).collect();
    if x.len() < LUNGIME {
        return Vec::new();
    }
    let n = x.len() - LUNGIME + 1;
    // Prima fereastră pe rând (Horner), apoi fereastra glisantă: scoatem primul caracter (·BAZA^49), înmulțim, adăugăm
    // următorul. Totul modulo 2^64, deci exact aceeași valoare ca formula cu 50 de înmulțiri.
    let mut sus: u64 = 1;
    for _ in 0..LUNGIME - 1 {
        sus = sus.wrapping_mul(BAZA);
    }
    let mut h = Vec::with_capacity(n);
    let mut v: u64 = 0;
    for &c in &x[..LUNGIME] {
        v = v.wrapping_mul(BAZA).wrapping_add(c);
    }
    h.push(v);
    for i in 1..n {
        v = v.wrapping_sub(x[i - 1].wrapping_mul(sus)).wrapping_mul(BAZA).wrapping_add(x[i + LUNGIME - 1]);
        h.push(v);
    }
    h
}

/// `np.unique(amprente(normal(t)))`: amprentele unice, crescător.
pub fn amprente_unice(t: &str) -> Vec<u64> {
    let mut a = amprente(&normal(t));
    a.sort_unstable();
    a.dedup();
    a
}

/// Citirea în mod text, pe bucăți de octeți: UTF-8 cu înlocuire (U+FFFD pentru fiecare bucată stricată, ca Python și ca
/// `String::from_utf8_lossy`), `\r\n` și `\r` → `\n`. Ține la capăt ce nu se poate hotărî încă (o secvență UTF-8
/// neterminată, un `\r`).
#[derive(Default)]
pub struct CititorText {
    rest: Vec<u8>,
    cr: bool,
}

fn neterminat(b: &[u8]) -> usize {
    // Cel mai lung capăt (≤ 3 octeți) care e începutul valid al unei secvențe UTF-8.
    for k in (1..=core::cmp::min(3, b.len())).rev() {
        let s = &b[b.len() - k..];
        let lung = match s[0] {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => continue,
        };
        if k >= lung {
            continue;
        }
        let bun2 = |a: u8, x: u8| match a {
            0xE0 => (0xA0..=0xBF).contains(&x),
            0xED => (0x80..=0x9F).contains(&x),
            0xF0 => (0x90..=0xBF).contains(&x),
            0xF4 => (0x80..=0x8F).contains(&x),
            _ => (0x80..=0xBF).contains(&x),
        };
        if k >= 2 && !bun2(s[0], s[1]) {
            continue;
        }
        if k >= 3 && !(0x80..=0xBF).contains(&s[2]) {
            continue;
        }
        return k;
    }
    0
}

impl CititorText {
    /// Adaugă octeți; întoarce textul hotărât până acum.
    pub fn adauga(&mut self, b: &[u8], gata: bool) -> String {
        self.rest.extend_from_slice(b);
        let tine = if gata { 0 } else { neterminat(&self.rest) };
        let pana = self.rest.len() - tine;
        let bucata = String::from_utf8_lossy(&self.rest[..pana]).into_owned();
        self.rest.drain(..pana);
        let mut r = String::with_capacity(bucata.len());
        for c in bucata.chars() {
            if self.cr {
                self.cr = false;
                r.push('\n');
                if c == '\n' {
                    continue;
                }
            }
            if c == '\r' {
                self.cr = true;
            } else {
                r.push(c);
            }
        }
        if gata && self.cr {
            self.cr = false;
            r.push('\n');
        }
        r
    }
}

/// `bucati_txt`: bucăți de câte `caractere` caractere citite, fiecare cu ultimele 49 de caractere ale bucății dinainte
/// în față; la sfârșit, încă o dată ultimele 49 (ca programul Python). Primește textul pe bucăți, oricât de mari.
pub struct TaietorTxt {
    /// `caractere` al lui Python: 0 = nu se citește nimic; negativ = tot fișierul dintr-o citire.
    caractere: i64,
    cititor: CititorText,
    nou: String,
    n_nou: usize,
    rest: String,
}

impl TaietorTxt {
    pub fn nou(caractere: i64) -> Self {
        TaietorTxt { caractere, cititor: CititorText::default(), nou: String::new(), n_nou: 0, rest: String::new() }
    }

    fn da(&mut self, f: &mut dyn FnMut(&str)) {
        let mut bucata = core::mem::take(&mut self.rest);
        bucata.push_str(&self.nou);
        self.nou.clear();
        self.n_nou = 0;
        f(&bucata);
        let n = bucata.chars().count();
        let sari = n.saturating_sub(LUNGIME - 1);
        self.rest = bucata.chars().skip(sari).collect();
    }

    fn pune(&mut self, t: &str, f: &mut dyn FnMut(&str)) {
        for c in t.chars() {
            self.nou.push(c);
            self.n_nou += 1;
            if self.n_nou as i64 == self.caractere {
                self.da(f);
            }
        }
    }

    pub fn adauga(&mut self, b: &[u8], f: &mut dyn FnMut(&str)) {
        if self.caractere == 0 {
            return;
        }
        let t = self.cititor.adauga(b, false);
        self.pune(&t, f);
    }

    pub fn gata(mut self, f: &mut dyn FnMut(&str)) {
        if self.caractere == 0 {
            return;
        }
        let t = self.cititor.adauga(&[], true);
        self.pune(&t, f);
        if self.n_nou > 0 {
            self.da(f);
        }
        if !self.rest.is_empty() {
            f(&self.rest);
        }
    }
}

/// `bucati_jsonl`: pe fiecare rând JSON (rândurile care nu se citesc se sar), valorile text de la primul nivel al unui
/// dicționar, lipite cu `\n`; o bucată se dă când are cel puțin `caractere` caractere, plus restul la sfârșit.
pub struct TaietorJsonl {
    caractere: i64,
    cititor: CititorText,
    rand: String,
    strans: Vec<String>,
    marime: usize,
}

impl TaietorJsonl {
    pub fn nou(caractere: i64) -> Self {
        TaietorJsonl { caractere, cititor: CititorText::default(), rand: String::new(), strans: Vec::new(), marime: 0 }
    }

    fn un_rand(&mut self, f: &mut dyn FnMut(&str)) -> Result<(), crate::Eroare> {
        let r = core::mem::take(&mut self.rand);
        match crate::json::loads(&r) {
            Ok(V::Obiect(o)) => {
                for (_, v) in o {
                    if let V::Text(s) = v {
                        self.marime += s.chars().count();
                        self.strans.push(s);
                    }
                }
            }
            Ok(_) => {}
            Err(crate::Eroare::Python("JSONDecodeError")) => return Ok(()),
            Err(e) => return Err(e),
        }
        if self.marime as i64 >= self.caractere {
            f(&self.strans.join("\n"));
            self.strans.clear();
            self.marime = 0;
        }
        Ok(())
    }

    fn pune(&mut self, t: &str, f: &mut dyn FnMut(&str)) -> Result<(), crate::Eroare> {
        let mut rest = t;
        while let Some(p) = rest.find('\n') {
            self.rand.push_str(&rest[..=p]);
            rest = &rest[p + 1..];
            self.un_rand(f)?;
        }
        self.rand.push_str(rest);
        Ok(())
    }

    pub fn adauga(&mut self, b: &[u8], f: &mut dyn FnMut(&str)) -> Result<(), crate::Eroare> {
        let t = self.cititor.adauga(b, false);
        self.pune(&t, f)
    }

    pub fn gata(mut self, f: &mut dyn FnMut(&str)) -> Result<(), crate::Eroare> {
        let t = self.cititor.adauga(&[], true);
        self.pune(&t, f)?;
        if !self.rand.is_empty() {
            self.un_rand(f)?;
        }
        if !self.strans.is_empty() {
            f(&self.strans.join("\n"));
        }
        Ok(())
    }
}
