//! `numara_taiat`: tabelul „memoriei numărate” **tăiat** (`MEMNUMv2`, formatul lui `e25-memoria`,
//! `echipa-25/e25-memoria/FORMAT.md`, „Versiunea 2”), făcut direct din pachet, **fără felii** (runda a treisprezecea,
//! FORMAT.md §33). Ce se numără e exact ce numără [`crate::numara`] (vederile ferestrelor, FORMAT.md §31).
//!
//! **Cum, cu memorie mărginită.** Contextul (c₁ … c_k), părintele lui (c₂ … c_k) și toți copiii lui au același simbol
//! **cel mai nou**, c_k = s[p − 1]. Deci, dacă împărțim pozițiile după intervale ale lui s[p − 1], fiecare interval are
//! numărătorile **întregi** (din tot pachetul) ale contextelor lui, la toate lungimile, cu părinți și copii cu tot:
//! tăierea „văzut o singură dată” (care cere totalul din tot pachetul) și tabloul `fii` se fac complet într-un interval.
//! Iar ordinea fișierului (după cheia întoarsă, cel mai nou simbol în biții de sus) e chiar ordinea intervalelor.
//! 1. O trecere de pregătire peste șir: unigramele și câte intrări (poziție × nivel) are fiecare simbol ca „cel mai nou”.
//! 2. Intervalele: simboluri la rând, cât să nu treacă de bugetul de intrări (un simbol singur mai mare primește
//!    intervalul lui).
//! 3. Pentru fiecare interval: o trecere peste șir care ia doar intrările lui (16 octeți fiecare), sortare, adunarea
//!    celor egale, tăierea, și cele 6 tablouri ale fiecărui nivel trimise **în ordine** la [`Tablouri`] (pe disc, în
//!    programul `numara_pachet --taiat`); la sfârșit se lipesc, cu SHA-256 socotit din mers ([`lipeste`] în memorie).
//!
//! Regulile tăierii sunt cele scrise în FORMAT.md-ul lui `e25-memoria` (citite de acolo, codul scris de noi):
//! `singur_de_la` L (contextele de lungime ≥ L cu totalul 1 scoase), `primele` k (urmările după număr descrescător, la
//! egalitate simbolul mai mic, apoi puse înapoi după simbol), `trepte` (codul pe 8 biți, treapta cea mai apropiată, la
//! egalitate cea de jos), `masa` (bitul 4: `tot` = totalul dinaintea tăierii „primele”); altfel `tot` = suma păstrată. Proba: același fișier la octet ca `numarari::uneste`
//! peste feliile lui [`crate::numara`] (`tests/numara_taiat.rs`).
//!
//! Fără `std`, fără dependențe.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::numara::{Param, Vederi, KMAX};
use crate::sha256::Sha256;

/// Semnătura tabelului v2.
pub const MAGIC2: &[u8; 8] = b"MEMNUMv2";
/// Octeții antetului dinaintea sumei.
pub const ANTET2: usize = 104;
/// De aici începe conținutul (acoperit de SHA-256).
pub const INCEPUT2: usize = ANTET2 + 32;

/// Tablourile unui nivel, în ordinea din fișier (`FII` lipsește la ultimul nivel).
pub const SIM: usize = 0;
/// `start`: u32 × (nctx + 1).
pub const START: usize = 1;
/// `tot`: u32 × nctx.
pub const TOT: usize = 2;
/// `fii`: u32 × (nctx + 1), doar pentru nivelurile < K.
pub const FII: usize = 3;
/// `urm`: u16 × npair.
pub const URM: usize = 4;
/// `cnt`: u32 × npair sau u8 × npair (trepte).
pub const CNT: usize = 5;

fn pad8(n: u64) -> u64 {
    (n + 7) & !7
}

/// Ce se taie (aceleași câmpuri ca `numarari::Taieri`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taieri {
    /// 0 = nimic; L = contextele de lungime ≥ L cu totalul 1 se scot.
    pub singur_de_la: u32,
    /// 0 = toate urmările; k = doar primele k.
    pub primele: u32,
    /// Numărătorile pe 8 biți, pe trepte.
    pub trepte: bool,
    /// „c reparat” (bitul 4, e25-memoria 24 dec 12:40): `tot` = totalul tuturor urmărilor de dinaintea tăierii
    /// „primele” (pe trepte, dacă e cazul), ca masa tăiată să treacă la coborâre.
    pub masa: bool,
}

