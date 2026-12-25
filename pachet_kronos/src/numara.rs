//! `numara`: tabelul „memoriei numărate” făcut direct din pachet (runda a douăsprezecea; FORMAT.md §31).
//!
//! Ce numără (aceeași regulă ca `unelte/a2_memoria_numarata.py`, S229, funcția `numara`, citită, nu copiată): fereastra
//! văzută care începe la `s` cuprinde simbolurile `s … s + L − 1` ale șirului (L = context + K din `ferestre.bin`).
//! - unigrama de la poziția p se numără o dată pentru fiecare fereastră care cuprinde p;
//! - perechea (contextul `p − k … p − 1`, următorul `p`) se numără o dată pentru fiecare fereastră care cuprinde
//!   **toată** perechea, adică `p − L < s ≤ p − k` (de câte ori a fost „văzută” la antrenare).
//!
//! Ieșirea: felii `MEMFELv1`, exact formatul lui `e25-memoria` (`echipa-25/e25-memoria/FORMAT.md`, „Feliile”), pe care
//! `numarari::uneste` le unește în tabelul `MEMNUMv2`. Singura diferență de citire: la noi `a` / `b` din antetul feliei
//! se măsoară în **vederi** (suma unigramelor de dinaintea feliei / de până la capătul ei), nu în poziții ale șirului;
//! așa unirea lor (care cere feliile la rând de la 0 și suma unigramelor = ultimul `b`) rămâne neschimbată. Pozițiile
//! șirului fiecărei felii stau în manifestul programului `numara_pachet`.
//!
//! Memoria pe o felie de P poziții: ~ (P + L) × 8 octeți (numărătorile începuturilor) + P × 16 (înregistrările unui nivel).
//! Fără `std`, fără dependențe.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::sha256::sha256;

/// Cel mai lung context.
pub const KMAX: usize = 4;
/// Semnătura feliei (formatul lui `e25-memoria`).
pub const MAGIC_FELIE: &[u8; 8] = b"MEMFELv1";
/// Antetul feliei, fără suma.
pub const ANTET_FELIE: usize = 72;
/// De aici începe conținutul feliei.
pub const INCEPUT_FELIE: usize = ANTET_FELIE + 32;
/// Mărimea unei înregistrări.
pub const REC: usize = 16;
/// Marginea lui S229: pozițiile p < 13 (= 12 + 1, contextul de 12 al probei „văzut / nevăzut”) nu se numără deloc.
pub const MARGINE_S229: u64 = 13;

fn pad8(n: usize) -> usize {
    (n + 7) & !7
}

/// Ferestrele văzute: începuturile (sortate) și lungimea lor.
#[derive(Clone, Debug)]
pub struct Vederi {
    pub(crate) inc: Vec<u64>,
    pub(crate) l: u64,
}

impl Vederi {
    /// `inceputuri` în orice ordine (de obicei primele `vazute` din `ferestre.bin`); `lungime` = context + K.
    pub fn noi(inceputuri: &[i64], lungime: u64) -> Result<Vederi, String> {
        if lungime == 0 {
            return Err(String::from("lungimea ferestrei e 0"));
        }
        let mut inc = Vec::with_capacity(inceputuri.len());
        for &s in inceputuri {
            if s < 0 {
                return Err(format!("început negativ: {}", s));
            }
            inc.push(s as u64);
        }
        inc.sort_unstable();
        Ok(Vederi { inc, l: lungime })
    }

    pub fn lungime(&self) -> u64 {
        self.l
    }

    pub fn ferestre(&self) -> usize {
        self.inc.len()
    }

    /// Unde se termină cea mai lungă fereastră (prima poziție de după ea); 0 fără ferestre.
    pub fn capat(&self) -> u64 {
        self.inc.last().map_or(0, |s| s + self.l)
    }

    /// Câte ferestre încep la cel mult x (x poate fi negativ).
    pub(crate) fn pana_la(&self, x: i64) -> u64 {
        if x < 0 {
            return 0;
        }
        self.inc.partition_point(|&s| s <= x as u64) as u64
    }
}

/// Parametrii numărării.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Param {
    /// Vocabularul (1 … 65.536); simbolurile trebuie să fie < v.
    pub v: u32,
    /// Cel mai lung context (1 … 4).
    pub k: usize,
    /// Pozițiile p < margine nu se numără (0 = toate; `MARGINE_S229` = ca la S229).
    pub margine: u64,
}

/// Ce a ieșit dintr-o felie.
#[derive(Clone, Debug)]
pub struct Felie {
    /// Fișierul `MEMFELv1`.
    pub octeti: Vec<u8>,
    /// Vederile numărate în felie (suma unigramelor).
    pub vederi: u64,
    /// Înregistrările fiecărui nivel.
    pub inregistrari: [u64; KMAX],
}

