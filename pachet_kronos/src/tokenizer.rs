//! Tokenizerul Kronos (BPE pe octeți, regulile „ws”), scris după descrierea din hub
//! `integrare/kronos/format_greutati.md` → „Tokenizerul” (FORMAT.md §10). Text → simboluri și înapoi, aceleași simboluri
//! ca `module/tokenizer_bpe.py` (`TokenizerBPE.codifica`), verificat în `tests/tokenizer.rs`.
//!
//! Doar regulile `ws` (versiunea 2), cele ale datelor W2. Regulile vechi `gpt2` și cele `cod` sunt refuzate.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{self, Json};
use crate::unicode_clase::{ALNUM, DECIMAL, SPATIU};

fn in_tabel(t: &[(u32, u32)], c: char) -> bool {
    let c = c as u32;
    let i = t.partition_point(|&(_, b)| b < c);
    i < t.len() && t[i].0 <= c
}

/// `str.isalnum()` din Python 3.12 (Unicode 15.0).
pub fn e_alnum(c: char) -> bool {
    in_tabel(&ALNUM, c)
}
/// `str.isdecimal()` (categoria Nd).
pub fn e_cifra(c: char) -> bool {
    in_tabel(&DECIMAL, c)
}
/// `str.isspace()`.
pub fn e_spatiu(c: char) -> bool {
    in_tabel(&SPATIU, c)
}
/// *literă*: alfanumeric, dar nu cifră zecimală (`_` nu e alfanumeric).
pub fn e_litera(c: char) -> bool {
    e_alnum(c) && !e_cifra(c)
}
/// *semn*: nici spațiu, nici alfanumeric (deci și `_`).
pub fn e_semn(c: char) -> bool {
    !e_spatiu(c) && !e_alnum(c)
}

/// Tăierea în bucăți (pre-tokenizarea `ws`): cele 6 variante, încercate în ordine la fiecare poziție. Întoarce capetele
/// bucăților, în octeți.
pub fn bucati(text: &str) -> Vec<(usize, usize)> {
    let c: Vec<(usize, char)> = text.char_indices().collect();
    let n = c.len();
    let oct = |i: usize| if i < n { c[i].0 } else { text.len() };
    let ch = |i: usize| c.get(i).map(|x| x.1);
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let lung_cat = |st: usize, f: &dyn Fn(char) -> bool| {
            let mut j = st;
            while j < n && f(c[j].1) {
                j += 1;
            }
            j
        };
        let mut capat = None;
        // 1. 's 'd 'm 't 'll 've 're
        if ch(i) == Some('\'') {
            match (ch(i + 1), ch(i + 2)) {
                (Some('s' | 'd' | 'm' | 't'), _) => capat = Some(i + 2),
                (Some('l'), Some('l')) | (Some('v'), Some('e')) | (Some('r'), Some('e')) => capat = Some(i + 3),
                _ => {}
            }
        }
        // 2. spațiu opțional + litere
        if capat.is_none() {
            let st = if ch(i) == Some(' ') && ch(i + 1).is_some_and(e_litera) { i + 1 } else { i };
            if ch(st).is_some_and(e_litera) {
                capat = Some(lung_cat(st, &e_litera));
            }
        }
        // 3. 1–3 cifre
        if capat.is_none() && ch(i).is_some_and(e_cifra) {
            let mut j = i;
            while j < n && j < i + 3 && e_cifra(c[j].1) {
                j += 1;
            }
            capat = Some(j);
        }
        // 4. spațiu opțional + semne
        if capat.is_none() {
            let st = if ch(i) == Some(' ') && ch(i + 1).is_some_and(e_semn) { i + 1 } else { i };
            if ch(st).is_some_and(e_semn) {
                capat = Some(lung_cat(st, &e_semn));
            }
        }
        // 5. și 6. spațiile: tot șirul la sfârșitul textului; altfel fără ultimul (dacă rămâne ceva), altfel unul
        if capat.is_none() {
            let e = lung_cat(i, &e_spatiu);
            capat = Some(if e == n || e - i < 2 { e } else { e - 1 });
        }
        let e = capat.unwrap();
        debug_assert!(e > i);
        out.push((oct(i), oct(e)));
        i = e;
    }
    out
}

/// Tokenizerul: lipirile și simbolurile speciale.
pub struct Tokenizer {
    imbinari: Vec<(u32, u32)>,
    rang: BTreeMap<(u32, u32), u32>,
    octeti: Vec<Vec<u8>>,
    speciale: Vec<(String, u32)>,
}