impl Taieri {
    /// Din textul uneltei lui `e25-memoria`: „-” (nimic) sau de ex. „s3,p8,t”.
    pub fn din_text(s: &str) -> Result<Taieri, String> {
        let mut t = Taieri::default();
        if s == "-" {
            return Ok(t);
        }
        for p in s.split(',') {
            let (c, rest) = p.split_at(p.chars().next().map_or(0, |c| c.len_utf8()));
            match c {
                "s" => {
                    t.singur_de_la = rest.parse().map_err(|_| format!("„{}”: după s vine 1 … 4", p))?;
                    if !(1..=KMAX as u32).contains(&t.singur_de_la) {
                        return Err(format!("„{}”: după s vine 1 … 4", p));
                    }
                }
                "p" => {
                    t.primele = rest.parse().map_err(|_| format!("„{}”: după p vine un număr ≥ 1", p))?;
                    if t.primele == 0 {
                        return Err(format!("„{}”: după p vine un număr ≥ 1", p));
                    }
                }
                "t" if rest.is_empty() => t.trepte = true,
                "m" if rest.is_empty() => t.masa = true,
                _ => return Err(format!("tăiere necunoscută: „{}” (merg: -, sL, pK, t, m, despărțite de virgulă)", p)),
            }
        }
        Ok(t)
    }

    /// Steagurile din antet: biții 0–2 = `singur_de_la`, bitul 3 = trepte, bitul 4 = masa.
    pub fn steaguri(&self) -> u32 {
        self.singur_de_la | if self.trepte { 8 } else { 0 } | if self.masa { 16 } else { 0 }
    }
}

const fn trepte() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut c = 0;
    while c < 256 {
        if c < 16 {
            t[c] = c as u32 + 1;
        } else {
            let d = t[c - 1] >> 4;
            t[c] = t[c - 1] + if d == 0 { 1 } else { d };
        }
        c += 1;
    }
    t
}

/// Valoarea fiecărui cod pe 8 biți (FORMAT.md al lui `e25-memoria`, „Treptele”).
pub const TREPTE: [u32; 256] = trepte();

/// Codul treptei celei mai apropiate de `n` ≥ 1 (la egalitate, cea de jos; peste ultima treaptă, 255).
pub fn cod_treapta(n: u32) -> u8 {
    if n <= 16 {
        return n.max(1) as u8 - 1;
    }
    // cel mai mare c cu TREPTE[c] ≤ n
    let c = TREPTE.partition_point(|&x| x <= n) - 1;
    if c == 255 {
        return 255;
    }
    if n - TREPTE[c] <= TREPTE[c + 1] - n {
        c as u8
    } else {
        c as u8 + 1
    }
}

/// De unde se citesc simbolurile șirului (de pe disc în program, din memorie la probe).
pub trait Sir {
    /// Umple `out` cu simbolurile de la poziția `de_la`.
    fn citeste(&mut self, de_la: u64, out: &mut [u16]) -> Result<(), String>;
}

impl Sir for &[u16] {
    fn citeste(&mut self, de_la: u64, out: &mut [u16]) -> Result<(), String> {
        let a = de_la as usize;
        if a + out.len() > self.len() {
            return Err(String::from("citire în afara șirului"));
        }
        out.copy_from_slice(&self[a..a + out.len()]);
        Ok(())
    }
}

/// Unde merg tablourile: fiecare (nivel, tablou) primește octeții lui **în ordine**, bucată după bucată.
pub trait Tablouri {
    /// `nivel` = 1 … K, `tablou` = `SIM` … `CNT`.
    fn adauga(&mut self, nivel: usize, tablou: usize, octeti: &[u8]) -> Result<(), String>;
}

/// Tablourile ținute în memorie (probe, pachete mici).
#[derive(Clone, Debug, Default)]
pub struct InMemorie {
    /// `t[(nivel − 1) × 6 + tablou]`.
    pub t: Vec<Vec<u8>>,
}

impl Tablouri for InMemorie {
    fn adauga(&mut self, nivel: usize, tablou: usize, octeti: &[u8]) -> Result<(), String> {
        let i = (nivel - 1) * 6 + tablou;
        while self.t.len() <= i {
            self.t.push(Vec::new());
        }
        self.t[i].extend_from_slice(octeti);
        Ok(())
    }
}

