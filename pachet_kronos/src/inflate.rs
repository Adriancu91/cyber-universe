//! Desfacerea Flate: formatul zlib (RFC 1950) peste DEFLATE (RFC 1951), scrisă de noi după cele două standarde publice.
//! **Luată (copiată întocmai) din `echipa-25/e25-note/pdf_text_r4/src/inflate.rs`** (același hub, scrisă de e25-note, runda R4;
//! proveniența în `PROVENIENTA.md` al nostru); adăugat aici de e25-pachete (runda a paisprezecea): [`gzip`] (RFC 1952,
//! membrii unul după altul, CRC-32 și ISIZE verificate) și [`zlib_sau_gzip`], pentru arhivarea GZIP a paginilor Parquet.
//! Regulile la margine sunt cele măsurate la `zlib` din Python 3.12 (`zlib.decompress`, apoi `decompressobj()`), cum le
//! folosește `pdftext.py`: un flux întreg → tot textul (ce urmează după suma Adler-32 se ignoră); un flux tăiat → tot ce
//! s-a putut desface până la tăietură (și o parte dintr-un bloc nearhivat); un flux stricat → eroare (`zlib.error`).

use alloc::vec::Vec;

/// De ce s-a oprit desfacerea.
enum Stop {
    /// Datele s-au terminat (fluxul e tăiat): ce s-a scris rămâne.
    Taiat,
    /// Datele sunt greșite: `zlib.error`.
    Stricat,
}

struct Biti<'a> {
    d: &'a [u8],
    p: usize,
    b: u64,
    n: u32,
}

impl<'a> Biti<'a> {
    fn bit(&mut self, k: u32) -> Result<u32, Stop> {
        while self.n < k {
            let x = *self.d.get(self.p).ok_or(Stop::Taiat)?;
            self.p += 1;
            self.b |= (x as u64) << self.n;
            self.n += 8;
        }
        let v = (self.b & ((1u64 << k) - 1)) as u32;
        self.b >>= k;
        self.n -= k;
        Ok(v)
    }
    fn la_octet(&mut self) {
        let r = self.n % 8;
        self.b >>= r;
        self.n -= r;
    }
}

/// Un cod Huffman canonic: numărul de coduri pe fiecare lungime și simbolurile în ordine.
struct Cod {
    numar: [u16; 16],
    simb: Vec<u16>,
    /// Lungimea cea mai mare (0 = niciun cod).
    max: usize,
    lungimi: bool,
}

/// Felul tabelului (ca la zlib): codul lungimilor nu poate fi incomplet; celelalte doar cu un singur cod de lungime 1.
#[derive(PartialEq)]
enum Fel {
    Lungimi,
    Altul,
}

fn cod(lung: &[u8], fel: Fel) -> Result<Cod, Stop> {
    let mut numar = [0u16; 16];
    for &l in lung {
        numar[l as usize] += 1;
    }
    let mut max = 0;
    for k in 1..16 {
        if numar[k] != 0 {
            max = k;
        }
    }
    let mut simb = Vec::new();
    let lungimi = fel == Fel::Lungimi;
    if max == 0 {
        // niciun simbol (ca zlib): după un bit, codul lungimilor dă 0, celelalte „cod nevalid”
        return Ok(Cod { numar: [0; 16], simb, max, lungimi });
    }
    let mut ramas: i32 = 1;
    for k in 1..16 {
        ramas <<= 1;
        ramas -= numar[k] as i32;
        if ramas < 0 {
            return Err(Stop::Stricat); // prea multe coduri
        }
    }
    if ramas > 0 && (fel == Fel::Lungimi || max != 1) {
        return Err(Stop::Stricat); // incomplet
    }
    numar[0] = 0;
    let mut start = [0u16; 16];
    for k in 1..16 {
        start[k] = start[k - 1] + numar[k - 1];
    }
    simb.resize(lung.len(), 0);
    let mut poz = start;
    let mut folosite = 0;
    for (s, &l) in lung.iter().enumerate() {
        if l != 0 {
            simb[poz[l as usize] as usize] = s as u16;
            poz[l as usize] += 1;
            folosite += 1;
        }
    }
    simb.truncate(folosite);
    Ok(Cod { numar, simb, max, lungimi })
}

fn simbol(b: &mut Biti, c: &Cod) -> Result<u16, Stop> {
    let mut cod: i32 = 0;
    let mut primul: i32 = 0;
    let mut index: i32 = 0;
    if c.max == 0 {
        b.bit(1)?;
        return if c.lungimi { Ok(0) } else { Err(Stop::Stricat) };
    }
    // după `max` biți fără potrivire (cod incomplet, doar cu un cod de 1 bit): „cod nevalid”, ca zlib
    for k in 1..=c.max {
        cod |= b.bit(1)? as i32;
        let n = c.numar[k] as i32;
        if cod - n < primul {
            return Ok(c.simb[(index + (cod - primul)) as usize]);
        }
        index += n;
        primul += n;
        primul <<= 1;
        cod <<= 1;
    }
    Err(Stop::Stricat)
}

