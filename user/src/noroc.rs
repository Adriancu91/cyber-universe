//! A small random number generator for the games (P6-TUF-77, coada #76 of the TUF lab): xorshift64*, seeded from the
//! kernel's random bytes, or from `--samanta <n>` so that a test plays the same game every time.
//! Included with `#[path]`; our own code (the xorshift idea is public, from G. Marsaglia's paper).

pub struct Rng(u64);

impl Rng {
    /// `seed`: a fixed seed (tests), else the kernel's random bytes.
    pub fn new(seed: Option<u64>) -> Rng {
        let s = seed.unwrap_or_else(|| {
            let mut b = [0u8; 8];
            cyber_user::random(&mut b);
            u64::from_le_bytes(b)
        });
        Rng(s | 1)
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in 0..n (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The seed of `--samanta <n>` in the program's arguments, if any.
pub fn seed_arg() -> Option<u64> {
    let mut args = cyber_user::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--samanta" {
            return args.next().and_then(|n| n.parse().ok());
        }
    }
    None
}
