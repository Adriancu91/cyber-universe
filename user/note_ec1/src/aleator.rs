//! `random.Random(samanta)` din Python (Mersenne Twister MT19937, după articolul public Matsumoto & Nishimura, 1998)
//! și `sample` din Python 3.12, cât trebuie ca alegerea celor 20 de răspunsuri (`random.Random(2216).sample(..., 20)`)
//! să iasă aceeași ca în Windows.

use alloc::vec;
use alloc::vec::Vec;

const N: usize = 624;
const M: usize = 397;

pub struct RandomPy {
    mt: [u32; N],
    i: usize,
}

impl RandomPy {
    fn init_genrand(s: u32) -> [u32; N] {
        let mut mt = [0u32; N];
        mt[0] = s;
        for i in 1..N {
            mt[i] = 1812433253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        mt
    }

    /// `random.Random(samanta)` pentru o sămânță întreagă ≥ 0: cheia = cuvintele de 32 de biți ale lui |samanta|,
    /// de la cel mai puțin semnificativ (0 → cheia [0]).
    pub fn new(samanta: u64) -> Self {
        let mut cheie: Vec<u32> = Vec::new();
        let mut s = samanta;
        while s > 0 {
            cheie.push(s as u32);
            s >>= 32;
        }
        if cheie.is_empty() {
            cheie.push(0);
        }
        let mut mt = Self::init_genrand(19650218);
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..N.max(cheie.len()) {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1664525))
                .wrapping_add(cheie[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
            if j >= cheie.len() {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        RandomPy { mt, i: N }
    }

    fn genrand(&mut self) -> u32 {
        if self.i >= N {
            for k in 0..N {
                let y = (self.mt[k] & 0x8000_0000) | (self.mt[(k + 1) % N] & 0x7fff_ffff);
                let mut v = self.mt[(k + M) % N] ^ (y >> 1);
                if y & 1 == 1 {
                    v ^= 0x9908_b0df;
                }
                self.mt[k] = v;
            }
            self.i = 0;
        }
        let mut y = self.mt[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// `getrandbits(k)` pentru k ≤ 64 (cuvintele de 32 de biți, cel mai puțin semnificativ întâi).
    pub fn getrandbits(&mut self, k: u32) -> u64 {
        assert!(k <= 64);
        if k == 0 {
            return 0;
        }
        if k <= 32 {
            return (self.genrand() >> (32 - k)) as u64;
        }
        let jos = self.genrand() as u64;
        let sus = (self.genrand() >> (64 - k)) as u64;
        jos | (sus << 32)
    }

    /// `_randbelow(n)` (varianta cu `getrandbits`, n ≥ 1).
    pub fn randbelow(&mut self, n: u64) -> u64 {
        let k = 64 - n.leading_zeros();
        let mut r = self.getrandbits(k);
        while r >= n {
            r = self.getrandbits(k);
        }
        r
    }

    /// `sample(range(n), k)` din Python 3.12: indicii aleși, în ordinea alegerii. `None` dacă k > n (Python: ValueError).
    pub fn sample(&mut self, n: usize, k: usize) -> Option<Vec<usize>> {
        if k > n {
            return None;
        }
        let mut setsize = 21usize;
        if k > 5 {
            // 4 ** ceil(log(3k, 4)); 3k nu e niciodată o putere a lui 4, deci e cea mai mică putere a lui 4 peste 3k
            let mut p = 1usize;
            while p <= 3 * k {
                p *= 4;
            }
            setsize += p;
        }
        let mut r = Vec::with_capacity(k);
        if n <= setsize {
            let mut pool: Vec<usize> = (0..n).collect();
            for i in 0..k {
                let j = self.randbelow((n - i) as u64) as usize;
                r.push(pool[j]);
                pool[j] = pool[n - i - 1];
            }
        } else {
            let mut ales = vec![false; n];
            for _ in 0..k {
                let mut j = self.randbelow(n as u64) as usize;
                while ales[j] {
                    j = self.randbelow(n as u64) as usize;
                }
                ales[j] = true;
                r.push(j);
            }
        }
        Some(r)
    }
}
