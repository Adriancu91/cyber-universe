//! Antrenarea tokenizerului din tabelul de frecvențe (veriga 6, Î14; `module/tokenizer_bpe.antreneaza_din_frecvente`
//! din Kronos, scrisă din nou, din cod), în cele două variante **reproductibile** propuse lui Kronos:
//! (a) frecvențe reale, cu bucățile atinse de o lipire parcurse **în ordine crescătoare** (`sorted(unde.pop(…))`);
//! (b) frecvențe **întregi** (acolo ordinea nu contează: adunările întregi sunt exacte).
//! Varianta de azi (frecvențe reale, ordinea internă a unui `set` CPython) nu se poate reface în afara lui Python
//! (FORMAT.md §19, Î14): din ea, crate-ul dă (a).
//!
//! Pașii: bucățile ca octeți UTF-8; pentru „ws” bucățile doar din cifre ASCII ies, iar lipirile fixe ale numerelor
//! (`imbinari_numere`, 1.100) sunt primele; pentru „cod” bucățile doar din spații / doar din tab-uri ies, lipirile fixe
//! ale spațiilor (`imbinari_spatii`, 22) sunt primele și nu se mai învață a doua oară; apoi, cât timp mai e loc, perechea
//! cu frecvența cea mai mare (la egalitate, perechea cea mai mică) se lipește, cu intrările vechi din coadă sărite
//! (`-n != perechi[p]`, comparat exact).

use alloc::collections::{BTreeMap, BTreeSet, BinaryHeap};
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// Regulile tokenizerului (`reguli` din Kronos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reguli {
    Gpt2,
    Ws,
    Cod,
}

/// Un număr de frecvență: `f64` (varianta a) sau `i64` (varianta b).
pub trait Numar: Copy + PartialOrd + PartialEq {
    fn zero() -> Self;
    fn plus(self, o: Self) -> Self;
    fn minus(self, o: Self) -> Self;
    fn neg(self) -> Self;
}

impl Numar for f64 {
    fn zero() -> Self {
        0.0
    }
    fn plus(self, o: Self) -> Self {
        self + o
    }
    fn minus(self, o: Self) -> Self {
        self - o
    }
    fn neg(self) -> Self {
        -self
    }
}

impl Numar for i64 {
    fn zero() -> Self {
        0
    }
    fn plus(self, o: Self) -> Self {
        self + o
    }
    fn minus(self, o: Self) -> Self {
        self - o
    }
    fn neg(self) -> Self {
        -self
    }
}

/// `imbinari_numere()`: „00”–„99”, apoi „000”–„999”.
pub fn imbinari_numere() -> Vec<(u32, u32)> {
    let c: Vec<u32> = (b'0'..=b'9').map(|x| x as u32).collect();
    let mut v = Vec::new();
    for &a in &c {
        for &b in &c {
            v.push((a, b));
        }
    }
    for k in 0..100 {
        for &x in &c {
            v.push((256 + k, x));
        }
    }
    v
}

/// `imbinari_spatii()`: 2–16 spații, apoi 2–8 tab-uri.
pub fn imbinari_spatii() -> Vec<(u32, u32)> {
    let mut v = alloc::vec![(32, 32)];
    for k in 0..14 {
        v.push((256 + k, 32));
    }
    let t0 = 256 + v.len() as u32;
    v.push((9, 9));
    for k in 0..6 {
        v.push((t0 + k, 9));
    }
    v
}

fn imbina(s: &[u32], p: (u32, u32), nou: u32) -> Vec<u32> {
    let mut r = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if i + 1 < s.len() && s[i] == p.0 && s[i + 1] == p.1 {
            r.push(nou);
            i += 2;
        } else {
            r.push(s[i]);
            i += 1;
        }
    }
    r
}

struct Intrare<N: Numar> {
    minus_n: N,
    p: (u32, u32),
}