/// Ce a ieșit: tot ce trebuie pentru antet și pentru lipirea tablourilor.
#[derive(Clone, Debug)]
pub struct Rezultat {
    pub v: u32,
    pub k: usize,
    pub taieri: Taieri,
    /// N = vederile numărate (suma unigramelor).
    pub n: u64,
    pub uni: Vec<u32>,
    /// Contextele și perechile păstrate, pe nivel.
    pub nctx: [u64; KMAX],
    pub npair: [u64; KMAX],
    /// Intervalele ultimului simbol [de la, până la), câte o trecere peste șir fiecare.
    pub intervale: Vec<(u32, u32)>,
    /// Intrările (poziție × nivel) din tot pachetul, pe nivel, și cele mai multe dintr-un interval (memoria: × 16 octeți).
    pub intrari: [u64; KMAX],
    pub varf_intrari: u64,
}

impl Rezultat {
    /// Câți octeți (fără completare) are tabloul `tablou` al nivelului `nivel`; 0 dacă nu există (`FII` la nivelul K).
    pub fn marime(&self, nivel: usize, tablou: usize) -> u64 {
        let (nc, np) = (self.nctx[nivel - 1], self.npair[nivel - 1]);
        match tablou {
            SIM => 2 * nc,
            START => 4 * (nc + 1),
            TOT => 4 * nc,
            FII if nivel < self.k => 4 * (nc + 1),
            FII => 0,
            URM => 2 * np,
            _ => {
                if self.taieri.trepte {
                    np
                } else {
                    4 * np
                }
            }
        }
    }

    /// Tablourile în ordinea din fișier: (nivel, tablou).
    pub fn ordine(&self) -> Vec<(usize, usize)> {
        let mut o = Vec::new();
        for nivel in 1..=self.k {
            for t in [SIM, START, TOT, FII, URM, CNT] {
                if t == FII && nivel == self.k {
                    continue;
                }
                o.push((nivel, t));
            }
        }
        o
    }

    /// Lungimea fișierului.
    pub fn octeti_fisier(&self) -> u64 {
        let mut p = INCEPUT2 as u64 + pad8(4 * self.v as u64);
        for (nivel, t) in self.ordine() {
            p += pad8(self.marime(nivel, t));
        }
        p
    }

    /// `uni` cu completarea (primii octeți ai conținutului).
    pub fn uni_octeti(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(pad8(4 * self.v as u64) as usize);
        for &x in &self.uni {
            o.extend_from_slice(&x.to_le_bytes());
        }
        o.resize(pad8(o.len() as u64) as usize, 0);
        o
    }

    /// Antetul (104 octeți) + suma conținutului.
    pub fn antet(&self, suma: &[u8; 32]) -> Vec<u8> {
        let mut h = Vec::with_capacity(INCEPUT2);
        h.extend_from_slice(MAGIC2);
        for x in [2u32, self.v, self.k as u32, self.taieri.steaguri(), self.taieri.primele, 0] {
            h.extend_from_slice(&x.to_le_bytes());
        }
        h.extend_from_slice(&self.n.to_le_bytes());
        for x in self.nctx.iter().chain(self.npair.iter()) {
            h.extend_from_slice(&x.to_le_bytes());
        }
        h.extend_from_slice(suma);
        h
    }
}

/// Lipește în memorie tablourile ieșite (pentru probe): același fișier pe care îl scrie programul pe disc.
pub fn lipeste(r: &Rezultat, t: &InMemorie) -> Result<Vec<u8>, String> {
    let mut corp = r.uni_octeti();
    for (nivel, tb) in r.ordine() {
        let i = (nivel - 1) * 6 + tb;
        let d: &[u8] = t.t.get(i).map_or(&[], |x| &x[..]);
        if d.len() as u64 != r.marime(nivel, tb) {
            return Err(format!("tabloul {} al nivelului {}: {} octeți, așteptam {}", tb, nivel, d.len(), r.marime(nivel, tb)));
        }
        corp.extend_from_slice(d);
        corp.resize(pad8(corp.len() as u64) as usize, 0);
    }
    let mut h = Sha256::new();
    h.actualizeaza(&corp);
    let mut out = r.antet(&h.termina());
    out.extend_from_slice(&corp);
    Ok(out)
}