/// Cheia întoarsă a contextului `c₁ … c_k` (c₁ cel mai vechi): `c₁ + c₂·2^16 + … + c_k·2^(16(k−1))`.
pub fn cheie_intoarsa(ctx: &[u16]) -> u64 {
    let mut c = 0u64;
    for (j, &x) in ctx.iter().enumerate() {
        c |= (x as u64) << (16 * j);
    }
    c
}

/// Felia pozițiilor `a … b − 1` ale șirului. `sim` = simbolurile șirului de la poziția `sim_de_la` (cel mult
/// `a − min(a, k)`) până cel puțin la `b`. `vederi_inainte` = vederile tuturor feliilor de dinainte (`a` din antet).
pub fn felie(sim: &[u16], sim_de_la: u64, a: u64, b: u64, vederi: &Vederi, p: Param, vederi_inainte: u64)
    -> Result<Felie, String> {
    if p.v == 0 || p.v > 65536 || p.k == 0 || p.k > KMAX {
        return Err(String::from("V sau K în afara limitelor (V 1 … 65.536, K 1 … 4)"));
    }
    if a > b {
        return Err(String::from("felie cu a > b"));
    }
    if sim_de_la > a - a.min(p.k as u64) || sim_de_la + (sim.len() as u64) < b {
        return Err(String::from("simbolurile date nu acoperă felia (și cele K dinaintea ei)"));
    }
    let l = vederi.l as i64;
    let k = p.k;
    // c[x − baza] = câte ferestre încep la cel mult x, pentru x ∈ [baza, b)
    let baza = a as i64 - l;
    let n = (b as i64 - baza) as usize;
    let mut c: Vec<u64> = Vec::with_capacity(n);
    let mut i = vederi.pana_la(baza - 1) as usize;
    let mut cnt = i as u64;
    for x in baza..b as i64 {
        while i < vederi.inc.len() && (vederi.inc[i] as i64) <= x {
            i += 1;
            cnt += 1;
        }
        c.push(cnt);
    }
    let pana = |x: i64| -> u64 { if x < baza { vederi.pana_la(x) } else { c[(x - baza) as usize] } };
    let s = |q: u64| -> u16 { sim[(q - sim_de_la) as usize] };
    let de_la = a.max(p.margine);
    // unigramele
    let mut uni = alloc::vec![0u64; p.v as usize];
    let mut tot = 0u64;
    for q in de_la..b {
        let y = s(q);
        if y as u32 >= p.v {
            return Err(format!("simbolul {} de la poziția {} nu e < V = {}", y, q, p.v));
        }
        let g = pana(q as i64) - pana(q as i64 - l);
        uni[y as usize] += g;
        tot += g;
    }
    // conținutul se scrie direct după antet (fără o a doua copie); antetul și suma, la sfârșit
    let mut corp: Vec<u8> = alloc::vec![0u8; INCEPUT_FELIE];
    for &x in &uni {
        let x = u32::try_from(x).map_err(|_| String::from("o unigramă depășește 2^32 într-o felie"))?;
        corp.extend_from_slice(&x.to_le_bytes());
    }
    corp.resize(INCEPUT_FELIE + pad8(4 * p.v as usize), 0);
    // perechile, nivel cu nivel: (cheia << 64) | (următorul << 32) | număr, sortate, cele egale adunate
    let mut nrec = [0u64; KMAX];
    let mut r: Vec<u128> = Vec::new();
    for ord in 1..=k {
        r.clear();
        for q in de_la.max(ord as u64)..b {
            let g = pana(q as i64 - ord as i64) - pana(q as i64 - l);
            if g == 0 {
                continue;
            }
            let mut cheie = 0u64;
            for j in 0..ord {
                let x = s(q - ord as u64 + j as u64);
                if x as u32 >= p.v {
                    return Err(format!("simbolul {} nu e < V = {}", x, p.v));
                }
                cheie |= (x as u64) << (16 * j);
            }
            r.push(((cheie as u128) << 64) | ((s(q) as u128) << 32) | g as u128);
        }
        r.sort_unstable();
        let mut i = 0;
        while i < r.len() {
            let cap = r[i] >> 32;
            let mut suma = 0u64;
            let mut j = i;
            while j < r.len() && r[j] >> 32 == cap {
                suma += (r[j] & 0xffff_ffff) as u64;
                j += 1;
            }
            let suma = u32::try_from(suma).map_err(|_| String::from("o pereche depășește 2^32 într-o felie"))?;
            corp.extend_from_slice(&((cap >> 32) as u64).to_le_bytes());
            corp.extend_from_slice(&((cap & 0xffff) as u16).to_le_bytes());
            corp.extend_from_slice(&[0, 0]);
            corp.extend_from_slice(&suma.to_le_bytes());
            nrec[ord - 1] += 1;
            i = j;
        }
    }
    drop(r);
    drop(c);
    let mut h: Vec<u8> = Vec::with_capacity(ANTET_FELIE);
    h.extend_from_slice(MAGIC_FELIE);
    for x in [1u32, p.v, k as u32, 0] {
        h.extend_from_slice(&x.to_le_bytes());
    }
    h.extend_from_slice(&vederi_inainte.to_le_bytes());
    h.extend_from_slice(&(vederi_inainte + tot).to_le_bytes());
    for x in &nrec {
        h.extend_from_slice(&x.to_le_bytes());
    }
    let suma = sha256(&corp[INCEPUT_FELIE..]);
    corp[..ANTET_FELIE].copy_from_slice(&h);
    corp[ANTET_FELIE..INCEPUT_FELIE].copy_from_slice(&suma);
    let out = corp;
    Ok(Felie { octeti: out, vederi: tot, inregistrari: nrec })
}

