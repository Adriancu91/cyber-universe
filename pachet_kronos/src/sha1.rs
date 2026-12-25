//! SHA-1 (standardul public FIPS 180-4), scris de noi: doar pentru numele fișierelor din cache ale lui Kronos
//! (`module/model_continuu.py` `amprenta`: primele 16 cifre hex ale SHA-1). Nu e folosit ca protecție.
//! Verificat în `tests/simboluri.rs` pe vectorii clasici (șirul gol, „abc”, mesajul de 448 de biți, un milion de „a”),
//! cu valorile date de `hashlib` din Python.

pub struct Sha1 {
    h: [u32; 5],
    bloc: [u8; 64],
    n: usize,
    lungime: u64,
}

impl Default for Sha1 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha1 {
    pub fn new() -> Self {
        Sha1 { h: [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0], bloc: [0; 64], n: 0, lungime: 0 }
    }

    fn comprima(&mut self) {
        let mut w = [0u32; 80];
        for (i, x) in w.iter_mut().take(16).enumerate() {
            *x = u32::from_be_bytes([self.bloc[4 * i], self.bloc[4 * i + 1], self.bloc[4 * i + 2], self.bloc[4 * i + 3]]);
        }
        for t in 16..80 {
            w[t] = (w[t - 3] ^ w[t - 8] ^ w[t - 14] ^ w[t - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.h;
        for (t, &wt) in w.iter().enumerate() {
            let (f, k) = match t {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let tmp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wt);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        for (h, x) in self.h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(x);
        }
    }

    pub fn actualizeaza(&mut self, date: &[u8]) {
        for &x in date {
            self.bloc[self.n] = x;
            self.n += 1;
            if self.n == 64 {
                self.comprima();
                self.n = 0;
            }
        }
        self.lungime = self.lungime.wrapping_add(date.len() as u64);
    }

    pub fn termina(mut self) -> [u8; 20] {
        let biti = self.lungime.wrapping_mul(8);
        self.actualizeaza(&[0x80]);
        while self.n != 56 {
            self.actualizeaza(&[0]);
        }
        let b = biti.to_be_bytes();
        for x in b {
            self.bloc[self.n] = x;
            self.n += 1;
        }
        self.comprima();
        let mut out = [0u8; 20];
        for (i, h) in self.h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&h.to_be_bytes());
        }
        out
    }
}