/// Trece peste pozițiile p = q0 … n − 1 ale șirului, cu greutățile vederilor: `g[0]` = de câte ferestre e cuprinsă
/// poziția (unigrama), `g[j]` = de câte ferestre e cuprinsă perechea (p − j … p) (0 dacă p < j). `f(p, s, g)` primește
/// `s[0 … K]` = s[p − K … p] (cele dinaintea lui 0 sunt 0 și nu se folosesc).
fn treci<S: Sir, F: FnMut(u64, &[u16; KMAX + 1], &[u64; KMAX + 1]) -> Result<(), String>>(
    sir: &mut S, n: u64, vederi: &Vederi, q0: u64, bucata: usize, mut f: F,
) -> Result<(), String> {
    let l = vederi.l as i64;
    let inc = &vederi.inc;
    // câte ferestre încep la cel mult x
    let mut ist = [0u64; KMAX + 1]; // pana(p − j), j = 0 … K, ca inel
    let capat = vederi.capat().min(n);
    if q0 >= capat {
        return Ok(());
    }
    let start = q0.saturating_sub(KMAX as u64);
    // pana(x) pentru x = start − 1 … start − K − 1 (pentru inel), apoi mers înainte
    let mut win = [0u16; KMAX + 1];
    for j in 0..=KMAX {
        let x = start as i64 - 1 - j as i64;
        ist[j] = vederi.pana_la(x);
    }
    let mut ia = vederi.pana_la(start as i64 - 1) as usize; // câte încep la cel mult p
    let mut ib = vederi.pana_la(start as i64 - 1 - l) as usize; // câte încep la cel mult p − L
    let mut buf: Vec<u16> = alloc::vec![0u16; bucata.max(1)];
    let mut p = start;
    while p < capat {
        let m = ((capat - p) as usize).min(buf.len());
        sir.citeste(p, &mut buf[..m])?;
        for &y in &buf[..m] {
            // inelul: ist[j] = pana(p − j)
            for j in (1..=KMAX).rev() {
                ist[j] = ist[j - 1];
                win[KMAX - j] = win[KMAX - j + 1];
            }
            while ia < inc.len() && inc[ia] <= p {
                ia += 1;
            }
            ist[0] = ia as u64;
            win[KMAX] = y;
            let xb = p as i64 - l;
            while ib < inc.len() && (inc[ib] as i64) <= xb {
                ib += 1;
            }
            let b = ib as u64;
            if p >= q0 {
                let mut g = [0u64; KMAX + 1];
                for j in 0..=KMAX {
                    if p >= j as u64 {
                        g[j] = ist[j] - b.min(ist[j]);
                    }
                }
                if g[0] > 0 {
                    f(p, &win, &g)?;
                }
            }
            p += 1;
        }
    }
    Ok(())
}