/// Granițele feliilor: `[0, n)` tăiat în bucăți de cel mult `pozitii` (ultima mai scurtă).
pub fn granite(n: u64, pozitii: u64) -> Vec<(u64, u64)> {
    let mut g = Vec::new();
    let p = pozitii.max(1);
    let mut a = 0;
    while a < n {
        let b = (a + p).min(n);
        g.push((a, b));
        a = b;
    }
    if g.is_empty() {
        g.push((0, 0));
    }
    g
}

/// Toate feliile unui șir ținut în memorie (pentru probe și pentru șiruri mici).
pub fn felii(sim: &[u16], vederi: &Vederi, p: Param, pozitii: u64) -> Result<Vec<Felie>, String> {
    let mut out = Vec::new();
    let mut v = 0u64;
    for (a, b) in granite(sim.len() as u64, pozitii) {
        let f = felie(sim, 0, a, b, vederi, p, v)?;
        v += f.vederi;
        out.push(f);
    }
    Ok(out)
}

/// Verifică o felie scrisă: semnătura, lungimea, suma SHA-256, ordinea strictă, octeții zero, unigramele = b − a.
pub fn verifica_felie(d: &[u8]) -> Result<(u64, u64, [u64; KMAX]), String> {
    let rd32 = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    let rd64 = |o: usize| u64::from_le_bytes(d[o..o + 8].try_into().unwrap());
    if d.len() < INCEPUT_FELIE || &d[..8] != MAGIC_FELIE || rd32(8) != 1 || rd32(20) != 0 {
        return Err(String::from("nu e o felie MEMFELv1"));
    }
    let (v, k) = (rd32(12) as usize, rd32(16) as usize);
    if v == 0 || v > 65536 || k == 0 || k > KMAX {
        return Err(String::from("V sau K în afara limitelor"));
    }
    let (a, b) = (rd64(24), rd64(32));
    let mut nrec = [0u64; KMAX];
    let mut lung = INCEPUT_FELIE + pad8(4 * v);
    for o in 0..KMAX {
        nrec[o] = rd64(40 + 8 * o);
        if o >= k && nrec[o] != 0 {
            return Err(String::from("înregistrări peste K"));
        }
        lung += nrec[o] as usize * REC;
    }
    if lung != d.len() {
        return Err(String::from("lungimea nu se potrivește cu antetul"));
    }
    if sha256(&d[INCEPUT_FELIE..]) != d[ANTET_FELIE..INCEPUT_FELIE] {
        return Err(String::from("SHA-256 diferit"));
    }
    let mut u = 0u64;
    for y in 0..v {
        u += rd32(INCEPUT_FELIE + 4 * y) as u64;
    }
    if b < a || u != b - a {
        return Err(String::from("suma unigramelor nu e b − a"));
    }
    let mut o = INCEPUT_FELIE + pad8(4 * v);
    for ord in 0..k {
        let mut prec: Option<(u64, u16)> = None;
        for _ in 0..nrec[ord] {
            let ch = rd64(o);
            let y = u16::from_le_bytes([d[o + 8], d[o + 9]]);
            if d[o + 10] != 0 || d[o + 11] != 0 || rd32(o + 12) == 0 || (y as usize) >= v {
                return Err(String::from("înregistrare stricată"));
            }
            if (ord + 1) < KMAX && ch >> (16 * (ord + 1)) != 0 {
                return Err(String::from("cheie mai lungă decât nivelul"));
            }
            if prec.map_or(false, |p| p >= (ch, y)) {
                return Err(String::from("înregistrările nu sunt strict crescătoare"));
            }
            prec = Some((ch, y));
            o += REC;
        }
    }
    Ok((a, b, nrec))
}
