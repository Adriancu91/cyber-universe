//! Generatorul de numere al procesorului, așa cum îl folosește unealta lui Kronos (`torch.Generator("cpu")`):
//! Mersenne Twister MT19937 (Matsumoto & Nishimura, „Mersenne Twister: a 623-dimensionally equidistributed uniform
//! pseudo-random number generator”, ACM TOMACS 8(1), 1998; aceeași definiție e în standardul C++ `std::mt19937`,
//! ISO/IEC 14882 [rand.eng.mers]), plus felul în care PyTorch face din tragerile de 32 de biți numerele de care are
//! nevoie unealta. Regulile acelea (care tragere e partea de sus, de la ce interval se iau 64 de biți) sunt scrise după
//! comportamentul măsurat al PyTorch 2.14.1 pe procesor și verificate în `tests/generator.rs` față de valori scoase din
//! PyTorch (`tests/aur/generator.txt`); vezi `FORMAT.md` §4.

const N: usize = 624;
const M: usize = 397;
const MATRICE_A: u32 = 0x9908_b0df;
const SUS: u32 = 0x8000_0000;
const JOS: u32 = 0x7fff_ffff;

/// MT19937 pe 32 de biți.
#[derive(Clone)]
pub struct Mt19937 {
    stare: [u32; N],
    i: usize,
}

impl Mt19937 {
    /// Pornirea cu o sămânță: PyTorch ține sămânța pe 64 de biți, dar MT19937 o ia doar pe cei 32 de jos
    /// (`manual_seed(2**40 + 7)` dă aceleași numere ca `manual_seed(7)`; probat în teste).
    pub fn new(samanta: u64) -> Self {
        let mut stare = [0u32; N];
        stare[0] = samanta as u32;
        for j in 1..N {
            let x = stare[j - 1];
            stare[j] = 1_812_433_253u32.wrapping_mul(x ^ (x >> 30)).wrapping_add(j as u32);
        }
        Mt19937 { stare, i: N }
    }

    /// Pornirea cu o cheie de mai multe cuvinte de 32 de biți („init_by_array” din definiția de referință a autorilor,
    /// 2002): întâi pornirea cu 19650218, apoi două treceri care amestecă cheia în stare. Așa își pornește Python
    /// `random.Random(n)`: cheia = cuvintele de 32 de biți ale lui |n|, de jos în sus (cel puțin unul).
    pub fn din_cheie(cheie: &[u32]) -> Self {
        let mut g = Mt19937::new(19_650_218);
        let s = &mut g.stare;
        let lung = cheie.len().max(1);
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..N.max(lung) {
            let x = s[i - 1] ^ (s[i - 1] >> 30);
            let c = cheie.get(j).copied().unwrap_or(0);
            s[i] = (s[i] ^ x.wrapping_mul(1_664_525)).wrapping_add(c).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                s[0] = s[N - 1];
                i = 1;
            }
            if j >= lung {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            let x = s[i - 1] ^ (s[i - 1] >> 30);
            s[i] = (s[i] ^ x.wrapping_mul(1_566_083_941)).wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                s[0] = s[N - 1];
                i = 1;
            }
        }
        s[0] = 0x8000_0000;
        g.i = N;
        g
    }

    fn rasuceste(&mut self) {
        for k in 0..N {
            let y = (self.stare[k] & SUS) | (self.stare[(k + 1) % N] & JOS);
            let mut v = self.stare[(k + M) % N] ^ (y >> 1);
            if y & 1 != 0 {
                v ^= MATRICE_A;
            }
            self.stare[k] = v;
        }
        self.i = 0;
    }

    /// Următoarea tragere de 32 de biți (cu „temperarea” din articol).
    pub fn u32(&mut self) -> u32 {
        if self.i >= N {
            self.rasuceste();
        }
        let mut y = self.stare[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// 64 de biți din două trageri: prima e partea de sus, a doua partea de jos.
    pub fn u64(&mut self) -> u64 {
        let sus = self.u32() as u64;
        let jos = self.u32() as u64;
        (sus << 32) | jos
    }

    /// `torch.randint(interval, …)` pe procesor, un element: restul împărțirii la interval al unei trageri de 32 de
    /// biți sub `PRAG_64` și al uneia de 64 de biți de la el în sus.
    pub fn randint(&mut self, interval: u64) -> u64 {
        debug_assert!(interval > 0);
        if interval >= PRAG_64 {
            self.u64() % interval
        } else {
            self.u32() as u64 % interval
        }
    }

    /// `torch.rand(…, dtype=torch.float64)` pe procesor, un element: cei 53 de biți de jos ai unei trageri de 64 de biți,
    /// înmulțiți cu 2^-53 (în [0, 1)).
    pub fn f64_0_1(&mut self) -> f64 {
        let x = self.u64() & ((1u64 << 53) - 1);
        x as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// De la ce interval `randint` ia 64 de biți (măsurat; vezi `FORMAT.md` §4 și testul `pragul_randint`).
pub const PRAG_64: u64 = 1 << 28;
