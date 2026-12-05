//! Argon2id, version 0x13 (RFC 9106), for deriving the vault's key from Adrian's password (P6-TUF-28). Written from the
//! RFC; checked with its Argon2id vector. The memory (1 KiB blocks) is given by the caller: this crate has no heap.

use crate::blake2b::Blake2b;

/// One 1024-byte block as 128 words.
pub type Block = [u64; 128];

#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// Memory in KiB (blocks); at least 8 per lane.
    pub m: u32,
    /// Passes.
    pub t: u32,
    /// Lanes.
    pub p: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    BadParams,
    /// `memory` holds fewer blocks than the parameters need.
    NotEnoughMemory,
}

/// The memory, in blocks, these parameters use (m rounded down to a multiple of 4 * p).
pub fn blocks_needed(p: &Params) -> usize {
    (4 * p.p * (p.m / (4 * p.p))) as usize
}

/// H' of RFC 9106 (3.3): a hash of any length from BLAKE2b.
fn h_prime(out: &mut [u8], parts: &[&[u8]]) {
    let n = out.len();
    let len = (n as u32).to_le_bytes();
    if n <= 64 {
        let mut h = Blake2b::new(n);
        h.update(&len);
        for p in parts {
            h.update(p);
        }
        h.finish_into(out);
        return;
    }
    let mut v = [0u8; 64];
    let mut h = Blake2b::new(64);
    h.update(&len);
    for p in parts {
        h.update(p);
    }
    h.finish_into(&mut v);
    let r = n.div_ceil(32) - 2;
    out[..32].copy_from_slice(&v[..32]);
    for i in 1..r {
        let mut h = Blake2b::new(64);
        h.update(&v);
        h.finish_into(&mut v);
        out[32 * i..32 * i + 32].copy_from_slice(&v[..32]);
    }
    let rest = n - 32 * r;
    let mut last = [0u8; 64];
    let mut h = Blake2b::new(rest);
    h.update(&v);
    h.finish_into(&mut last);
    out[32 * r..].copy_from_slice(&last[..rest]);
}

#[inline(always)]
fn gb(v: &mut Block, a: usize, b: usize, c: usize, d: usize) {
    let mul = |x: u64, y: u64| 2u64.wrapping_mul(x & 0xFFFF_FFFF).wrapping_mul(y & 0xFFFF_FFFF);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(mul(v[a], v[b]));
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]).wrapping_add(mul(v[c], v[d]));
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(mul(v[a], v[b]));
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]).wrapping_add(mul(v[c], v[d]));
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

/// The permutation P on the 16 words at `i` (RFC 9106, 3.6).
#[inline(always)]
fn permute(v: &mut Block, i: [usize; 16]) {
    gb(v, i[0], i[4], i[8], i[12]);
    gb(v, i[1], i[5], i[9], i[13]);
    gb(v, i[2], i[6], i[10], i[14]);
    gb(v, i[3], i[7], i[11], i[15]);
    gb(v, i[0], i[5], i[10], i[15]);
    gb(v, i[1], i[6], i[11], i[12]);
    gb(v, i[2], i[7], i[8], i[13]);
    gb(v, i[3], i[4], i[9], i[14]);
}

/// G(x, y) of RFC 9106 (3.5), xor-ed into `out` when `xor` (passes after the first), else written to it.
fn compress(x: &Block, y: &Block, out: &mut Block, xor: bool) {
    let mut r = [0u64; 128];
    for k in 0..128 {
        r[k] = x[k] ^ y[k];
    }
    let mut z = r;
    // Rows: 8 registers of 16 words each.
    for row in 0..8 {
        let b = 16 * row;
        permute(&mut z, core::array::from_fn(|k| b + k));
    }
    // Columns: words 2c, 2c+1 of each of the 8 rows.
    for col in 0..8 {
        permute(&mut z, core::array::from_fn(|k| 16 * (k / 2) + 2 * col + (k % 2)));
    }
    for k in 0..128 {
        let v = z[k] ^ r[k];
        out[k] = if xor { out[k] ^ v } else { v };
    }
}

fn block_from(bytes: &[u8; 1024]) -> Block {
    core::array::from_fn(|k| u64::from_le_bytes(bytes[8 * k..8 * k + 8].try_into().unwrap()))
}

