//! Dezarhivarea bzip2 (runda a zecea, veriga 1 din `../WIKI-NOU.md`), scrisă de noi după descrierea publică a
//! formatului (`../PROVENIENTA.md`): fluxul `BZh1`…`BZh9`, blocurile cu semnătura `0x314159265359`, tabelele Huffman
//! (2–6 grupe, câte una la 50 de simboluri), mutarea în față (MTF) cu șirurile RUNA / RUNB, transformarea
//! Burrows–Wheeler inversă și, la urmă, repetițiile „4 octeți la fel + numărul lor”. CRC-ul fiecărui bloc și CRC-ul
//! întregului flux sunt verificate (CRC-32 cu polinomul `0x04C11DB7`, de la bitul cel mai semnificativ).
//! Mai multe fluxuri lipite (ca arhiva „multistream” a Wikipediei) se citesc unul după altul.
//!
//! Nu face: blocurile „randomizate” (o variantă veche, scoasă din programul obișnuit de mult): sunt refuzate cu
//! [`Eroare::Randomizat`]. Fără `std`, fără dependențe.

use alloc::vec;
use alloc::vec::Vec;

/// De ce nu s-a putut dezarhiva.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Eroare {
    /// Lipsește `BZh` + nivelul 1–9 la începutul unui flux.
    Antet,
    /// Datele s-au terminat în mijlocul unui bloc sau al sfârșitului de flux.
    Scurt,
    /// O semnătură de bloc / de sfârșit greșită.
    Semnatura,
    /// Un bloc „randomizat” (varianta veche; nu e folosită de programul obișnuit).
    Randomizat,
    /// Un câmp în afara limitelor (grupe, selectori, lungimi de cod, `origPtr`, mărimea blocului).
    Camp(&'static str),
    /// CRC-ul unui bloc nu se potrivește (numărul blocului în flux, de la 0).
    CrcBloc(usize),
    /// CRC-ul întregului flux nu se potrivește.
    CrcFlux,
    /// După un flux întreg urmează octeți care nu sunt un flux nou.
    Coada,
}

/// De unde vin octeții arhivei (o felie, un fișier citit pe bucăți).
pub trait Sursa {
    /// Următorul octet, sau `None` la sfârșit.
    fn octet(&mut self) -> Option<u8>;
}

/// O felie de octeți ca [`Sursa`].
pub struct Felie<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Felie<'a> {
    /// Sursa care citește felia de la început.
    pub fn noua(b: &'a [u8]) -> Self {
        Felie { b, i: 0 }
    }
}

impl Sursa for Felie<'_> {
    fn octet(&mut self) -> Option<u8> {
        let r = self.b.get(self.i).copied();
        self.i += 1;
        r
    }
}

/// Tabelul CRC-32 al bzip2 (polinomul `0x04C11DB7`, deplasare la stânga).
fn tabel_crc() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (i, v) in t.iter_mut().enumerate() {
        let mut c = (i as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
        }
        *v = c;
    }
    t
}

/// CRC-32 în felul bzip2 al unui șir de octeți (folosit și de probe).
pub fn crc32(date: &[u8]) -> u32 {
    let t = tabel_crc();
    let mut c = 0xFFFF_FFFFu32;
    for &b in date {
        c = (c << 8) ^ t[((c >> 24) as u8 ^ b) as usize];
    }
    !c
}

struct Biti<S: Sursa> {
    s: S,
    buf: u64,
    n: u32,
}

