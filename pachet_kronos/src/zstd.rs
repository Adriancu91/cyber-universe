//! `zstd`: desfacerea formatului Zstandard (doar citirea), scrisă de noi după RFC 8878 („Zstandard Compression and the
//! application/zstd Media Type”), pentru arhivarea ZSTD a paginilor Parquet (runda a paisprezecea, FORMAT.md §38).
//!
//! Ce știe: cadrele zstd unul după altul (și cadrele „de sărit”), antetul cadrului (fereastra, mărimea conținutului,
//! suma XXH64), blocurile Raw / RLE / Compressed; literalele Raw / RLE / Huffman (1 sau 4 fluxuri, cu arborele dat ca
//! greutăți directe sau FSE, și „Treeless” = arborele blocului dinainte); secvențele cu tabelele FSE predefinite / RLE /
//! date / reluate, offseturile repetate. Ce nu știe (și refuză): dicționarele (`Dictionary_ID` ≠ 0).
//! Strict: orice tăietură, bit rămas necitit, offset dinaintea începutului sau sumă greșită e o eroare.
//! Fără `std`, fără dependențe.

use alloc::vec;
use alloc::vec::Vec;

type R<T> = Result<T, &'static str>;

const MAGIC: u32 = 0xFD2F_B528;
const BLOC_MAX: usize = 128 * 1024;

// ---- biți ----

/// Biții lui `d` de la `start` (poate fi negativ: biții dinaintea lui 0 sunt 0), `n` ≤ 64, cel mai puțin semnificativ întâi.
fn biti(d: &[u8], start: i64, n: u32) -> u64 {
    if n == 0 {
        return 0;
    }
    if start < 0 {
        let sus = start + n as i64;
        if sus <= 0 {
            return 0;
        }
        return biti(d, 0, sus as u32) << (-start) as u32;
    }
    let s = start as usize;
    let (o, sh) = (s / 8, s % 8);
    let mut w: u128 = 0;
    for i in 0..9 {
        if let Some(&b) = d.get(o + i) {
            w |= (b as u128) << (8 * i);
        }
    }
    let v = (w >> sh) as u64;
    if n == 64 { v } else { v & ((1u64 << n) - 1) }
}

/// Fluxul citit de la coadă (RFC 8878 §4.2.1): ultimul octet are un bit 1 de capăt; se citește în jos de acolo.
struct Atras<'a> {
    d: &'a [u8],
    pos: i64,
}

impl<'a> Atras<'a> {
    fn nou(d: &'a [u8]) -> R<Self> {
        let u = *d.last().ok_or("flux gol")?;
        if u == 0 {
            return Err("fluxul nu are bitul de capăt");
        }
        Ok(Atras { d, pos: 8 * (d.len() as i64 - 1) + (7 - u.leading_zeros() as i64) })
    }
    fn citeste(&mut self, n: u32) -> u64 {
        if n == 0 {
            return 0;
        }
        self.pos -= n as i64;
        biti(self.d, self.pos, n)
    }
    fn priveste(&self, n: u32) -> u64 {
        biti(self.d, self.pos - n as i64, n)
    }
}

fn bit_sus(x: u32) -> u32 {
    31 - x.leading_zeros()
}

// ---- FSE ----

#[derive(Clone, Copy, Default)]
struct Stare {
    simbol: u8,
    nb: u8,
    baza: u16,
}

#[derive(Clone, Default)]
struct Fse {
    log: u32,
    t: Vec<Stare>,
}

