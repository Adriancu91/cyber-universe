//! Generatorul lui Python, `random.Random(samanta)` (Python 3.12), cât folosește unealta S219
//! (`unelte/pachet_os_amestec.py`): `sample(range(n), k)`, apoi `randint(lo, hi)`.
//!
//! Scris după documentația Python 3.12 (modulul `random`) și după comportamentul lui, verificat în `tests/python.rs` pe
//! valori scoase din Python 3.12 (`tests/aur/python.txt`):
//! - pornirea: MT19937 cu „init_by_array” pe cuvintele de 32 de biți ale lui |samanta| ([`Mt19937::din_cheie`]);
//! - `getrandbits(k)`: cuvinte de 32 de biți, primul e partea de jos; ultimul își păstrează doar biții de sus de care e
//!   nevoie (`u32 >> (32 − rest)`);
//! - `_randbelow(n)`: `getrandbits(n.bit_length())` până iese sub n;
//! - `randint(a, b)` = `a + _randbelow(b − a + 1)`;
//! - `sample(range(n), k)`: dacă n ≤ 21 (+ 4^⌈log₄(3k)⌉ când k > 5), drumul „listă” (alege din listă și mută ultimul în
//!   gol), altfel drumul „mulțime” (trage până iese un indice nefolosit).

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::generator::Mt19937;

pub struct PyRandom {
    mt: Mt19937,
}

impl PyRandom {
    /// `random.Random(samanta)` pentru o sămânță întreagă (semnul nu contează: Python ia |samanta|).
    pub fn new(samanta: i128) -> Self {
        let mut n = samanta.unsigned_abs();
        let mut cheie = Vec::new();
        while n != 0 {
            cheie.push(n as u32);
            n >>= 32;
        }
        if cheie.is_empty() {
            cheie.push(0);
        }
        PyRandom { mt: Mt19937::din_cheie(&cheie) }
    }

    /// `getrandbits(k)`, k ≤ 128.
    pub fn getrandbits(&mut self, k: u32) -> u128 {
        assert!(k <= 128);
        if k == 0 {
            return 0;
        }
        if k <= 32 {
            return (self.mt.u32() >> (32 - k)) as u128;
        }
        let mut r: u128 = 0;
        let mut rest = k;
        let mut loc = 0;
        while rest > 0 {
            let mut w = self.mt.u32();
            if rest < 32 {
                w >>= 32 - rest;
            }
            r |= (w as u128) << loc;
            loc += 32;
            rest = rest.saturating_sub(32);
        }
        r
    }

    /// `_randbelow(n)`, n > 0.
    pub fn randbelow(&mut self, n: u128) -> u128 {
        assert!(n > 0);
        let k = 128 - n.leading_zeros();
        loop {
            let r = self.getrandbits(k);
            if r < n {
                return r;
            }
        }
    }

    /// `randint(a, b)`, a ≤ b.
    pub fn randint(&mut self, a: i64, b: i64) -> Result<i64, String> {
        if b < a {
            return Err(alloc::format!("randint({}, {}): interval gol", a, b));
        }
        let latime = (b as i128 - a as i128 + 1) as u128;
        Ok((a as i128 + self.randbelow(latime) as i128) as i64)
    }

    /// `random()`: un număr real în [0, 1) din două cuvinte (`a >> 5`, `b >> 6`), ca `genrand_res53` din Python.
    pub fn random(&mut self) -> f64 {
        let a = (self.mt.u32() >> 5) as f64;
        let b = (self.mt.u32() >> 6) as f64;
        (a * 67108864.0 + b) * (1.0 / 9007199254740992.0)
    }

    /// `randrange(n)`, n > 0 (= `_randbelow(n)`).
    pub fn randrange(&mut self, n: u64) -> u64 {
        self.randbelow(n as u128) as u64
    }

    /// `choice(seq)` pentru o listă de lungime `n`: indicele ales (= `_randbelow(n)`).
    pub fn choice(&mut self, n: usize) -> usize {
        self.randbelow(n as u128) as usize
    }

    /// `choices(populatie, greutati)[0]`, cu sumele cumulate `cumulate` (făcute ca `itertools.accumulate`, de la stânga):
    /// `bisect_right(cumulate, random() * total, 0, n − 1)`, unde `total = cumulate[n − 1] + 0.0`.
    pub fn choices_unu(&mut self, cumulate: &[f64]) -> usize {
        let n = cumulate.len();
        assert!(n > 0);
        let total = cumulate[n - 1] + 0.0;
        let x = self.random() * total;
        let (mut lo, mut hi) = (0usize, n - 1);
        while lo < hi {
            let mij = (lo + hi) / 2;
            if x < cumulate[mij] {
                hi = mij;
            } else {
                lo = mij + 1;
            }
        }
        lo
    }

    /// `sample(range(n), k)`.
    pub fn sample(&mut self, n: u64, k: u64) -> Result<Vec<u64>, String> {
        if k > n {
            return Err(String::from("sample: mai multe alese decât elemente"));
        }
        if k > (1u64 << 40) {
            return Err(String::from("sample: k prea mare (pragul cu logaritm e scris pe întregi până la 2^40)"));
        }
        let mut setsize: u64 = 21;
        if k > 5 {
            // ⌈log₄(3k)⌉: 3k nu e niciodată o putere a lui 4 (nu se împarte la 3), deci e cel mai mic e cu 4^e > 3k.
            let mut e = 0u32;
            while 4u128.pow(e) <= 3 * k as u128 {
                e += 1;
            }
            setsize += 4u64.pow(e);
        }
        let mut rez = Vec::with_capacity(k as usize);
        if n <= setsize {
            let mut lista: Vec<u64> = (0..n).collect();
            for i in 0..k {
                let j = self.randbelow((n - i) as u128) as usize;
                rez.push(lista[j]);
                lista[j] = lista[(n - i - 1) as usize];
            }
        } else {
            let mut alese = BTreeSet::new();
            for _ in 0..k {
                let mut j = self.randbelow(n as u128) as u64;
                while alese.contains(&j) {
                    j = self.randbelow(n as u128) as u64;
                }
                alese.insert(j);
                rez.push(j);
            }
        }
        Ok(rez)
    }
}
