//! `ferestre.bin`, formatul KFE1 versiunea 1 (FORMAT.md §2): scriere și citire, totul little-endian.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const MAGIC: &[u8; 4] = b"KFE1";
pub const VERSIUNE: u32 = 1;

/// Antetul și lista de ferestre.
#[derive(Clone, Debug, PartialEq)]
pub struct Ferestre {
    pub pasi: u64,
    pub adunare: u32,
    pub lot: u32,
    pub context: u32,
    pub k: u32,
    pub nume_grupe: Vec<String>,
    pub inceputuri: Vec<i64>,
    pub grupe: Vec<u8>,
}

impl Ferestre {
    /// Numărul de ferestre cerut de antet: pași × adunare × lot.
    pub fn numar(&self) -> Option<u64> {
        self.pasi.checked_mul(self.adunare as u64)?.checked_mul(self.lot as u64)
    }

    /// Fișierul, octet cu octet.
    pub fn scrie(&self) -> Result<Vec<u8>, String> {
        let n = self.numar().ok_or("pași × adunare × lot nu încape pe 64 de biți")?;
        if self.inceputuri.len() as u64 != n || self.grupe.len() as u64 != n {
            return Err(String::from("numărul de ferestre nu se potrivește cu pași × adunare × lot"));
        }
        let ng = u32::try_from(self.nume_grupe.len()).map_err(|_| String::from("prea multe grupe"))?;
        let nume: usize = self.nume_grupe.iter().map(|g| 4 + g.len()).sum();
        let mut b = Vec::with_capacity(36 + nume + 9 * n as usize);
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&VERSIUNE.to_le_bytes());
        b.extend_from_slice(&self.pasi.to_le_bytes());
        for x in [self.adunare, self.lot, self.context, self.k, ng] {
            b.extend_from_slice(&x.to_le_bytes());
        }
        for g in &self.nume_grupe {
            let l = u32::try_from(g.len()).map_err(|_| String::from("nume de grupă prea lung"))?;
            b.extend_from_slice(&l.to_le_bytes());
            b.extend_from_slice(g.as_bytes());
        }
        for x in &self.inceputuri {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.extend_from_slice(&self.grupe);
        Ok(b)
    }

    /// Citirea, cu aceleași refuzuri ca `pachet_os.citeste_ferestre` (alt început, altă versiune, altă mărime) plus
    /// nume care nu sunt UTF-8.
    pub fn citeste(b: &[u8]) -> Result<Ferestre, String> {
        let u32_la = |p: usize| -> Result<u32, String> {
            b.get(p..p + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])).ok_or_else(|| String::from("fișierul se termină în antet"))
        };
        if b.get(..4) != Some(MAGIC) {
            return Err(String::from("nu e ferestre.bin (KFE1)"));
        }
        let v = u32_la(4)?;
        if v != VERSIUNE {
            return Err(format!("versiunea {}", v));
        }
        let pasi = b.get(8..16).map(|x| u64::from_le_bytes(x.try_into().unwrap())).ok_or("fișierul se termină în antet")?;
        let (adunare, lot, context, k, ng) = (u32_la(16)?, u32_la(20)?, u32_la(24)?, u32_la(28)?, u32_la(32)?);
        let mut p = 36usize;
        let mut nume_grupe = Vec::new();
        for _ in 0..ng {
            let l = u32_la(p)? as usize;
            let s = b.get(p + 4..p + 4 + l).ok_or("fișierul se termină în numele grupelor")?;
            nume_grupe.push(String::from(core::str::from_utf8(s).map_err(|_| String::from("nume de grupă care nu e UTF-8"))?));
            p += 4 + l;
        }
        let n = pasi.checked_mul(adunare as u64).and_then(|x| x.checked_mul(lot as u64)).ok_or("antet prea mare")?;
        let n = usize::try_from(n).map_err(|_| String::from("antet prea mare"))?;
        if n.checked_mul(9).and_then(|x| x.checked_add(p)) != Some(b.len()) {
            return Err(String::from("mărimea nu se potrivește cu antetul"));
        }
        let inceputuri = b[p..p + 8 * n].chunks_exact(8).map(|x| i64::from_le_bytes(x.try_into().unwrap())).collect();
        let grupe = b[p + 8 * n..].to_vec();
        Ok(Ferestre { pasi, adunare, lot, context, k, nume_grupe, inceputuri, grupe })
    }
}