/// Descrierea tabelului FSE (§4.1.1), citită înainte; întoarce probabilitățile, precizia și câți octeți a ocupat.
fn citeste_ncount(d: &[u8], log_max: u32, simb_max: usize) -> R<(Vec<i16>, u32, usize)> {
    if d.is_empty() {
        return Err("FSE: descriere goală");
    }
    let mut pos: i64 = 0;
    let rd = |pos: &mut i64, n: u32| -> u64 {
        let v = biti(d, *pos, n);
        *pos += n as i64;
        v
    };
    let log = rd(&mut pos, 4) as u32 + 5;
    if log > log_max {
        return Err("FSE: precizie prea mare");
    }
    let mut rest: i32 = (1 << log) + 1;
    let mut prag: i32 = 1 << log;
    let mut nb = log + 1;
    let mut p: Vec<i16> = Vec::new();
    while rest > 1 {
        if p.len() > simb_max {
            return Err("FSE: prea multe simboluri");
        }
        let max = (2 * prag - 1) - rest;
        let v = biti(d, pos, nb) as i32;
        let mut c;
        if (v & (prag - 1)) < max {
            c = v & (prag - 1);
            pos += nb as i64 - 1;
        } else {
            c = v & (2 * prag - 1);
            if c >= prag {
                c -= max;
            }
            pos += nb as i64;
        }
        c -= 1;
        rest -= c.abs();
        p.push(c as i16);
        if c == 0 {
            loop {
                let r = rd(&mut pos, 2);
                for _ in 0..r {
                    p.push(0);
                }
                if r != 3 {
                    break;
                }
            }
            if p.len() > simb_max + 1 {
                return Err("FSE: prea multe simboluri");
            }
        }
        while rest < prag && nb > 1 {
            nb -= 1;
            prag >>= 1;
        }
    }
    if rest != 1 || p.len() > simb_max + 1 {
        return Err("FSE: probabilitățile nu se adună");
    }
    let oct = ((pos + 7) / 8) as usize;
    if oct > d.len() {
        return Err("FSE: descriere tăiată");
    }
    Ok((p, log, oct))
}

/// Tabelul de decodare din probabilități (§4.1.1, „FSE table”).
fn construieste(p: &[i16], log: u32) -> R<Fse> {
    let n = 1usize << log;
    let mut t = vec![Stare::default(); n];
    let mut sus = n - 1;
    let mut urm: Vec<u32> = vec![0; p.len()];
    for (s, &x) in p.iter().enumerate() {
        if x == -1 {
            t[sus].simbol = s as u8;
            sus = sus.wrapping_sub(1);
            urm[s] = 1;
        } else {
            urm[s] = x.max(0) as u32;
        }
    }
    let pas = (n >> 1) + (n >> 3) + 3;
    let masca = n - 1;
    let mut poz = 0usize;
    for (s, &x) in p.iter().enumerate() {
        for _ in 0..x.max(0) {
            t[poz].simbol = s as u8;
            poz = (poz + pas) & masca;
            while poz > sus && sus != usize::MAX {
                poz = (poz + pas) & masca;
            }
        }
    }
    if poz != 0 {
        return Err("FSE: tabel nepotrivit");
    }
    for st in t.iter_mut() {
        let s = st.simbol as usize;
        let u = urm[s];
        urm[s] += 1;
        if u == 0 {
            return Err("FSE: simbol fără probabilitate");
        }
        let nb = log - bit_sus(u);
        st.nb = nb as u8;
        st.baza = ((u << nb) as usize - n) as u16;
    }
    Ok(Fse { log, t })
}

fn rle(s: u8) -> Fse {
    Fse { log: 0, t: vec![Stare { simbol: s, nb: 0, baza: 0 }] }
}

// ---- Huffman ----

#[derive(Clone, Default)]
struct Huff {
    max: u32,
    /// (simbolul, biții), indexat cu următorii `max` biți.
    t: Vec<(u8, u8)>,
}