/// Argon2id of `password` with `salt` (at least 8 bytes), the optional `secret` and `ad`, into `out` (4..=1024 bytes
/// here). `memory` must hold `blocks_needed(params)` blocks; it is wiped before returning.
pub fn argon2id(out: &mut [u8], password: &[u8], salt: &[u8], secret: &[u8], ad: &[u8], params: Params, memory: &mut [Block]) -> Result<(), Error> {
    let Params { m, t, p } = params;
    if p == 0 || t == 0 || m < 8 * p || salt.len() < 8 || out.len() < 4 || out.len() > 1024 {
        return Err(Error::BadParams);
    }
    let total = blocks_needed(&params);
    if memory.len() < total {
        return Err(Error::NotEnoughMemory);
    }
    let mem = &mut memory[..total];
    let lane_len = total / p as usize;
    let seg_len = lane_len / 4;
    // H0
    let le = |x: u32| x.to_le_bytes();
    let mut h0 = [0u8; 72];
    let mut h = Blake2b::new(64);
    for x in [p, out.len() as u32, m, t, 0x13, 2] {
        h.update(&le(x));
    }
    for part in [password, salt, secret, ad] {
        h.update(&le(part.len() as u32));
        h.update(part);
    }
    h.finish_into(&mut h0[..64]);
    // The first two blocks of each lane.
    let mut bytes = [0u8; 1024];
    for lane in 0..p as usize {
        for j in 0..2u32 {
            h0[64..68].copy_from_slice(&le(j));
            h0[68..72].copy_from_slice(&le(lane as u32));
            h_prime(&mut bytes, &[&h0]);
            mem[lane * lane_len + j as usize] = block_from(&bytes);
        }
    }
    let zero = [0u64; 128];
    for pass in 0..t as usize {
        for slice in 0..4usize {
            for lane in 0..p as usize {
                let independent = pass == 0 && slice < 2;
                let mut input = [0u64; 128];
                let mut addresses = [0u64; 128];
                if independent {
                    input[0] = pass as u64;
                    input[1] = lane as u64;
                    input[2] = slice as u64;
                    input[3] = total as u64;
                    input[4] = t as u64;
                    input[5] = 2; // Argon2id
                }
                let next_addresses = |input: &mut Block, addresses: &mut Block| {
                    input[6] += 1;
                    let mut tmp = [0u64; 128];
                    compress(&zero, input, &mut tmp, false);
                    compress(&zero, &tmp, addresses, false);
                };
                let start = if pass == 0 && slice == 0 {
                    if independent {
                        next_addresses(&mut input, &mut addresses);
                    }
                    2
                } else {
                    0
                };
                for i in start..seg_len {
                    let cur = lane * lane_len + slice * seg_len + i;
                    let prev = if cur % lane_len == 0 { cur + lane_len - 1 } else { cur - 1 };
                    let rand = if independent {
                        if i % 128 == 0 {
                            next_addresses(&mut input, &mut addresses);
                        }
                        addresses[i % 128]
                    } else {
                        mem[prev][0]
                    };
                    let ref_lane = if pass == 0 && slice == 0 { lane } else { ((rand >> 32) % p as u64) as usize };
                    let same = ref_lane == lane;
                    let area = if pass == 0 {
                        if same { slice * seg_len + i - 1 } else { slice * seg_len - usize::from(i == 0) }
                    } else if same {
                        lane_len - seg_len + i - 1
                    } else {
                        lane_len - seg_len - usize::from(i == 0)
                    } as u64;
                    let j1 = rand & 0xFFFF_FFFF;
                    let x = (j1 * j1) >> 32;
                    let y = (area * x) >> 32;
                    let rel = area - 1 - y;
                    let begin = if pass != 0 && slice != 3 { (slice + 1) * seg_len } else { 0 } as u64;
                    let ref_index = ((begin + rel) % lane_len as u64) as usize;
                    let reference = ref_lane * lane_len + ref_index;
                    let (a, b) = (mem[prev], mem[reference]);
                    compress(&a, &b, &mut mem[cur], pass != 0);
                }
            }
        }
    }
    // The final block: the xor of the last block of every lane.
    let mut c = mem[lane_len - 1];
    for lane in 1..p as usize {
        let last = &mem[lane * lane_len + lane_len - 1];
        for k in 0..128 {
            c[k] ^= last[k];
        }
    }
    for (k, w) in c.iter().enumerate() {
        bytes[8 * k..8 * k + 8].copy_from_slice(&w.to_le_bytes());
    }
    h_prime(out, &[&bytes]);
    for b in mem.iter_mut() {
        b.fill(0);
    }
    bytes.fill(0);
    h0.fill(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc9106_argon2id() {
        let params = Params { m: 32, t: 3, p: 4 };
        let mut memory = vec![[0u64; 128]; blocks_needed(&params)];
        let mut tag = [0u8; 32];
        argon2id(&mut tag, &[1; 32], &[2; 16], &[3; 8], &[4; 12], params, &mut memory).unwrap();
        let hex: String = tag.iter().map(|b| format!("{:02x}", b)).collect();
        assert_eq!(hex, "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
        assert!(memory.iter().all(|b| b.iter().all(|&w| w == 0)), "memoria nu a fost stearsa");
    }

    /// Bigger memories (address blocks past the first, several segments per lane), against the libargon2 reference
    /// implementation (through python3-argon2 on TUF).
    #[test]
    fn against_reference() {
        let cases = [
            (4096, 2, 1, "c5cfd8cfbd1062a1beda3b2f979c8c51704938c53991bac81448edac0676693a"),
            (1024, 1, 2, "c9dc742e56a2ba9882dd517059c6d1b79033a05817ccaef82436f9bb1154b655"),
            (600, 3, 3, "6ff2fba73622871fb4044a04ccc94a267c1d2a293329468dcd213106b74b22c4"),
        ];
        for (m, t, p, want) in cases {
            let params = Params { m, t, p };
            let mut memory = vec![[0u64; 128]; blocks_needed(&params)];
            let mut tag = [0u8; 32];
            argon2id(&mut tag, b"parola de test", b"sare-de-proba-16", &[], &[], params, &mut memory).unwrap();
            let hex: String = tag.iter().map(|b| format!("{:02x}", b)).collect();
            assert_eq!(hex, want, "m={} t={} p={}", m, t, p);
        }
    }

    #[test]
    fn refuses_bad_input() {
        let mut memory = vec![[0u64; 128]; 8];
        let mut tag = [0u8; 32];
        assert_eq!(argon2id(&mut tag, b"x", b"short", &[], &[], Params { m: 8, t: 1, p: 1 }, &mut memory), Err(Error::BadParams));
        assert_eq!(argon2id(&mut tag, b"x", b"saltsalt", &[], &[], Params { m: 64, t: 1, p: 1 }, &mut memory), Err(Error::NotEnoughMemory));
    }
}
