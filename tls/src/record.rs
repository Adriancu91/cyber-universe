//! TLS 1.3 records (RFC 8446 §5): 5-byte header, and records protected with ChaCha20-Poly1305
//! (nonce = iv XOR sequence number, real content type at the end of the plaintext).
//! P6-TUF-125: TLS 1.2 records with ChaCha20-Poly1305 (RFC 7905 §2, RFC 5246 §6.2.3.3): the same nonce, the type in
//! the header, and the sequence number, type, version and length as additional data.

use cyber_crypto::aead;
use cyber_crypto::hkdf;
use cyber_crypto::sha2::Sha256;

pub const CHANGE_CIPHER_SPEC: u8 = 20;
pub const ALERT: u8 = 21;
pub const HANDSHAKE: u8 = 22;
pub const APPLICATION_DATA: u8 = 23;

/// Largest plaintext in one record, and the most a protected record may add to it (§5.2).
pub const MAX_PLAIN: usize = 16384;
pub const MAX_RECORD: usize = MAX_PLAIN + 256;

/// A byte pipe: a TCP socket in tests and in the OS.
pub trait Io {
    /// Reads at least one byte; 0 = the other side closed.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, ()>;
    fn write_all(&mut self, data: &[u8]) -> Result<(), ()>;
}

pub fn read_exact<I: Io>(io: &mut I, mut buf: &mut [u8]) -> Result<bool, ()> {
    while !buf.is_empty() {
        let n = io.read(buf)?;
        if n == 0 {
            return Ok(false);
        }
        buf = &mut buf[n..];
    }
    Ok(true)
}

/// Traffic keys of one direction, derived from a traffic secret (§7.3).
pub struct Keys {
    key: [u8; 32],
    iv: [u8; 12],
    seq: u64,
}

impl Keys {
    pub fn new(secret: &[u8; 32]) -> Keys {
        let mut key = [0u8; 32];
        let mut iv = [0u8; 12];
        hkdf::expand_label::<Sha256>(secret, b"key", &[], &mut key);
        hkdf::expand_label::<Sha256>(secret, b"iv", &[], &mut iv);
        Keys { key, iv, seq: 0 }
    }

    fn next_nonce(&mut self) -> [u8; 12] {
        let mut n = self.iv;
        for (b, s) in n[4..].iter_mut().zip(self.seq.to_be_bytes()) {
            *b ^= s;
        }
        // A sequence number never wraps: the connection would have to carry 2^64 records.
        self.seq += 1;
        n
    }

    /// Protects `buf[5..5 + len]` (plaintext content) as a record of real type `kind`; writes the header and the
    /// tag; returns the record's total length. `buf` must hold 5 + len + 1 + 16 bytes.
    pub fn seal(&mut self, kind: u8, buf: &mut [u8], len: usize) -> usize {
        buf[5 + len] = kind;
        let body = len + 1 + aead::TAG_LEN;
        buf[..5].copy_from_slice(&[APPLICATION_DATA, 3, 3, (body >> 8) as u8, body as u8]);
        let (head, rest) = buf.split_at_mut(5);
        let nonce = self.next_nonce();
        let tag = aead::seal(&self.key, &nonce, head, &mut rest[..len + 1]);
        rest[len + 1..len + 1 + aead::TAG_LEN].copy_from_slice(&tag);
        5 + body
    }

    /// Opens a protected record in place: `head` = its 5-byte header, `body` = ciphertext || tag.
    /// Returns (real type, plaintext length) or `None` if it was not authentic or had no type.
    pub fn open(&mut self, head: &[u8], body: &mut [u8]) -> Option<(u8, usize)> {
        if body.len() < aead::TAG_LEN + 1 {
            return None;
        }
        let n = body.len() - aead::TAG_LEN;
        let (ct, tag) = body.split_at_mut(n);
        let nonce = self.next_nonce();
        if !aead::open(&self.key, &nonce, head, ct, tag) {
            return None;
        }
        // Strip the zero padding; the last non-zero byte is the real type.
        let end = ct.iter().rposition(|&b| b != 0)?;
        Some((ct[end], end))
    }
}

/// Traffic keys of one direction in TLS 1.2 (from the key block, RFC 5246 §6.3).
pub struct Keys12 {
    key: [u8; 32],
    iv: [u8; 12],
    seq: u64,
}

impl Keys12 {
    pub fn new(key: &[u8], iv: &[u8]) -> Keys12 {
        Keys12 { key: key.try_into().expect("32-byte key"), iv: iv.try_into().expect("12-byte iv"), seq: 0 }
    }

    /// The nonce and the additional data of the next record (seq_num, type, version, length of the plaintext).
    fn next(&mut self, kind: u8, len: usize) -> ([u8; 12], [u8; 13]) {
        let mut n = self.iv;
        for (b, s) in n[4..].iter_mut().zip(self.seq.to_be_bytes()) {
            *b ^= s;
        }
        let mut ad = [0u8; 13];
        ad[..8].copy_from_slice(&self.seq.to_be_bytes());
        ad[8..].copy_from_slice(&[kind, 3, 3, (len >> 8) as u8, len as u8]);
        self.seq += 1;
        (n, ad)
    }

    /// As `Keys::seal`, but the record keeps its own type. `buf` must hold 5 + len + 16 bytes.
    pub fn seal(&mut self, kind: u8, buf: &mut [u8], len: usize) -> usize {
        let body = len + aead::TAG_LEN;
        buf[..5].copy_from_slice(&[kind, 3, 3, (body >> 8) as u8, body as u8]);
        let (nonce, ad) = self.next(kind, len);
        let tag = aead::seal(&self.key, &nonce, &ad, &mut buf[5..5 + len]);
        buf[5 + len..5 + body].copy_from_slice(&tag);
        5 + body
    }

    /// Opens a protected record in place: (its type, plaintext length), or None if it was not authentic.
    pub fn open(&mut self, head: &[u8], body: &mut [u8]) -> Option<(u8, usize)> {
        let n = body.len().checked_sub(aead::TAG_LEN)?;
        let (ct, tag) = body.split_at_mut(n);
        let (nonce, ad) = self.next(head[0], n);
        aead::open(&self.key, &nonce, &ad, ct, tag).then_some((head[0], n))
    }
}

/// The keys of one direction, of either version.
pub enum Prot {
    V13(Keys),
    V12(Keys12),
}

impl Prot {
    pub fn seal(&mut self, kind: u8, buf: &mut [u8], len: usize) -> usize {
        match self {
            Prot::V13(k) => k.seal(kind, buf, len),
            Prot::V12(k) => k.seal(kind, buf, len),
        }
    }
    pub fn open(&mut self, head: &[u8], body: &mut [u8]) -> Option<(u8, usize)> {
        match self {
            Prot::V13(k) => k.open(head, body),
            Prot::V12(k) => k.open(head, body),
        }
    }
}