impl<S: Sursa> Biti<S> {
    fn biti(&mut self, k: u32) -> Result<u32, Eroare> {
        debug_assert!(k <= 32);
        while self.n < k {
            let b = self.s.octet().ok_or(Eroare::Scurt)?;
            self.buf = (self.buf << 8) | b as u64;
            self.n += 8;
        }
        self.n -= k;
        Ok(((self.buf >> self.n) & ((1u64 << k) - 1)) as u32)
    }
    fn bit(&mut self) -> Result<bool, Eroare> {
        Ok(self.biti(1)? == 1)
    }
    fn biti48(&mut self) -> Result<u64, Eroare> {
        let a = self.biti(24)? as u64;
        Ok((a << 24) | self.biti(24)? as u64)
    }
    /// Sare la granița următorului octet (după sfârșitul unui flux).
    fn aliniaza(&mut self) {
        self.n -= self.n % 8;
    }
    /// Următorul octet întreg, după aliniere, sau `None` la sfârșitul datelor.
    fn octet_aliniat(&mut self) -> Option<u8> {
        if self.n >= 8 {
            self.n -= 8;
            Some((self.buf >> self.n) as u8)
        } else {
            self.s.octet()
        }
    }
}

/// Un tabel Huffman canonic: codurile se dau în ordinea lungimii, iar la aceeași lungime în ordinea simbolului.
struct Huffman {
    min: u32,
    max: u32,
    /// `limita[l]` = cel mai mare cod de lungime `l` (+1 față de primul cod liber), `baza[l]` = poziția primului simbol
    /// de lungime `l` în `simboluri` minus primul cod de lungime `l`.
    limita: [i64; 22],
    baza: [i64; 22],
    simboluri: Vec<u16>,
}

impl Huffman {
    fn nou(lungimi: &[u8]) -> Self {
        let min = *lungimi.iter().min().unwrap() as u32;
        let max = *lungimi.iter().max().unwrap() as u32;
        let mut simboluri = Vec::with_capacity(lungimi.len());
        let mut limita = [-1i64; 22];
        let mut baza = [0i64; 22];
        let mut cod: i64 = 0;
        for l in min..=max {
            let start = simboluri.len() as i64;
            for (s, &x) in lungimi.iter().enumerate() {
                if x as u32 == l {
                    simboluri.push(s as u16);
                }
            }
            let cate = simboluri.len() as i64 - start;
            baza[l as usize] = start - cod;
            cod += cate;
            limita[l as usize] = cod - 1;
            cod <<= 1;
        }
        Huffman { min, max, limita, baza, simboluri }
    }
    fn citeste<S: Sursa>(&self, b: &mut Biti<S>) -> Result<u16, Eroare> {
        let mut l = self.min;
        let mut cod = b.biti(l)? as i64;
        loop {
            if cod <= self.limita[l as usize] {
                let i = self.baza[l as usize] + cod;
                return self.simboluri.get(i as usize).copied().ok_or(Eroare::Camp("cod Huffman"));
            }
            l += 1;
            if l > self.max {
                return Err(Eroare::Camp("cod Huffman"));
            }
            cod = (cod << 1) | b.biti(1)? as i64;
        }
    }
}

/// Dezarhivatorul, bloc cu bloc (pentru arhive mari: ieșirea unui bloc are cel mult câteva zeci de MB).
pub struct Decodor<S: Sursa> {
    b: Biti<S>,
    /// Nivelul fluxului curent (1–9), sau 0 între fluxuri.
    nivel: u32,
    crc_flux: u32,
    bloc_in_flux: usize,
    tabel: [u32; 256],
    tt: Vec<u32>,
    gata: bool,
    /// Câte fluxuri s-au citit până acum.
    pub fluxuri: usize,
    /// Câte blocuri s-au citit până acum (în toate fluxurile).
    pub blocuri: usize,
}

impl<S: Sursa> Decodor<S> {
    /// Un dezarhivator peste o sursă care începe cu `BZh`.
    pub fn nou(s: S) -> Self {
        Decodor {
            b: Biti { s, buf: 0, n: 0 },
            nivel: 0,
            crc_flux: 0,
            bloc_in_flux: 0,
            tabel: tabel_crc(),
            tt: Vec::new(),
            gata: false,
            fluxuri: 0,
            blocuri: 0,
        }
    }

    /// Sursa de dedesubt (de exemplu ca să citești ce a rămas după ultimul flux).
    pub fn sursa(&mut self) -> &mut S {
        &mut self.b.s
    }

