//! `KGR1`, fișierul de greutăți al lui Kronos (`unelte/exporta_greutati.py`, din cod): doar citirea, cât trebuie ca
//! `start_f32.kgr` să fie verificat înainte să intre într-un pachet (forma, F32, numere finite).
//!
//! Formatul (little-endian): `KGR1`, `u32` versiunea (1), `u64` câte chei, `u64` câți tensori; fiecare cheie = text
//! (`u64` lungimea + UTF-8), `u32` felul (1 = `i64`, 2 = `f64`, 3 = text) și valoarea; fiecare tensor = numele (text),
//! `u32` câte dimensiuni, atâtea `u64`, `u32` felul (0 = F32, 1 = Q8_0) și `u64` locul în zona de date. Zona de date
//! începe la următorul multiplu de 32 după tabel; F32 = numerele la rând; Q8_0 (doar 2 dimensiuni) = pe fiecare rând,
//! pe fiecare bloc de 32 de coloane, 4 octeți scara + 32 de octeți.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::Json;
use crate::pyjson;

pub const MAGIC: &[u8; 4] = b"KGR1";
pub const VERSIUNE: u32 = 1;
const ALINIERE: usize = 32;
const BLOC_Q8: u64 = 32;
pub const F32: u32 = 0;
pub const Q8_0: u32 = 1;

/// Cheile care trebuie să fie la fel ca la startul pachetului vechi (`pachet_os_amestec.CHEI_FORMA`).
pub const CHEI_FORMA: [&str; 8] =
    ["arhitectura", "fel", "n_straturi", "n_capete", "n_emb", "context", "vocabular", "cap_legat"];

#[derive(Clone, Debug)]
pub struct Tensor {
    pub nume: String,
    pub forma: Vec<u64>,
    pub fel: u32,
    /// Octeții tensorului în fișier (început, lungime).
    pub loc: (usize, usize),
}

#[derive(Clone, Debug)]
pub struct Kgr {
    /// Cheile în ordinea din fișier, ca valori JSON (`Int`, `Real`, `Text`).
    pub chei: Vec<(String, Json)>,
    pub tensori: Vec<Tensor>,
    /// Unde începe zona de date (multiplu de 32).
    pub inceput_date: usize,
}

struct Cit<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Cit<'a> {
    fn ia(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.b.get(self.p..self.p.checked_add(n).ok_or("KGR1: prea mare")?).ok_or("KGR1: fișierul se termină prea devreme")?;
        self.p += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.ia(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.ia(8)?.try_into().unwrap()))
    }
    fn text(&mut self) -> Result<String, String> {
        let n = usize::try_from(self.u64()?).map_err(|_| "KGR1: text prea lung")?;
        let s = self.ia(n)?;
        core::str::from_utf8(s).map(String::from).map_err(|_| String::from("KGR1: text care nu e UTF-8"))
    }
}

impl Kgr {
    pub fn citeste(b: &[u8]) -> Result<Kgr, String> {
        Kgr::citeste_antet(b, b.len() as u64)
    }

    /// Doar cheile și tabelul tensorilor: `b` = începutul fișierului (cel puțin până la capătul tabelului),
    /// `lungime` = mărimea întregului fișier (tensorii sunt verificați față de ea, nu față de `b`).
    pub fn citeste_antet(b: &[u8], lungime: u64) -> Result<Kgr, String> {
        if b.get(..4) != Some(&MAGIC[..]) {
            return Err(String::from("nu e un fișier KGR1"));
        }
        let mut c = Cit { b, p: 4 };
        let v = c.u32()?;
        if v != VERSIUNE {
            return Err(format!("KGR1: versiunea {}; știu doar {}", v, VERSIUNE));
        }
        let (n_chei, n_tensori) = (c.u64()?, c.u64()?);
        let mut chei = Vec::new();
        for _ in 0..n_chei {
            let k = c.text()?;
            let val = match c.u32()? {
                1 => Json::Int(c.u64()? as i64),
                2 => Json::Real(f64::from_bits(c.u64()?)),
                3 => Json::Text(c.text()?),
                f => return Err(format!("KGR1: cheia {} are felul necunoscut {}", k, f)),
            };
            if let Some(p) = chei.iter_mut().find(|(x, _): &&mut (String, Json)| *x == k) {
                p.1 = val; // ca un dicționar Python: aceeași cheie de două ori = ultima valoare, pe locul primei
            } else {
                chei.push((k, val));
            }
        }
        let mut lista = Vec::new();
        for _ in 0..n_tensori {
            let nume = c.text()?;
            let nd = c.u32()?;
            let mut forma = Vec::new();
            for _ in 0..nd {
                forma.push(c.u64()?);
            }
            let fel = c.u32()?;
            let loc = c.u64()?;
            lista.push((nume, forma, fel, loc));
        }
        let start = c.p + (ALINIERE - c.p % ALINIERE) % ALINIERE;
        let mut tensori: Vec<Tensor> = Vec::new();
        for (nume, forma, fel, loc) in lista {
            let n: u64 = forma.iter().try_fold(1u64, |a, &x| a.checked_mul(x)).ok_or("KGR1: formă prea mare")?;
            let lung = match fel {
                F32 => n.checked_mul(4),
                Q8_0 => {
                    if forma.len() != 2 {
                        return Err(format!("KGR1: tensorul Q8_0 {} nu are 2 dimensiuni", nume));
                    }
                    forma[0].checked_mul(forma[1] / BLOC_Q8).and_then(|x| x.checked_mul(4 + BLOC_Q8))
                }
                f => return Err(format!("KGR1: tensorul {} are felul necunoscut {}", nume, f)),
            }
            .ok_or("KGR1: tensor prea mare")?;
            let inceput = (start as u64).checked_add(loc).ok_or("KGR1: loc prea mare")?;
            let sfarsit = inceput.checked_add(lung).ok_or("KGR1: loc prea mare")?;
            if sfarsit > lungime {
                return Err(format!("KGR1: tensorul {} iese din fișier", nume));
            }
            let t = Tensor { nume, forma, fel, loc: (inceput as usize, lung as usize) };
            if let Some(x) = tensori.iter_mut().find(|x| x.nume == t.nume) {
                *x = t;
            } else {
                tensori.push(t);
            }
        }
        Ok(Kgr { chei, tensori, inceput_date: start })
    }