/// Arborele Huffman din descrierea lui (§4.2.1); întoarce și câți octeți a ocupat.
fn citeste_huff(d: &[u8]) -> R<(Huff, usize)> {
    let h = *d.first().ok_or("Huffman: descriere lipsă")? as usize;
    let (mut w, oct): (Vec<u8>, usize) = if h < 128 {
        let b = d.get(1..1 + h).ok_or("Huffman: greutăți tăiate")?;
        let (p, log, k) = citeste_ncount(b, 6, 255)?;
        let f = construieste(&p, log)?;
        let mut a = Atras::nou(b.get(k..).ok_or("Huffman: greutăți tăiate")?)?;
        let mut s1 = a.citeste(log) as usize;
        let mut s2 = a.citeste(log) as usize;
        let mut w: Vec<u8> = Vec::new();
        loop {
            if w.len() >= 255 {
                return Err("Huffman: prea multe greutăți");
            }
            let st = f.t[s1];
            w.push(st.simbol);
            s1 = st.baza as usize + a.citeste(st.nb as u32) as usize;
            if a.pos < 0 {
                w.push(f.t[s2].simbol);
                break;
            }
            if w.len() >= 255 {
                return Err("Huffman: prea multe greutăți");
            }
            let st = f.t[s2];
            w.push(st.simbol);
            s2 = st.baza as usize + a.citeste(st.nb as u32) as usize;
            if a.pos < 0 {
                w.push(f.t[s1].simbol);
                break;
            }
        }
        (w, 1 + h)
    } else {
        let n = h - 127;
        let b = d.get(1..1 + n.div_ceil(2)).ok_or("Huffman: greutăți tăiate")?;
        let mut w = Vec::with_capacity(n);
        for i in 0..n {
            w.push(if i % 2 == 0 { b[i / 2] >> 4 } else { b[i / 2] & 15 });
        }
        (w, 1 + n.div_ceil(2))
    };
    // ultima greutate e cea care completează suma până la o putere a lui 2
    let mut total: u32 = 0;
    for &x in &w {
        if x > 11 {
            return Err("Huffman: greutate peste 11");
        }
        if x > 0 {
            total += 1 << (x - 1);
        }
    }
    if total == 0 {
        return Err("Huffman: toate greutățile 0");
    }
    let max = bit_sus(total) + 1;
    if max > 11 {
        return Err("Huffman: coduri mai lungi de 11 biți");
    }
    let rest = (1u32 << max) - total;
    if !rest.is_power_of_two() {
        return Err("Huffman: greutățile nu se completează");
    }
    w.push((bit_sus(rest) + 1) as u8);
    if w.len() > 256 {
        return Err("Huffman: prea multe simboluri");
    }
    let mut t = vec![(0u8, 0u8); 1 << max];
    let mut poz = 0usize;
    for g in 1..=max as u8 {
        for (s, &x) in w.iter().enumerate() {
            if x == g {
                let k = 1usize << (g - 1);
                let nb = (max + 1 - g as u32) as u8;
                for e in &mut t[poz..poz + k] {
                    *e = (s as u8, nb);
                }
                poz += k;
            }
        }
    }
    if poz != t.len() {
        return Err("Huffman: tabel nepotrivit");
    }
    Ok((Huff { max, t }, oct))
}

fn huff_flux(h: &Huff, d: &[u8], n: usize, o: &mut Vec<u8>) -> R<()> {
    let mut a = Atras::nou(d)?;
    for _ in 0..n {
        let (s, nb) = h.t[a.priveste(h.max) as usize];
        a.pos -= nb as i64;
        o.push(s);
    }
    if a.pos != 0 {
        return Err("Huffman: fluxul nu se termină unde trebuie");
    }
    Ok(())
}

// ---- tabelele secvențelor (§3.1.1.3.2) ----

const LL_PRE: [i16; 36] = [4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1];
const ML_PRE: [i16; 53] = [1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
                           1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1];
const OF_PRE: [i16; 29] = [1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1];
const LL_BAZA: [(u32, u32); 36] = [
    (0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 0), (12, 0), (13, 0), (14, 0), (15, 0),
    (16, 1), (18, 1), (20, 1), (22, 1), (24, 2), (28, 2), (32, 3), (40, 3), (48, 4), (64, 6), (128, 7), (256, 8), (512, 9), (1024, 10),
    (2048, 11), (4096, 12), (8192, 13), (16384, 14), (32768, 15), (65536, 16),
];
const ML_BAZA_SUS: [(u32, u32); 21] = [
    (35, 1), (37, 1), (39, 1), (41, 1), (43, 2), (47, 2), (51, 3), (59, 3), (67, 4), (83, 4), (99, 5), (131, 7), (259, 8), (515, 9),
    (1027, 10), (2051, 11), (4099, 12), (8195, 13), (16387, 14), (32771, 15), (65539, 16),
];