const BAZA_L: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const EXTRA_L: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const BAZA_D: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const EXTRA_D: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const ORDINE: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn bloc(b: &mut Biti, o: &mut Vec<u8>, lit: &Cod, dist: &Cod) -> Result<(), Stop> {
    loop {
        let s = simbol(b, lit)?;
        if s < 256 {
            o.push(s as u8);
        } else if s == 256 {
            return Ok(());
        } else {
            let s = (s - 257) as usize;
            if s >= 29 {
                return Err(Stop::Stricat);
            }
            let l = BAZA_L[s] as usize + b.bit(EXTRA_L[s] as u32)? as usize;
            let ds = simbol(b, dist)? as usize;
            if ds >= 30 {
                return Err(Stop::Stricat);
            }
            let dd = BAZA_D[ds] as usize + b.bit(EXTRA_D[ds] as u32)? as usize;
            if dd > o.len() {
                return Err(Stop::Stricat); // „invalid distance too far back”
            }
            let st = o.len() - dd;
            for i in 0..l {
                let x = o[st + i];
                o.push(x);
            }
        }
    }
}

fn deflate(b: &mut Biti, o: &mut Vec<u8>) -> Result<(), Stop> {
    loop {
        let ultim = b.bit(1)?;
        match b.bit(2)? {
            0 => {
                b.la_octet();
                let len = b.bit(16)?;
                let nlen = b.bit(16)?;
                if len != (!nlen & 0xffff) {
                    return Err(Stop::Stricat);
                }
                for _ in 0..len {
                    let x = b.bit(8)? as u8;
                    o.push(x);
                }
            }
            1 => {
                let mut l = [0u8; 288];
                for (i, x) in l.iter_mut().enumerate() {
                    *x = if i < 144 { 8 } else if i < 256 { 9 } else if i < 280 { 7 } else { 8 };
                }
                let lit = cod(&l, Fel::Altul)?;
                let dist = cod(&[5u8; 30 + 2], Fel::Altul)?;
                bloc(b, o, &lit, &dist)?;
            }
            2 => {
                let nlen = b.bit(5)? as usize + 257;
                let ndist = b.bit(5)? as usize + 1;
                let ncode = b.bit(4)? as usize + 4;
                if nlen > 286 || ndist > 30 {
                    return Err(Stop::Stricat);
                }
                let mut lc = [0u8; 19];
                for &k in ORDINE.iter().take(ncode) {
                    lc[k] = b.bit(3)? as u8;
                }
                let c = cod(&lc, Fel::Lungimi)?;
                let mut lung: Vec<u8> = Vec::with_capacity(nlen + ndist);
                while lung.len() < nlen + ndist {
                    let s = simbol(b, &c)?;
                    if s < 16 {
                        lung.push(s as u8);
                    } else {
                        let (v, rep) = match s {
                            16 => {
                                let v = *lung.last().ok_or(Stop::Stricat)?;
                                (v, 3 + b.bit(2)? as usize)
                            }
                            17 => (0, 3 + b.bit(3)? as usize),
                            _ => (0, 11 + b.bit(7)? as usize),
                        };
                        if lung.len() + rep > nlen + ndist {
                            return Err(Stop::Stricat);
                        }
                        for _ in 0..rep {
                            lung.push(v);
                        }
                    }
                }
                if lung[256] == 0 {
                    return Err(Stop::Stricat); // „missing end-of-block”
                }
                let lit = cod(&lung[..nlen], Fel::Altul)?;
                let dist = cod(&lung[nlen..], Fel::Altul)?;
                bloc(b, o, &lit, &dist)?;
            }
            _ => return Err(Stop::Stricat),
        }
        if ultim == 1 {
            return Ok(());
        }
    }
}

fn adler(d: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in d {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// `zlib.decompress(d)`, iar dacă nu merge `zlib.decompressobj().decompress(d)`: `None` = `zlib.error`.
pub fn flate(d: &[u8]) -> Option<Vec<u8>> {
    let mut o = Vec::new();
    if d.len() < 2 {
        return Some(o);
    }
    let (cmf, flg) = (d[0] as u32, d[1] as u32);
    if (cmf * 256 + flg) % 31 != 0 || cmf & 15 != 8 || (cmf >> 4) + 8 > 15 || flg & 0x20 != 0 {
        return None;
    }
    let mut b = Biti { d, p: 2, b: 0, n: 0 };
    match deflate(&mut b, &mut o) {
        Ok(()) => {}
        Err(Stop::Taiat) => return Some(o),
        Err(Stop::Stricat) => return None,
    }
    b.la_octet();
    let mut s = 0u32;
    for _ in 0..4 {
        match b.bit(8) {
            Ok(x) => s = (s << 8) | x,
            Err(_) => return Some(o),
        }
    }
    if s != adler(&o) {
        return None;
    }
    Some(o)
}

// ---- adăugat de e25-pachete (runda a paisprezecea): gzip, RFC 1952 ----

/// Tabelul CRC-32 (polinomul reflectat 0xEDB88320, RFC 1952 §8).
fn crc_tabel() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (n, x) in t.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *x = c;
    }
    t
}

