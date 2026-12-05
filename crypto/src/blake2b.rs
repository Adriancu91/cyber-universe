//! BLAKE2b (RFC 7693), unkeyed or keyed, output 1..=64 bytes. Written from the RFC; checked with its vector and the
//! ones of the reference test file. Needed by Argon2 (P6-TUF-28, the vault).

const IV: [u64; 8] = [
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];

const SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

#[derive(Clone)]
pub struct Blake2b {
    h: [u64; 8],
    buf: [u8; 128],
    len: usize,
    /// Bytes compressed so far.
    t: u128,
    out: usize,
}

#[inline(always)]
fn g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

impl Blake2b {
    /// A hash with `out` bytes of output (1..=64) and an optional key (at most 64 bytes).
    pub fn new_keyed(out: usize, key: &[u8]) -> Blake2b {
        assert!((1..=64).contains(&out) && key.len() <= 64, "blake2b: lungime gresita");
        let mut h = IV;
        h[0] ^= 0x0101_0000 ^ ((key.len() as u64) << 8) ^ out as u64;
        let mut b = Blake2b { h, buf: [0; 128], len: 0, t: 0, out };
        if !key.is_empty() {
            b.buf[..key.len()].copy_from_slice(key);
            b.len = 128;
        }
        b
    }

    pub fn new(out: usize) -> Blake2b {
        Blake2b::new_keyed(out, &[])
    }

    fn compress(&mut self, last: bool) {
        let mut m = [0u64; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u64::from_le_bytes(self.buf[8 * i..8 * i + 8].try_into().unwrap());
        }
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&self.h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= self.t as u64;
        v[13] ^= (self.t >> 64) as u64;
        if last {
            v[14] = !v[14];
        }
        for r in 0..12 {
            let s = &SIGMA[r % 10];
            g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
            g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
            g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
            g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
            g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
            g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
            g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
            g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            self.h[i] ^= v[i] ^ v[i + 8];
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            // The last block is compressed only in `finish` (it carries the final flag).
            if self.len == 128 {
                self.t += 128;
                self.compress(false);
                self.len = 0;
            }
            let n = (128 - self.len).min(data.len());
            self.buf[self.len..self.len + n].copy_from_slice(&data[..n]);
            self.len += n;
            data = &data[n..];
        }
    }

    /// Writes the hash into `out[..self.out]`.
    pub fn finish_into(mut self, out: &mut [u8]) {
        self.t += self.len as u128;
        self.buf[self.len..].fill(0);
        self.compress(true);
        let mut full = [0u8; 64];
        for (i, w) in self.h.iter().enumerate() {
            full[8 * i..8 * i + 8].copy_from_slice(&w.to_le_bytes());
        }
        out[..self.out].copy_from_slice(&full[..self.out]);
    }
}

/// BLAKE2b of `data` with `out.len()` bytes of output.
pub fn blake2b(out: &mut [u8], data: &[u8]) {
    let mut h = Blake2b::new(out.len());
    h.update(data);
    h.finish_into(out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{:02x}", x)).collect()
    }

    #[test]
    fn rfc7693_abc() {
        let mut out = [0u8; 64];
        blake2b(&mut out, b"abc");
        assert_eq!(
            hex(&out),
            "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
        );
    }

    #[test]
    fn empty_and_multi_block() {
        let mut out = [0u8; 64];
        blake2b(&mut out, b"");
        assert_eq!(
            hex(&out),
            "786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce"
        );
        // 128 and 129 bytes: the block boundary (the last full block must carry the final flag).
        let data: Vec<u8> = (0..300u32).map(|i| i as u8).collect();
        let mut a = [0u8; 32];
        blake2b(&mut a, &data[..128]);
        let mut h = Blake2b::new(32);
        h.update(&data[..50]);
        h.update(&data[50..128]);
        let mut b = [0u8; 32];
        h.finish_into(&mut b);
        assert_eq!(a, b);
        // Values from a second, independent implementation (Python's hashlib).
        let cases = [
            (128, "c3582f71ebb2be66fa5dd750f80baae97554f3b015663c8be377cfcb2488c1d1"),
            (129, "f7f3c46ba2564ff4c4c162da1f5b605f9f1c4aa6a20652a9f9a337c1a2f5b9c9"),
            (300, "3a486e3fe3ee414853000269ac020030aeef748cb05cd62ba85939ec298ef25c"),
        ];
        for (n, want) in cases {
            let mut o = [0u8; 32];
            blake2b(&mut o, &data[..n]);
            assert_eq!(hex(&o), want, "{} octeti", n);
        }
    }

    #[test]
    fn keyed() {
        let key: Vec<u8> = (0..64u8).collect();
        let mut h = Blake2b::new_keyed(64, &key);
        h.update(b"abc");
        let mut o = [0u8; 64];
        h.finish_into(&mut o);
        assert_eq!(
            hex(&o),
            "06bbc3dedf13a31139498655251b7588ccd3bb5aaa071b2d44d8e0a04095579ed590fbfdcf941f4370ce5ce623624e7a76d33e7a8109dcda9b57d72f8f8efa51"
        );
    }
}