fn ml_baza(c: usize) -> (u32, u32) {
    if c < 32 { (c as u32 + 3, 0) } else { ML_BAZA_SUS[c - 32] }
}

/// Starea unui cadru: tabelele care se pot relua și offseturile repetate.
struct Cadru {
    huff: Option<Huff>,
    ll: Option<Fse>,
    of: Option<Fse>,
    ml: Option<Fse>,
    rep: [usize; 3],
    inceput: usize,
}

fn tabel(mod_: u8, d: &[u8], p: &mut usize, vechi: &mut Option<Fse>, pre: &[i16], log_pre: u32, log_max: u32, simb_max: usize) -> R<()> {
    match mod_ {
        0 => *vechi = Some(construieste(pre, log_pre)?),
        1 => {
            let s = *d.get(*p).ok_or("secvențe: simbolul RLE lipsește")?;
            if s as usize > simb_max {
                return Err("secvențe: simbol RLE prea mare");
            }
            *p += 1;
            *vechi = Some(rle(s));
        }
        2 => {
            let (pr, log, k) = citeste_ncount(d.get(*p..).ok_or("secvențe: tabel lipsă")?, log_max, simb_max)?;
            *p += k;
            *vechi = Some(construieste(&pr, log)?);
        }
        _ => {
            if vechi.is_none() {
                return Err("secvențe: tabel reluat fără unul dinainte");
            }
        }
    }
    Ok(())
}