    fn antet(&mut self, primul: Option<u8>) -> Result<bool, Eroare> {
        let b0 = match primul {
            Some(x) => x,
            None => return Ok(false),
        };
        let b1 = self.b.octet_aliniat().ok_or(Eroare::Antet)?;
        let b2 = self.b.octet_aliniat().ok_or(Eroare::Antet)?;
        let b3 = self.b.octet_aliniat().ok_or(Eroare::Antet)?;
        if b0 != b'B' || b1 != b'Z' || b2 != b'h' || !(b'1'..=b'9').contains(&b3) {
            return Err(if self.fluxuri == 0 { Eroare::Antet } else { Eroare::Coada });
        }
        self.nivel = (b3 - b'0') as u32;
        self.crc_flux = 0;
        self.bloc_in_flux = 0;
        Ok(true)
    }

    /// Adaugă la `iesire` octeții blocului următor. Întoarce `false` când arhiva s-a terminat (după ultimul flux).
    pub fn bloc_urmator(&mut self, iesire: &mut Vec<u8>) -> Result<bool, Eroare> {
        loop {
            if self.gata {
                return Ok(false);
            }
            if self.nivel == 0 {
                let p = self.b.octet_aliniat();
                if !self.antet(p)? {
                    if self.fluxuri == 0 {
                        return Err(Eroare::Antet);
                    }
                    self.gata = true;
                    return Ok(false);
                }
            }
            let semn = self.b.biti48()?;
            if semn == 0x1772_4538_5090 {
                let crc = self.b.biti(32)?;
                if crc != self.crc_flux {
                    return Err(Eroare::CrcFlux);
                }
                self.fluxuri += 1;
                self.nivel = 0;
                self.b.aliniaza();
                continue;
            }
            if semn != 0x3141_5926_5359 {
                return Err(Eroare::Semnatura);
            }
            let crc = self.b.biti(32)?;
            let start = iesire.len();
            self.bloc(iesire)?;
            let mut c = 0xFFFF_FFFFu32;
            for &x in &iesire[start..] {
                c = (c << 8) ^ self.tabel[((c >> 24) as u8 ^ x) as usize];
            }
            if !c != crc {
                return Err(Eroare::CrcBloc(self.bloc_in_flux));
            }
            self.crc_flux = self.crc_flux.rotate_left(1) ^ crc;
            self.bloc_in_flux += 1;
            self.blocuri += 1;
            return Ok(true);
        }
    }