impl Tokenizer {
    /// Din lipiri și speciale (regulile `ws`): primele 1.100 de lipiri trebuie să fie cele fixe ale cifrelor.
    pub fn new(imbinari: Vec<(u32, u32)>, speciale: Vec<String>) -> Result<Self, String> {
        let mut fixe = Vec::with_capacity(1100);
        for a in b'0'..=b'9' {
            for b in b'0'..=b'9' {
                fixe.push((a as u32, b as u32));
            }
        }
        for k in 0..100u32 {
            for c in b'0'..=b'9' {
                fixe.push((256 + k, c as u32));
            }
        }
        if imbinari.len() < 1100 || imbinari[..1100] != fixe[..] {
            return Err(String::from("tokenizerul „ws” trebuie să înceapă cu lipirile fixe ale numerelor"));
        }
        let mut octeti: Vec<Vec<u8>> = (0..=255u8).map(|b| alloc::vec![b]).collect();
        let mut rang = BTreeMap::new();
        for (k, &(a, b)) in imbinari.iter().enumerate() {
            let nou = 256 + k;
            if a as usize >= nou || b as usize >= nou {
                return Err(format!("lipirea {} folosește un simbol care nu există încă", k));
            }
            let mut v = octeti[a as usize].clone();
            v.extend_from_slice(&octeti[b as usize]);
            octeti.push(v);
            rang.entry((a, b)).or_insert(k as u32);
        }
        let mut sp = Vec::new();
        for (j, s) in speciale.into_iter().enumerate() {
            octeti.push(s.as_bytes().to_vec());
            sp.push((s, (256 + imbinari.len() + j) as u32));
        }
        // cel mai lung text special se încearcă primul (ca `_taietor`: sortare stabilă după lungime, descrescător)
        sp.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
        Ok(Tokenizer { imbinari, rang, octeti, speciale: sp })
    }

    /// Din textul JSON al cheii `tokenizer.bpe` (sau al fișierului `bpe_16384.json`): `versiune` 2, `reguli` „ws”.
    pub fn din_json(text: &str) -> Result<Self, String> {
        let j = json::citeste(text)?;
        if j.cheie("versiune") != Some(&Json::Int(2)) || j.cheie("reguli") != Some(&Json::Text(String::from("ws"))) {
            return Err(String::from("tokenizerul nu are versiune 2 și reguli „ws”"));
        }
        let mut imb = Vec::new();
        match j.cheie("imbinari") {
            Some(Json::Lista(v)) => {
                for x in v {
                    match x {
                        Json::Lista(p) if p.len() == 2 => match (&p[0], &p[1]) {
                            (Json::Int(a), Json::Int(b)) if *a >= 0 && *b >= 0 && *a < 1 << 31 && *b < 1 << 31 => imb.push((*a as u32, *b as u32)),
                            _ => return Err(String::from("o lipire nu e o pereche de numere")),
                        },
                        _ => return Err(String::from("o lipire nu e o pereche")),
                    }
                }
            }
            _ => return Err(String::from("lipsesc „imbinari”")),
        }
        let mut sp = Vec::new();
        match j.cheie("speciale") {
            Some(Json::Lista(v)) => {
                for x in v {
                    match x {
                        Json::Text(s) if !s.is_empty() => sp.push(s.clone()),
                        _ => return Err(String::from("un simbol special nu e text")),
                    }
                }
            }
            None => {}
            _ => return Err(String::from("„speciale” nu e o listă")),
        }
        Self::new(imb, sp)
    }

    /// Textul JSON al tokenizerului dintr-un fișier KGR1 (cheia `tokenizer.bpe`).
    pub fn din_kgr1(b: &[u8]) -> Result<Self, String> {
        Self::din_json(&text_kgr1(b, "tokenizer.bpe")?)
    }

    /// Mărimea vocabularului: 256 + lipiri + speciale.
    pub fn marime(&self) -> usize {
        self.octeti.len()
    }

    pub fn imbinari(&self) -> &[(u32, u32)] {
        &self.imbinari
    }

    /// Octeții unui simbol.
    pub fn octeti(&self, s: u32) -> Option<&[u8]> {
        self.octeti.get(s as usize).map(|v| &v[..])
    }