fn bloc_comprimat(d: &[u8], c: &mut Cadru, o: &mut Vec<u8>) -> R<()> {
    // literalele
    let b0 = *d.first().ok_or("bloc gol")?;
    let fel = b0 & 3;
    let fmt = (b0 >> 2) & 3;
    let mut lit: Vec<u8> = Vec::new();
    let mut p: usize;
    match fel {
        0 | 1 => {
            let (n, h) = match fmt {
                0 | 2 => ((b0 >> 3) as usize, 1),
                1 => ((b0 >> 4) as usize + ((*d.get(1).ok_or("literale tăiate")? as usize) << 4), 2),
                _ => {
                    let x = d.get(1..3).ok_or("literale tăiate")?;
                    ((b0 >> 4) as usize + ((x[0] as usize) << 4) + ((x[1] as usize) << 12), 3)
                }
            };
            if n > BLOC_MAX {
                return Err("literale prea multe");
            }
            if fel == 0 {
                lit.extend_from_slice(d.get(h..h + n).ok_or("literale tăiate")?);
                p = h + n;
            } else {
                let x = *d.get(h).ok_or("literale tăiate")?;
                lit.resize(n, x);
                p = h + 1;
            }
        }
        _ => {
            let (k, bits, patru) = match fmt {
                0 => (3, 10, false),
                1 => (3, 10, true),
                2 => (4, 14, true),
                _ => (5, 18, true),
            };
            let hb = d.get(..k).ok_or("literale tăiate")?;
            let mut h: u64 = 0;
            for (i, &x) in hb.iter().enumerate() {
                h |= (x as u64) << (8 * i);
            }
            let m = (1u64 << bits) - 1;
            let n = ((h >> 4) & m) as usize;
            let comp = ((h >> (4 + bits)) & m) as usize;
            if n > BLOC_MAX {
                return Err("literale prea multe");
            }
            let z = d.get(k..k + comp).ok_or("literale tăiate")?;
            p = k + comp;
            let mut z0 = 0usize;
            if fel == 2 {
                let (hf, oc) = citeste_huff(z)?;
                c.huff = Some(hf);
                z0 = oc;
            }
            let hf = c.huff.as_ref().ok_or("literale Treeless fără arbore dinainte")?;
            let z = z.get(z0..).ok_or("literale tăiate")?;
            lit.reserve(n);
            if !patru {
                huff_flux(hf, z, n, &mut lit)?;
            } else {
                let j = z.get(..6).ok_or("literale: tabelul celor 4 fluxuri lipsește")?;
                let s1 = u16::from_le_bytes([j[0], j[1]]) as usize;
                let s2 = u16::from_le_bytes([j[2], j[3]]) as usize;
                let s3 = u16::from_le_bytes([j[4], j[5]]) as usize;
                let tot = z.len().checked_sub(6 + s1 + s2 + s3).ok_or("literale: fluxuri mai mari decât blocul")?;
                let q = n.div_ceil(4);
                let n4 = n.checked_sub(3 * q).ok_or("literale: prea puține pentru 4 fluxuri")?;
                let mut a = 6usize;
                for (sz, cate) in [(s1, q), (s2, q), (s3, q), (tot, n4)] {
                    huff_flux(hf, &z[a..a + sz], cate, &mut lit)?;
                    a += sz;
                }
            }
        }
    }
    // secvențele
    let b = *d.get(p).ok_or("secvențe: antet lipsă")? as usize;
    p += 1;
    let nr = if b < 128 {
        b
    } else if b < 255 {
        let x = *d.get(p).ok_or("secvențe: antet tăiat")? as usize;
        p += 1;
        ((b - 128) << 8) + x
    } else {
        let x = d.get(p..p + 2).ok_or("secvențe: antet tăiat")?;
        p += 2;
        x[0] as usize + ((x[1] as usize) << 8) + 0x7F00
    };
    let start = o.len();
    if nr == 0 {
        if p != d.len() {
            return Err("bloc: octeți după literale");
        }
        o.extend_from_slice(&lit);
        return Ok(());
    }
    let moduri = *d.get(p).ok_or("secvențe: modurile lipsesc")?;
    p += 1;
    if moduri & 3 != 0 {
        return Err("secvențe: biți rezervați");
    }
    tabel(moduri >> 6, d, &mut p, &mut c.ll, &LL_PRE, 6, 9, 35)?;
    tabel((moduri >> 4) & 3, d, &mut p, &mut c.of, &OF_PRE, 5, 8, 31)?;
    tabel((moduri >> 2) & 3, d, &mut p, &mut c.ml, &ML_PRE, 6, 9, 52)?;
    let (ll, of, ml) = (c.ll.as_ref().unwrap(), c.of.as_ref().unwrap(), c.ml.as_ref().unwrap());
    let mut a = Atras::nou(d.get(p..).filter(|x| !x.is_empty()).ok_or("secvențe: flux lipsă")?)?;
    let mut sl = a.citeste(ll.log) as usize;
    let mut so = a.citeste(of.log) as usize;
    let mut sm = a.citeste(ml.log) as usize;
    let mut li = 0usize;
    for i in 0..nr {
        let (cl, co, cm) = (ll.t[sl], of.t[so], ml.t[sm]);
        if co.simbol > 31 {
            return Err("secvențe: cod de offset prea mare");
        }
        let ov = (1u64 << co.simbol) + a.citeste(co.simbol as u32);
        let (mb, mx) = ml_baza(cm.simbol as usize);
        let lm = mb as usize + a.citeste(mx) as usize;
        let (lb, lx) = LL_BAZA[cl.simbol as usize];
        let ln = lb as usize + a.citeste(lx) as usize;
        let off = if ov > 3 {
            let x = (ov - 3) as usize;
            c.rep = [x, c.rep[0], c.rep[1]];
            x
        } else {
            let idx = ov as usize - 1 + usize::from(ln == 0);
            if idx == 0 {
                c.rep[0]
            } else {
                let x = if idx == 3 { c.rep[0].wrapping_sub(1) } else { c.rep[idx] };
                if idx == 1 {
                    c.rep = [x, c.rep[0], c.rep[2]];
                } else {
                    c.rep = [x, c.rep[0], c.rep[1]];
                }
                x
            }
        };
        if i + 1 < nr {
            sl = cl.baza as usize + a.citeste(cl.nb as u32) as usize;
            sm = cm.baza as usize + a.citeste(cm.nb as u32) as usize;
            so = co.baza as usize + a.citeste(co.nb as u32) as usize;
        }
        if a.pos < 0 {
            return Err("secvențe: fluxul s-a terminat prea devreme");
        }
        let l = lit.get(li..li + ln).ok_or("secvențe: mai multe literale decât are blocul")?;
        o.extend_from_slice(l);
        li += ln;
        if off == 0 || off > o.len() - c.inceput {
            return Err("secvențe: offset dinaintea începutului");
        }
        let s = o.len() - off;
        if off >= lm {
            o.extend_from_within(s..s + lm);
        } else {
            for k in 0..lm {
                let x = o[s + k];
                o.push(x);
            }
        }
        if o.len() - start > BLOC_MAX {
            return Err("bloc: mai mult de 128 KiB");
        }
    }
    if a.pos != 0 {
        return Err("secvențe: biți rămași necitiți");
    }
    o.extend_from_slice(&lit[li..]);
    if o.len() - start > BLOC_MAX {
        return Err("bloc: mai mult de 128 KiB");
    }
    Ok(())
}