/// Numără și taie. `buget_intrari` = câte intrări (16 octeți fiecare) ține cel mult un interval; `bucata` = câte simboluri
/// se citesc deodată din șir. Tablourile ies la `iesire`, în ordine; antetul și lipirea: [`Rezultat`] / [`lipeste`].
pub fn numara_taiat<S: Sir, T: Tablouri>(
    sir: &mut S, n: u64, vederi: &Vederi, p: Param, taieri: Taieri, buget_intrari: u64, bucata: usize,
    iesire: &mut T,
) -> Result<Rezultat, String> {
    if p.v == 0 || p.v > 65536 || p.k == 0 || p.k > KMAX {
        return Err(String::from("V sau K în afara limitelor (V 1 … 65.536, K 1 … 4)"));
    }
    if taieri.singur_de_la > KMAX as u32 {
        return Err(String::from("singur_de_la peste 4"));
    }
    let (v, k) = (p.v as usize, p.k);
    let q0 = p.margine;
    // 1. pregătirea: unigramele și intrările fiecărui „cel mai nou” simbol, pe nivel
    let mut uni = alloc::vec![0u64; v];
    let mut pe_simbol = alloc::vec![[0u64; KMAX]; v];
    treci(sir, n, vederi, q0, bucata, |q, s, g| {
        let y = s[KMAX];
        if y as usize >= v {
            return Err(format!("simbolul {} de la poziția {} nu e < V = {}", y, q, v));
        }
        uni[y as usize] += g[0];
        if q >= 1 {
            let c = s[KMAX - 1] as usize;
            for ord in 1..=k {
                if g[ord] > 0 {
                    pe_simbol[c][ord - 1] += 1;
                }
            }
        }
        Ok(())
    })?;
    let mut uni32 = Vec::with_capacity(v);
    for &x in &uni {
        uni32.push(u32::try_from(x).map_err(|_| String::from("o unigramă depășește 2^32"))?);
    }
    let ntot: u64 = uni.iter().sum();
    drop(uni);
    let mut intrari = [0u64; KMAX];
    for c in &pe_simbol {
        for o in 0..KMAX {
            intrari[o] += c[o];
        }
    }
    // 2. intervalele
    let mut intervale: Vec<(u32, u32)> = Vec::new();
    let (mut a, mut acum) = (0usize, 0u64);
    for c in 0..v {
        let e: u64 = pe_simbol[c].iter().sum();
        if acum > 0 && acum + e > buget_intrari {
            intervale.push((a as u32, c as u32));
            a = c;
            acum = 0;
        }
        acum += e;
    }
    intervale.push((a as u32, v as u32));
    let mut varf = 0u64;
    // 3. fiecare interval
    let mut st = Stare { k, t: taieri, ic: [0; KMAX], ip: [0; KMAX], buf: Vec::new() };
    for nivel in 1..=k {
        iesire.adauga(nivel, START, &0u32.to_le_bytes())?;
    }
    let mut r: Vec<Vec<u128>> = (0..k).map(|_| Vec::new()).collect();
    for &(lo, hi) in &intervale {
        let mut e = [0u64; KMAX];
        for c in lo as usize..hi as usize {
            for o in 0..KMAX {
                e[o] += pe_simbol[c][o];
            }
        }
        varf = varf.max(e.iter().sum());
        if e.iter().all(|&x| x == 0) {
            continue;
        }
        for o in 0..k {
            r[o] = Vec::with_capacity(e[o] as usize);
        }
        treci(sir, n, vederi, q0, bucata, |q, s, g| {
            if q == 0 {
                return Ok(());
            }
            let c = s[KMAX - 1] as u32;
            if c < lo || c >= hi {
                return Ok(());
            }
            let y = s[KMAX];
            let mut cheie = 0u64;
            for ord in 1..=k {
                // contextul s[q − ord … q − 1]: cel mai vechi în biții de jos
                let x = s[KMAX - ord];
                if x as usize >= v {
                    return Err(format!("simbolul {} nu e < V = {}", x, v));
                }
                cheie = (cheie << 16) | x as u64;
                if g[ord] > 0 {
                    r[ord - 1].push(((cheie as u128) << 64) | ((y as u128) << 32) | g[ord] as u128);
                }
            }
            Ok(())
        })?;
        let mut prec: Vec<u64> = Vec::new();
        for ord in 1..=k {
            let mut x = core::mem::take(&mut r[ord - 1]);
            if x.len() as u64 != e[ord - 1] {
                return Err(String::from("a doua trecere a dat alte intrări decât pregătirea"));
            }
            x.sort_unstable();
            // cele egale, adunate pe loc
            let mut w = 0usize;
            let mut i = 0usize;
            while i < x.len() {
                let cap = x[i] >> 32;
                let mut suma = 0u64;
                while i < x.len() && x[i] >> 32 == cap {
                    suma += (x[i] & 0xffff_ffff) as u64;
                    i += 1;
                }
                let suma = u32::try_from(suma).map_err(|_| String::from("o pereche depășește 2^32"))?;
                x[w] = (cap << 32) | suma as u128;
                w += 1;
            }
            x.truncate(w);
            let cur = st.nivel(ord, &x, &prec, iesire)?;
            drop(x);
            prec = cur;
        }
    }
    for nivel in 1..k {
        iesire.adauga(nivel, FII, &(st.ic[nivel] as u32).to_le_bytes())?;
    }
    for o in 0..k {
        if st.ic[o] > u32::MAX as u64 || st.ip[o] > u32::MAX as u64 {
            return Err(String::from("prea multe contexte sau perechi pentru indicii pe 32 de biți"));
        }
    }
    Ok(Rezultat {
        v: p.v, k, taieri, n: ntot, uni: uni32, nctx: st.ic, npair: st.ip, intervale, intrari, varf_intrari: varf,
    })
}

struct Stare {
    k: usize,
    t: Taieri,
    /// contextele / perechile păstrate până acum, pe nivel (indicii globali)
    ic: [u64; KMAX],
    ip: [u64; KMAX],
    buf: Vec<(u16, u32)>,
}