    fn bucata(&self, b: &str, out: &mut Vec<u32>) {
        let o = b.as_bytes();
        // grupele de 1–3 cifre ASCII: direct
        if !o.is_empty() && o.len() <= 3 && o.iter().all(u8::is_ascii_digit) {
            let d: Vec<u32> = o.iter().map(|x| (x - b'0') as u32).collect();
            out.push(match d.len() {
                1 => o[0] as u32,
                2 => 256 + 10 * d[0] + d[1],
                _ => 356 + 100 * d[0] + 10 * d[1] + d[2],
            });
            return;
        }
        let mut s: Vec<u32> = o.iter().map(|&x| x as u32).collect();
        while s.len() > 1 {
            let mut cel_mai_bun: Option<(u32, (u32, u32))> = None;
            for w in s.windows(2) {
                if let Some(&r) = self.rang.get(&(w[0], w[1])) {
                    if cel_mai_bun.is_none_or(|(x, _)| r < x) {
                        cel_mai_bun = Some((r, (w[0], w[1])));
                    }
                }
            }
            let Some((r, (a, b2))) = cel_mai_bun else { break };
            let nou = 256 + r;
            let mut t = Vec::with_capacity(s.len());
            let mut i = 0;
            while i < s.len() {
                if i + 1 < s.len() && s[i] == a && s[i + 1] == b2 {
                    t.push(nou);
                    i += 2;
                } else {
                    t.push(s[i]);
                    i += 1;
                }
            }
            s = t;
        }
        out.extend_from_slice(&s);
    }

    fn fara_speciale(&self, text: &str, out: &mut Vec<u32>) {
        for (a, b) in bucati(text) {
            self.bucata(&text[a..b], out);
        }
    }

    /// Textul → simbolurile (ca `TokenizerBPE.codifica`: speciale tăiate întâi, oriunde în text).
    pub fn codifica(&self, text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        let mut rest = text;
        'afara: while !rest.is_empty() {
            // cea mai din stânga apariție a unui special; la același loc, cel mai lung
            let mut prima: Option<(usize, usize, u32)> = None;
            for (s, id) in &self.speciale {
                if let Some(p) = rest.find(s.as_str()) {
                    if prima.is_none_or(|(q, _, _)| p < q) {
                        prima = Some((p, s.len(), *id));
                    }
                }
            }
            match prima {
                Some((p, l, id)) => {
                    self.fara_speciale(&rest[..p], &mut out);
                    out.push(id);
                    rest = &rest[p + l..];
                }
                None => {
                    self.fara_speciale(rest, &mut out);
                    break 'afara;
                }
            }
        }
        out
    }

    /// Simbolurile → text (octeții puși la rând, citiți ca UTF-8 cu U+FFFD în locul celor greșiți).
    pub fn decodeaza(&self, s: &[u32]) -> Result<String, String> {
        let mut b = Vec::new();
        for &x in s {
            b.extend_from_slice(self.octeti(x).ok_or_else(|| format!("simbolul {} nu e în vocabular", x))?);
        }
        Ok(String::from_utf8_lossy(&b).into_owned())
    }
}

/// Valoarea text a unei chei dintr-un fișier KGR1 (`integrare/kronos/format_greutati.md` → „Fișierul”).
pub fn text_kgr1(b: &[u8], cheie: &str) -> Result<String, String> {
    let u32_la = |p: usize| b.get(p..p + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).ok_or_else(|| String::from("KGR1 scurt"));
    let u64_la = |p: usize| b.get(p..p + 8).map(|x| u64::from_le_bytes(x.try_into().unwrap())).ok_or_else(|| String::from("KGR1 scurt"));
    if b.get(..4) != Some(b"KGR1") || u32_la(4)? != 1 {
        return Err(String::from("nu e KGR1 versiunea 1"));
    }
    let n = u64_la(8)?;
    let mut p = 24usize;
    let text = |p: usize| -> Result<(String, usize), String> {
        let l = usize::try_from(u64_la(p)?).map_err(|_| String::from("KGR1: text prea lung"))?;
        let s = b.get(p + 8..p.checked_add(8 + l).ok_or("KGR1: text prea lung")?).ok_or("KGR1 scurt")?;
        Ok((String::from(core::str::from_utf8(s).map_err(|_| String::from("KGR1: text care nu e UTF-8"))?), p + 8 + l))
    };
    for _ in 0..n {
        let (k, q) = text(p)?;
        let fel = u32_la(q)?;
        p = q + 4;
        match fel {
            1 | 2 => p += 8,
            3 => {
                let (v, q) = text(p)?;
                if k == cheie {
                    return Ok(v);
                }
                p = q;
            }
            _ => return Err(format!("KGR1: felul {} al cheii {}", fel, k)),
        }
    }
    Err(format!("KGR1: lipsește cheia {}", cheie))
}