// ---- XXH64 (suma cadrului) ----

const P1: u64 = 0x9E37_79B1_85EB_CA87;
const P2: u64 = 0xC2B2_AE3D_27D4_EB4F;
const P3: u64 = 0x1656_67B1_9E37_79F9;
const P4: u64 = 0x85EB_CA77_C2B2_AE63;
const P5: u64 = 0x27D4_EB2F_1656_67C5;

fn runda(acc: u64, x: u64) -> u64 {
    acc.wrapping_add(x.wrapping_mul(P2)).rotate_left(31).wrapping_mul(P1)
}

fn u64_le(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().unwrap())
}

/// XXH64 cu sămânța dată (specificația publică xxHash, „XXH64”).
pub fn xxh64(d: &[u8], samanta: u64) -> u64 {
    let n = d.len();
    let mut p = 0usize;
    let mut h: u64;
    if n >= 32 {
        let mut v = [samanta.wrapping_add(P1).wrapping_add(P2), samanta.wrapping_add(P2), samanta, samanta.wrapping_sub(P1)];
        while p + 32 <= n {
            for (i, x) in v.iter_mut().enumerate() {
                *x = runda(*x, u64_le(&d[p + 8 * i..]));
            }
            p += 32;
        }
        h = v[0].rotate_left(1).wrapping_add(v[1].rotate_left(7)).wrapping_add(v[2].rotate_left(12)).wrapping_add(v[3].rotate_left(18));
        for x in v {
            h = (h ^ runda(0, x)).wrapping_mul(P1).wrapping_add(P4);
        }
    } else {
        h = samanta.wrapping_add(P5);
    }
    h = h.wrapping_add(n as u64);
    while p + 8 <= n {
        h ^= runda(0, u64_le(&d[p..]));
        h = h.rotate_left(27).wrapping_mul(P1).wrapping_add(P4);
        p += 8;
    }
    if p + 4 <= n {
        h ^= (u32::from_le_bytes(d[p..p + 4].try_into().unwrap()) as u64).wrapping_mul(P1);
        h = h.rotate_left(23).wrapping_mul(P2).wrapping_add(P3);
        p += 4;
    }
    while p < n {
        h ^= (d[p] as u64).wrapping_mul(P5);
        h = h.rotate_left(11).wrapping_mul(P1);
        p += 1;
    }
    h ^= h >> 33;
    h = h.wrapping_mul(P2);
    h ^= h >> 29;
    h = h.wrapping_mul(P3);
    h ^ (h >> 32)
}

// ---- cadrele ----