impl<N: Numar> PartialEq for Intrare<N> {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl<N: Numar> Eq for Intrare<N> {}
impl<N: Numar> PartialOrd for Intrare<N> {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl<N: Numar> Ord for Intrare<N> {
    /// Ordinea inversă a tuplului Python `(-n, p)`, ca `BinaryHeap` (cel mai mare întâi) să dea cel mai mic tuplu.
    fn cmp(&self, o: &Self) -> Ordering {
        let a = self.minus_n.partial_cmp(&o.minus_n).unwrap_or(Ordering::Equal).then(self.p.cmp(&o.p));
        a.reverse()
    }
}

/// `antreneaza_din_frecvente(frecvente, marime, speciale, reguli).imbinari`, cu bucățile atinse parcurse în ordine.
/// `frecvente` = bucățile în ordinea dicționarului. `speciale` = câte simboluri speciale (de obicei 1).
pub fn antreneaza<N: Numar>(frecvente: &[(String, N)], marime: usize, speciale: usize, reguli: Reguli)
    -> Result<Vec<(u32, u32)>, String> {
    let fixe = match reguli {
        Reguli::Ws => imbinari_numere(),
        Reguli::Cod => imbinari_spatii(),
        Reguli::Gpt2 => Vec::new(),
    };
    let numar_imbinari = marime as i64 - 256 - speciale as i64;
    if numar_imbinari < fixe.len() as i64 {
        return Err(alloc::format!("marime trebuie să fie cel puțin {}", 256 + fixe.len() + speciale));
    }
    let numar_imbinari = numar_imbinari as usize;
    let pastrat = |b: &str| match reguli {
        Reguli::Ws => !(!b.is_empty() && b.bytes().all(|c| c.is_ascii_digit())),
        Reguli::Cod => !(!b.is_empty() && (b.bytes().all(|c| c == b' ') || b.bytes().all(|c| c == b'\t'))),
        Reguli::Gpt2 => true,
    };
    let deja: BTreeSet<(u32, u32)> = if reguli == Reguli::Cod { fixe.iter().copied().collect() } else { BTreeSet::new() };
    let tabel: Vec<&(String, N)> = frecvente.iter().filter(|(b, _)| pastrat(b)).collect();
    let mut cuvinte: Vec<Vec<u32>> = tabel.iter().map(|(b, _)| b.bytes().map(|x| x as u32).collect()).collect();
    let numar: Vec<N> = tabel.iter().map(|(_, n)| *n).collect();

    let mut perechi: BTreeMap<(u32, u32), N> = BTreeMap::new();
    let mut unde: BTreeMap<(u32, u32), BTreeSet<usize>> = BTreeMap::new();
    for (i, c) in cuvinte.iter().enumerate() {
        for w in c.windows(2) {
            let p = (w[0], w[1]);
            let e = perechi.entry(p).or_insert(N::zero());
            *e = e.plus(numar[i]);
            unde.entry(p).or_default().insert(i);
        }
    }
    let mut coada: BinaryHeap<Intrare<N>> = perechi.iter().map(|(p, n)| Intrare { minus_n: n.neg(), p: *p }).collect();
    let mut imbinari = fixe;
    while imbinari.len() < numar_imbinari {
        let Some(Intrare { minus_n, p: pereche }) = coada.pop() else { break };
        let acum = perechi.get(&pereche).copied().unwrap_or(N::zero());
        if minus_n == N::zero() || minus_n.neg() != acum || deja.contains(&pereche) {
            continue;
        }
        let nou = 256 + imbinari.len() as u32;
        imbinari.push(pereche);
        let mut atinse: BTreeSet<(u32, u32)> = BTreeSet::new();
        for i in unde.remove(&pereche).unwrap_or_default() {
            for w in cuvinte[i].windows(2) {
                let p = (w[0], w[1]);
                let e = perechi.entry(p).or_insert(N::zero());
                *e = e.minus(numar[i]);
                atinse.insert(p);
            }
            cuvinte[i] = imbina(&cuvinte[i], pereche, nou);
            for w in cuvinte[i].windows(2) {
                let p = (w[0], w[1]);
                let e = perechi.entry(p).or_insert(N::zero());
                *e = e.plus(numar[i]);
                unde.entry(p).or_default().insert(i);
                atinse.insert(p);
            }
        }
        for p in atinse {
            let n = perechi[&p];
            if n > N::zero() {
                coada.push(Intrare { minus_n: n.neg(), p });
            }
        }
    }
    Ok(imbinari)
}

/// Lipirile ca text („a,b;c,d;…”), pentru sume.
pub fn text_imbinari(v: &[(u32, u32)]) -> String {
    let mut s = String::new();
    for (i, (a, b)) in v.iter().enumerate() {
        if i > 0 {
            s.push(';');
        }
        s.push_str(&alloc::format!("{},{}", a, b));
    }
    s
}