    fn bloc(&mut self, iesire: &mut Vec<u8>) -> Result<(), Eroare> {
        let b = &mut self.b;
        if b.bit()? {
            return Err(Eroare::Randomizat);
        }
        let orig = b.biti(24)? as usize;
        // octeții folosiți în bloc
        let mari = b.biti(16)?;
        let mut folosite: Vec<u8> = Vec::with_capacity(256);
        for i in 0..16 {
            if mari & (0x8000 >> i) != 0 {
                let mici = b.biti(16)?;
                for j in 0..16 {
                    if mici & (0x8000 >> j) != 0 {
                        folosite.push((i * 16 + j) as u8);
                    }
                }
            }
        }
        if folosite.is_empty() {
            return Err(Eroare::Camp("niciun octet folosit"));
        }
        let alfabet = folosite.len() + 2;
        let grupe = b.biti(3)? as usize;
        if !(2..=6).contains(&grupe) {
            return Err(Eroare::Camp("numărul grupelor"));
        }
        let nsel = b.biti(15)? as usize;
        if nsel == 0 {
            return Err(Eroare::Camp("numărul selectorilor"));
        }
        let mut mtf_g: Vec<u8> = (0..grupe as u8).collect();
        let mut selectori = Vec::with_capacity(nsel.min(18_002));
        for _ in 0..nsel {
            let mut j = 0usize;
            while b.bit()? {
                j += 1;
                if j >= grupe {
                    return Err(Eroare::Camp("selector"));
                }
            }
            let v = mtf_g[j];
            mtf_g.copy_within(0..j, 1);
            mtf_g[0] = v;
            if selectori.len() < 18_002 {
                selectori.push(v);
            }
        }
        let mut tabele = Vec::with_capacity(grupe);
        for _ in 0..grupe {
            let mut l = b.biti(5)? as i32;
            let mut lungimi = vec![0u8; alfabet];
            for x in lungimi.iter_mut() {
                loop {
                    if !(1..=20).contains(&l) {
                        return Err(Eroare::Camp("lungimea codului"));
                    }
                    if !b.bit()? {
                        break;
                    }
                    l += if b.bit()? { -1 } else { 1 };
                }
                *x = l as u8;
            }
            tabele.push(Huffman::nou(&lungimi));
        }
        // simbolurile: MTF + RUNA/RUNB, până la sfârșitul blocului
        let max = self.nivel as usize * 100_000;
        let tt = &mut self.tt;
        tt.clear();
        let mut mtf: [u8; 256] = [0; 256];
        for (i, v) in mtf.iter_mut().enumerate() {
            *v = i as u8;
        }
        let mut numar = [0usize; 256];
        let sfarsit = (alfabet - 1) as u16;
        let mut run: usize = 0;
        let mut pondere: usize = 1;
        let mut in_grupa = 0usize;
        let mut g = 0usize;
        loop {
            if in_grupa == 0 {
                if g >= selectori.len() {
                    return Err(Eroare::Camp("prea puțini selectori"));
                }
                in_grupa = 50;
                g += 1;
            }
            in_grupa -= 1;
            let s = tabele[selectori[g - 1] as usize].citeste(b)?;
            if s <= 1 {
                if pondere > max {
                    return Err(Eroare::Camp("șir RUNA/RUNB prea lung"));
                }
                run += pondere << s;
                pondere <<= 1;
                continue;
            }
            if run > 0 {
                let v = folosite[mtf[0] as usize];
                if tt.len() + run > max {
                    return Err(Eroare::Camp("blocul e prea mare"));
                }
                numar[v as usize] += run;
                for _ in 0..run {
                    tt.push(v as u32);
                }
                run = 0;
                pondere = 1;
            }
            if s == sfarsit {
                break;
            }
            let k = (s - 1) as usize;
            let m = mtf[k];
            mtf.copy_within(0..k, 1);
            mtf[0] = m;
            let v = folosite[m as usize];
            if tt.len() >= max {
                return Err(Eroare::Camp("blocul e prea mare"));
            }
            numar[v as usize] += 1;
            tt.push(v as u32);
        }
        let n = tt.len();
        if orig >= n.max(1) {
            return Err(Eroare::Camp("origPtr"));
        }
        // BWT inversă: în biții de sus ai lui tt[j] se pune poziția din care vine j
        let mut start = [0usize; 256];
        let mut s = 0;
        for i in 0..256 {
            start[i] = s;
            s += numar[i];
        }
        for i in 0..n {
            let v = (tt[i] & 0xFF) as usize;
            tt[start[v]] |= (i as u32) << 8;
            start[v] += 1;
        }
        // repetițiile: după 4 octeți la fel vine numărul celor în plus
        let mut poz = (tt[orig] >> 8) as usize;
        let mut ultim: i32 = -1;
        let mut la_fel = 0u32;
        iesire.reserve(n);
        for _ in 0..n {
            let x = tt[poz];
            let v = (x & 0xFF) as u8;
            poz = (x >> 8) as usize;
            if la_fel == 4 {
                for _ in 0..v {
                    iesire.push(ultim as u8);
                }
                la_fel = 0;
                ultim = -1;
                continue;
            }
            if v as i32 == ultim {
                la_fel += 1;
            } else {
                ultim = v as i32;
                la_fel = 1;
            }
            iesire.push(v);
        }
        Ok(())
    }
}

/// Dezarhivează o arhivă întreagă aflată în memorie (unul sau mai multe fluxuri lipite).
pub fn dezarhiveaza(arhiva: &[u8]) -> Result<Vec<u8>, Eroare> {
    let mut d = Decodor::nou(Felie::noua(arhiva));
    let mut out = Vec::new();
    while d.bloc_urmator(&mut out)? {}
    Ok(out)
}