fn cadru(d: &[u8], mut p: usize, o: &mut Vec<u8>) -> R<usize> {
    let fhd = *d.get(p).ok_or("cadru: antet tăiat")?;
    p += 1;
    let fcs_flag = fhd >> 6;
    let unic = fhd & 0x20 != 0;
    if fhd & 0x08 != 0 {
        return Err("cadru: bit rezervat");
    }
    let suma = fhd & 0x04 != 0;
    let did = [0usize, 1, 2, 4][(fhd & 3) as usize];
    let mut fereastra: u64 = 0;
    if !unic {
        let w = *d.get(p).ok_or("cadru: antet tăiat")?;
        p += 1;
        let exp = (w >> 3) as u32;
        let baza = 1u64 << (10 + exp);
        fereastra = baza + (baza / 8) * (w & 7) as u64;
    }
    let id = d.get(p..p + did).ok_or("cadru: antet tăiat")?;
    p += did;
    if id.iter().any(|&x| x != 0) {
        return Err("cadru: cere un dicționar (nu știu)");
    }
    let fcs_n = match fcs_flag {
        0 => usize::from(unic),
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let marime: Option<u64> = if fcs_n == 0 {
        None
    } else {
        let b = d.get(p..p + fcs_n).ok_or("cadru: antet tăiat")?;
        p += fcs_n;
        let mut v = 0u64;
        for (i, &x) in b.iter().enumerate() {
            v |= (x as u64) << (8 * i);
        }
        Some(if fcs_n == 2 { v + 256 } else { v })
    };
    if unic {
        fereastra = marime.unwrap_or(0);
    }
    let bloc_max = (fereastra.min(BLOC_MAX as u64) as usize).max(if unic { 0 } else { 1 });
    let mut c = Cadru { huff: None, ll: None, of: None, ml: None, rep: [1, 4, 8], inceput: o.len() };
    loop {
        let h = d.get(p..p + 3).ok_or("bloc: antet tăiat")?;
        p += 3;
        let h = h[0] as u32 | (h[1] as u32) << 8 | (h[2] as u32) << 16;
        let ultim = h & 1 == 1;
        let fel = (h >> 1) & 3;
        let n = (h >> 3) as usize;
        match fel {
            0 => {
                if n > BLOC_MAX.max(bloc_max) {
                    return Err("bloc: prea mare");
                }
                o.extend_from_slice(d.get(p..p + n).ok_or("bloc: tăiat")?);
                p += n;
            }
            1 => {
                if n > BLOC_MAX.max(bloc_max) {
                    return Err("bloc: prea mare");
                }
                let x = *d.get(p).ok_or("bloc: tăiat")?;
                o.resize(o.len() + n, x);
                p += 1;
            }
            2 => {
                if n > BLOC_MAX {
                    return Err("bloc: prea mare");
                }
                bloc_comprimat(d.get(p..p + n).ok_or("bloc: tăiat")?, &mut c, o)?;
                p += n;
            }
            _ => return Err("bloc: tip rezervat"),
        }
        if ultim {
            break;
        }
    }
    if let Some(m) = marime {
        if (o.len() - c.inceput) as u64 != m {
            return Err("cadru: mărimea conținutului nu e cea anunțată");
        }
    }
    if suma {
        let s = d.get(p..p + 4).ok_or("cadru: suma lipsește")?;
        p += 4;
        if u32::from_le_bytes([s[0], s[1], s[2], s[3]]) != xxh64(&o[c.inceput..], 0) as u32 {
            return Err("cadru: suma XXH64 greșită");
        }
    }
    Ok(p)
}

/// Desface tot `d`: unul sau mai multe cadre zstd (și cadre „de sărit”, 0x184D2A50 … 0x184D2A5F).
pub fn desface(d: &[u8]) -> R<Vec<u8>> {
    if d.is_empty() {
        return Err("intrare goală");
    }
    let mut o = Vec::new();
    let mut p = 0usize;
    while p < d.len() {
        let m = d.get(p..p + 4).ok_or("cadru: număr magic tăiat")?;
        let m = u32::from_le_bytes([m[0], m[1], m[2], m[3]]);
        p += 4;
        if m == MAGIC {
            p = cadru(d, p, &mut o)?;
        } else if m & 0xFFFF_FFF0 == 0x184D_2A50 {
            let n = d.get(p..p + 4).ok_or("cadru de sărit: tăiat")?;
            let n = u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
            p = p.checked_add(4 + n).filter(|&x| x <= d.len()).ok_or("cadru de sărit: tăiat")?;
        } else {
            return Err("nu e un cadru zstd");
        }
    }
    Ok(o)
}
