//! SHA-256 după standardul public FIPS 180-4 (NIST, 2015), §4.1.2 (funcțiile), §4.2.2 (constantele),
//! §5.1.1 (completarea), §5.3.3 (valoarea de pornire), §6.2.2 (calculul). Scris de noi, fără dependențe.

use alloc::string::String;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const H0: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];

/// Calculul pe bucăți: `actualizeaza` de oricâte ori, apoi `termina`.
#[derive(Clone)]
pub struct Sha256 {
    h: [u32; 8],
    bloc: [u8; 64],
    n_bloc: usize,
    octeti: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Sha256 { h: H0, bloc: [0; 64], n_bloc: 0, octeti: 0 }
    }

    fn comprima(h: &mut [u32; 8], b: &[u8; 64]) {
        let mut w = [0u32; 64];
        for t in 0..16 {
            w[t] = u32::from_be_bytes([b[4 * t], b[4 * t + 1], b[4 * t + 2], b[4 * t + 3]]);
        }
        for t in 16..64 {
            let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
            let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
            w[t] = w[t - 16].wrapping_add(s0).wrapping_add(w[t - 7]).wrapping_add(s1);
        }
        let [mut a, mut bb, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for t in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[t]).wrapping_add(w[t]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & bb) ^ (a & c) ^ (bb & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = bb;
            bb = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, bb, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }

    pub fn actualizeaza(&mut self, mut date: &[u8]) {
        self.octeti = self.octeti.wrapping_add(date.len() as u64);
        if self.n_bloc > 0 {
            let n = (64 - self.n_bloc).min(date.len());
            self.bloc[self.n_bloc..self.n_bloc + n].copy_from_slice(&date[..n]);
            self.n_bloc += n;
            date = &date[n..];
            if self.n_bloc < 64 {
                return;
            }
            let b = self.bloc;
            Self::comprima(&mut self.h, &b);
            self.n_bloc = 0;
        }
        while date.len() >= 64 {
            let mut b = [0u8; 64];
            b.copy_from_slice(&date[..64]);
            Self::comprima(&mut self.h, &b);
            date = &date[64..];
        }
        self.bloc[..date.len()].copy_from_slice(date);
        self.n_bloc = date.len();
    }

    pub fn termina(mut self) -> [u8; 32] {
        let biti = self.octeti.wrapping_mul(8);
        // §5.1.1: un bit 1, zerouri până la 56 mod 64, apoi lungimea în biți pe 64 de biți (big-endian).
        let mut coada = [0u8; 72];
        coada[0] = 0x80;
        let zerouri = (55usize.wrapping_sub(self.n_bloc)) % 64;
        let n = 1 + zerouri;
        coada[n..n + 8].copy_from_slice(&biti.to_be_bytes());
        let octeti = self.octeti;
        self.actualizeaza(&coada[..n + 8]);
        self.octeti = octeti;
        debug_assert_eq!(self.n_bloc, 0);
        let mut out = [0u8; 32];
        for (i, x) in self.h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
        }
        out
    }
}

/// Suma unui șir de octeți, dintr-odată.
pub fn sha256(date: &[u8]) -> [u8; 32] {
    let mut s = Sha256::new();
    s.actualizeaza(date);
    s.termina()
}

/// Suma scrisă cu litere mici, în hexazecimal (64 de caractere), ca în `SHA256SUMS`.
pub fn hex(d: &[u8; 32]) -> String {
    const C: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for b in d {
        s.push(C[(b >> 4) as usize] as char);
        s.push(C[(b & 15) as usize] as char);
    }
    s
}

pub fn sha256_hex(date: &[u8]) -> String {
    hex(&sha256(date))
}