/// CRC-32 al lui `d` (ca `zlib.crc32`).
pub fn crc32(d: &[u8]) -> u32 {
    let t = crc_tabel();
    let mut c = 0xFFFF_FFFFu32;
    for &b in d {
        c = t[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// Desfacerea gzip strictă (RFC 1952): unul sau mai mulți membri lipiți, fiecare cu antetul (FEXTRA, FNAME, FCOMMENT,
/// FHCRC), datele DEFLATE, CRC-32 și ISIZE verificate. Orice tăietură sau stricăciune = eroare (fără „cât s-a putut”).
pub fn gzip(d: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut o: Vec<u8> = Vec::new();
    let mut p = 0usize;
    if d.is_empty() {
        return Err("gzip: gol");
    }
    while p < d.len() {
        let h = d.get(p..p + 10).ok_or("gzip: antet tăiat")?;
        if h[0] != 0x1f || h[1] != 0x8b || h[2] != 8 {
            return Err("gzip: nu e un membru gzip (1f 8b 08)");
        }
        let flg = h[3];
        if flg & 0xe0 != 0 {
            return Err("gzip: biți rezervați în FLG");
        }
        p += 10;
        let inceput = p - 10;
        if flg & 4 != 0 {
            let x = d.get(p..p + 2).ok_or("gzip: FEXTRA tăiat")?;
            p += 2 + (x[0] as usize | (x[1] as usize) << 8);
        }
        for bit in [8u8, 16] {
            if flg & bit != 0 {
                let z = d.get(p..).and_then(|r| r.iter().position(|&b| b == 0)).ok_or("gzip: FNAME / FCOMMENT fără 0 la capăt")?;
                p += z + 1;
            }
        }
        if flg & 2 != 0 {
            let x = d.get(p..p + 2).ok_or("gzip: FHCRC tăiat")?;
            if (crc32(&d[inceput..p]) & 0xffff) as u16 != u16::from_le_bytes([x[0], x[1]]) {
                return Err("gzip: FHCRC greșit");
            }
            p += 2;
        }
        if p > d.len() {
            return Err("gzip: antet tăiat");
        }
        let start_o = o.len();
        let mut b = Biti { d, p, b: 0, n: 0 };
        match deflate(&mut b, &mut o) {
            Ok(()) => {}
            Err(Stop::Taiat) => return Err("gzip: date DEFLATE tăiate"),
            Err(Stop::Stricat) => return Err("gzip: date DEFLATE stricate"),
        }
        b.la_octet();
        p = b.p - (b.n / 8) as usize;
        let c = d.get(p..p + 8).ok_or("gzip: lipsesc CRC-32 / ISIZE")?;
        let crc = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        let isize = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        if crc != crc32(&o[start_o..]) {
            return Err("gzip: CRC-32 greșit");
        }
        if isize != (o.len() - start_o) as u32 {
            return Err("gzip: ISIZE greșit");
        }
        p += 8;
    }
    Ok(o)
}

/// Pagina GZIP a unui fișier Parquet: gzip (RFC 1952), iar dacă începe ca zlib (RFC 1950), zlib strict.
pub fn zlib_sau_gzip(d: &[u8]) -> Result<Vec<u8>, &'static str> {
    if d.len() >= 2 && d[0] == 0x1f && d[1] == 0x8b {
        return gzip(d);
    }
    if d.len() >= 2 && (d[0] as u32 * 256 + d[1] as u32) % 31 == 0 && d[0] & 15 == 8 {
        let mut o = Vec::new();
        let mut b = Biti { d, p: 2, b: 0, n: 0 };
        if d[1] & 0x20 != 0 {
            return Err("zlib: dicționar prestabilit");
        }
        deflate(&mut b, &mut o).map_err(|_| "zlib: date DEFLATE tăiate sau stricate")?;
        b.la_octet();
        let p = b.p - (b.n / 8) as usize;
        let s = d.get(p..p + 4).ok_or("zlib: lipsește Adler-32")?;
        if u32::from_be_bytes([s[0], s[1], s[2], s[3]]) != adler(&o) {
            return Err("zlib: Adler-32 greșit");
        }
        return Ok(o);
    }
    Err("gzip: nici gzip, nici zlib")
}
