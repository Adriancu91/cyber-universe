//! Reading bits, most significant first.

pub struct Bits<'a> {
    b: &'a [u8],
    /// In bits.
    at: usize,
}

impl<'a> Bits<'a> {
    pub fn new(b: &'a [u8]) -> Bits<'a> {
        Bits { b, at: 0 }
    }
    /// Bytes read so far (a started byte counts).
    pub fn bytes(&self) -> usize {
        self.at.div_ceil(8)
    }
    pub fn align(&mut self) {
        self.at = self.at.div_ceil(8) * 8;
    }
    fn left(&self) -> usize {
        (self.b.len() * 8).saturating_sub(self.at)
    }
    /// Up to 32 bits.
    pub fn u(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        if n > 32 || self.left() < n as usize {
            return None;
        }
        let byte = self.at / 8;
        let mut w = [0u8; 8];
        let end = (byte + 8).min(self.b.len());
        w[..end - byte].copy_from_slice(&self.b[byte..end]);
        let v = u64::from_be_bytes(w) << (self.at % 8);
        self.at += n as usize;
        Some((v >> (64 - n)) as u32)
    }
    /// Up to 64 bits.
    pub fn u64(&mut self, n: u32) -> Option<u64> {
        if n <= 32 {
            return self.u(n).map(u64::from);
        }
        let hi = self.u(n - 32)? as u64;
        Some(hi << 32 | self.u(32)? as u64)
    }
    /// A signed number of `n` bits (up to 33).
    pub fn s(&mut self, n: u32) -> Option<i64> {
        if n == 0 {
            return Some(0);
        }
        let v = self.u64(n)? as i64;
        Some(v << (64 - n) >> (64 - n))
    }
    pub fn bit(&mut self) -> Option<bool> {
        self.u(1).map(|v| v == 1)
    }
    /// Zeros up to a one (the one is read too); at most `most` zeros.
    pub fn unary(&mut self, most: u32) -> Option<u32> {
        let mut n = 0u32;
        loop {
            let byte = *self.b.get(self.at / 8)?;
            let rest = byte << (self.at % 8);
            let avail = 8 - (self.at % 8) as u32;
            if rest == 0 {
                n += avail;
                self.at += avail as usize;
            } else {
                let z = rest.leading_zeros();
                n += z;
                self.at += z as usize + 1;
                return if n > most { None } else { Some(n) };
            }
            if n > most {
                return None;
            }
        }
    }
    pub fn skip(&mut self, n: usize) -> Option<()> {
        if self.left() < n {
            return None;
        }
        self.at += n;
        Some(())
    }
}