    pub fn cheie(&self, k: &str) -> Option<&Json> {
        self.chei.iter().find(|(x, _)| x == k).map(|(_, v)| v)
    }
}

/// `verifica_start` din `pachet_os_a2.py`: câți tensori, toți F32, numele celor cu numere nefinite, câți parametri.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub tensori: usize,
    pub toti_f32: bool,
    pub nefiniti: Vec<String>,
    pub parametri: u64,
}

impl Start {
    pub fn ok(&self) -> bool {
        self.toti_f32 && self.nefiniti.is_empty()
    }
}

pub fn verifica_start(fisier: &[u8]) -> Result<Start, String> {
    let k = Kgr::citeste(fisier)?;
    let mut s = Start { tensori: k.tensori.len(), toti_f32: true, nefiniti: Vec::new(), parametri: 0 };
    for t in &k.tensori {
        if t.fel != F32 {
            s.toti_f32 = false;
            continue;
        }
        s.parametri += t.forma.iter().product::<u64>();
        let date = &fisier[t.loc.0..t.loc.0 + t.loc.1];
        if date.chunks_exact(4).any(|x| !f32::from_le_bytes(x.try_into().unwrap()).is_finite()) {
            s.nefiniti.push(t.nume.clone());
        }
    }
    Ok(s)
}

/// `repr` din Python pentru o listă de texte (`['a', 'b']`).
pub fn repr_lista_texte(xs: &[&str]) -> String {
    let mut s = String::from("[");
    for (i, x) in xs.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&repr_text(x));
    }
    s.push(']');
    s
}

/// `repr(s)` din Python pentru un text (ghilimele simple, afară de textele cu `'` și fără `"`).
pub fn repr_text(t: &str) -> String {
    let q = if t.contains('\'') && !t.contains('"') { '"' } else { '\'' };
    let mut s = String::new();
    s.push(q);
    for c in t.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if c == q => {
                s.push('\\');
                s.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => s.push_str(&format!("\\x{:02x}", c as u32)),
            c => s.push(c),
        }
    }
    s.push(q);
    s
}

fn repr_forma(f: &[u64]) -> String {
    let v: Vec<String> = f.iter().map(|x| format!("{}", x)).collect();
    format!("[{}]", v.join(", "))
}

/// `compara_forma(forma_kgr(nou), forma_kgr(vechi))` din `pachet_os_amestec.py`: lista diferențelor (goală = aceeași
/// formă). Singura deosebire: Python scrie diferențele de formă ale tensorilor în ordinea unei mulțimi (alta la fiecare
/// pornire); aici sunt în ordinea tensorilor din startul vechi.
pub fn compara_forma(nou: &Kgr, vechi: &Kgr) -> Vec<String> {
    let mut dif = Vec::new();
    let nul = Json::Nul;
    for k in CHEI_FORMA {
        let (a, b) = (nou.cheie(k).unwrap_or(&nul), vechi.cheie(k).unwrap_or(&nul));
        if !pyjson::egal_python(a, b) {
            dif.push(format!("cheia {}: {} ≠ {}", k, pyjson::str_python(a), pyjson::str_python(b)));
        }
    }
    let are = |k: &Kgr, n: &str| k.tensori.iter().any(|t| t.nume == n);
    let mut lipsa: Vec<&str> = vechi.tensori.iter().filter(|t| !are(nou, &t.nume)).map(|t| t.nume.as_str()).collect();
    let mut plus: Vec<&str> = nou.tensori.iter().filter(|t| !are(vechi, &t.nume)).map(|t| t.nume.as_str()).collect();
    lipsa.sort();
    plus.sort();
    if !lipsa.is_empty() {
        dif.push(format!("lipsesc tensorii {}", repr_lista_texte(&lipsa)));
    }
    if !plus.is_empty() {
        dif.push(format!("tensori în plus {}", repr_lista_texte(&plus)));
    }
    for tv in &vechi.tensori {
        if let Some(tn) = nou.tensori.iter().find(|t| t.nume == tv.nume) {
            if tn.forma != tv.forma {
                dif.push(format!("{}: {} ≠ {}", tv.nume, repr_forma(&tn.forma), repr_forma(&tv.forma)));
            }
        }
    }
    let ordine = |k: &Kgr| -> Vec<String> { k.tensori.iter().map(|t| t.nume.clone()).collect() };
    if ordine(nou) != ordine(vechi) && lipsa.is_empty() && plus.is_empty() {
        dif.push(String::from("ordinea tensorilor diferă"));
    }
    let kronos = |k: &Kgr| -> Vec<String> {
        k.chei.iter().filter(|(x, _)| x.starts_with("kronos.")).map(|(x, _)| x.clone()).collect()
    };
    let (kn, kv) = (kronos(nou), kronos(vechi));
    let mut lip: Vec<&str> = kv.iter().filter(|x| !kn.contains(x)).map(|x| x.as_str()).collect();
    lip.sort();
    lip.dedup();
    if !lip.is_empty() {
        dif.push(format!("lipsesc cheile {}", repr_lista_texte(&lip)));
    }
    dif
}
