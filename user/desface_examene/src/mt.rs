//! Generatorul `random.Random` al lui Python, doar cât trebuie la C1: Mersenne Twister MT19937 (articolul public al lui
//! Matsumoto și Nishimura, 1998), semănarea cu un întreg (`init_by_array` pe cuvintele de 32 de biți ale numărului,
//! de la cel mai puțin semnificativ) și `shuffle` cu `_randbelow` (biții de sus ai lui `genrand_uint32`, cu respingere),
//! după comportamentul documentat al lui Python 3.12. Scris de noi; verificat pe vectori.

use alloc::vec::Vec;

pub struct Mt {
    st: [u32; 624],
    i: usize,
}

impl Mt {
    fn init_genrand(s: u32) -> Mt {
        let mut st = [0u32; 624];
        st[0] = s;
        for i in 1..624 {
            st[i] = 1812433253u32.wrapping_mul(st[i - 1] ^ (st[i - 1] >> 30)).wrapping_add(i as u32);
        }
        Mt { st, i: 624 }
    }

    fn init_by_array(cheie: &[u32]) -> Mt {
        let mut m = Mt::init_genrand(19650218);
        let (mut i, mut j) = (1usize, 0usize);
        let n = 624usize;
        let mut k = core::cmp::max(n, cheie.len());
        while k > 0 {
            let p = m.st[i - 1] ^ (m.st[i - 1] >> 30);
            m.st[i] = (m.st[i] ^ p.wrapping_mul(1664525)).wrapping_add(cheie[j]).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= n {
                m.st[0] = m.st[n - 1];
                i = 1;
            }
            if j >= cheie.len() {
                j = 0;
            }
            k -= 1;
        }
        k = n - 1;
        while k > 0 {
            let p = m.st[i - 1] ^ (m.st[i - 1] >> 30);
            m.st[i] = (m.st[i] ^ p.wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i >= n {
                m.st[0] = m.st[n - 1];
                i = 1;
            }
            k -= 1;
        }
        m.st[0] = 0x8000_0000;
        m
    }

    /// `random.Random(n)` pentru un întreg n ≥ 0 de cel mult 64 de biți.
    pub fn din_intreg(n: u64) -> Mt {
        let mut cheie: Vec<u32> = Vec::new();
        let mut x = n;
        while x > 0 {
            cheie.push(x as u32);
            x >>= 32;
        }
        if cheie.is_empty() {
            cheie.push(0);
        }
        Mt::init_by_array(&cheie)
    }

    pub fn u32(&mut self) -> u32 {
        if self.i >= 624 {
            for k in 0..624 {
                let y = (self.st[k] & 0x8000_0000) | (self.st[(k + 1) % 624] & 0x7fff_ffff);
                let mut v = self.st[(k + 397) % 624] ^ (y >> 1);
                if y & 1 != 0 {
                    v ^= 0x9908_b0df;
                }
                self.st[k] = v;
            }
            self.i = 0;
        }
        let mut y = self.st[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// `_randbelow(n)` pentru 1 ≤ n < 2³².
    pub fn sub(&mut self, n: u32) -> u32 {
        let k = 32 - n.leading_zeros();
        loop {
            let r = self.u32() >> (32 - k);
            if r < n {
                return r;
            }
        }
    }

    /// `shuffle(x)`.
    pub fn amesteca<T>(&mut self, x: &mut [T]) {
        let mut i = x.len();
        while i > 1 {
            i -= 1;
            let j = self.sub(i as u32 + 1) as usize;
            x.swap(i, j);
        }
    }
}