impl Stare {
    /// Un nivel al unui interval: `x` = (cheie << 64 | următorul << 32 | număr), sortat, fără repetări; `prec` = cheile
    /// păstrate ale nivelului de dinainte din același interval. Întoarce cheile păstrate ale nivelului (pentru copii).
    fn nivel<T: Tablouri>(&mut self, ord: usize, x: &[u128], prec: &[u64], iesire: &mut T) -> Result<Vec<u64>, String> {
        let t = self.t;
        let mut cur: Vec<u64> = Vec::new();
        let (mut sim, mut start, mut tot, mut urm, mut cnt, mut fii) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut p_prec = 0usize;
        let mut fii_pos = 0usize;
        let mut i = 0usize;
        while i < x.len() {
            let rk = (x[i] >> 64) as u64;
            self.buf.clear();
            while i < x.len() && (x[i] >> 64) as u64 == rk {
                self.buf.push((((x[i] >> 32) & 0xffff) as u16, (x[i] & 0xffff_ffff) as u32));
                i += 1;
            }
            let tot0: u64 = self.buf.iter().map(|&(_, c)| c as u64).sum();
            if t.singur_de_la > 0 && ord as u32 >= t.singur_de_la && tot0 == 1 {
                continue;
            }
            if ord >= 2 {
                let par = rk >> 16;
                while p_prec < prec.len() && prec[p_prec] < par {
                    p_prec += 1;
                }
                if p_prec >= prec.len() || prec[p_prec] != par {
                    return Err(format!("contextul de lungime {} n-are părinte păstrat", ord));
                }
                while fii_pos <= p_prec {
                    fii.extend_from_slice(&(self.ic[ord - 1] as u32).to_le_bytes());
                    fii_pos += 1;
                }
            }
            let tot_inainte: u64 = self.buf.iter()
                .map(|&(_, c)| if t.trepte { TREPTE[cod_treapta(c) as usize] as u64 } else { c as u64 }).sum();
            if t.primele > 0 && self.buf.len() > t.primele as usize {
                self.buf.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                self.buf.truncate(t.primele as usize);
                self.buf.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            }
            let mut s: u64 = 0;
            for &(y, c) in &self.buf {
                urm.extend_from_slice(&y.to_le_bytes());
                if t.trepte {
                    let q = cod_treapta(c);
                    cnt.push(q);
                    s += TREPTE[q as usize] as u64;
                } else {
                    cnt.extend_from_slice(&c.to_le_bytes());
                    s += c as u64;
                }
            }
            self.ip[ord - 1] += self.buf.len() as u64;
            let s = if t.masa { tot_inainte } else { s };
            let s = u32::try_from(s).map_err(|_| String::from("totalul unui context depășește 2^32"))?;
            sim.extend_from_slice(&((rk & 0xffff) as u16).to_le_bytes());
            tot.extend_from_slice(&s.to_le_bytes());
            start.extend_from_slice(&(self.ip[ord - 1] as u32).to_le_bytes());
            self.ic[ord - 1] += 1;
            if ord < self.k {
                cur.push(rk);
            }
            // tampoanele se golesc des, ca memoria să nu crească cu nivelul
            if urm.len() >= 1 << 20 {
                iesire.adauga(ord, URM, &urm)?;
                iesire.adauga(ord, CNT, &cnt)?;
                urm.clear();
                cnt.clear();
            }
            if sim.len() >= 1 << 19 {
                iesire.adauga(ord, SIM, &sim)?;
                iesire.adauga(ord, START, &start)?;
                iesire.adauga(ord, TOT, &tot)?;
                sim.clear();
                start.clear();
                tot.clear();
            }
            if fii.len() >= 1 << 20 {
                iesire.adauga(ord - 1, FII, &fii)?;
                fii.clear();
            }
        }
        if ord >= 2 {
            // părinții de la capătul intervalului, fără copii (ultimul element, fii[nctx], se scrie la sfârșit)
            while fii_pos < prec.len() {
                fii.extend_from_slice(&(self.ic[ord - 1] as u32).to_le_bytes());
                fii_pos += 1;
            }
            iesire.adauga(ord - 1, FII, &fii)?;
        }
        iesire.adauga(ord, SIM, &sim)?;
        iesire.adauga(ord, START, &start)?;
        iesire.adauga(ord, TOT, &tot)?;
        iesire.adauga(ord, URM, &urm)?;
        iesire.adauga(ord, CNT, &cnt)?;
        Ok(cur)
    }
}
