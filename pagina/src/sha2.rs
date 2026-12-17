//! The digests of Subresource Integrity, `crypto.subtle.digest`: by the number of bits (160 = SHA-1).

use crate::cripto::hash::{Kind, digest};
use alloc::vec::Vec;

/// `bits` = 160, 256, 384 or 512.
pub fn hash(bits: u32, data: &[u8]) -> Vec<u8> {
    digest(Kind::of(bits).unwrap_or(Kind::Sha512), &[data])
}
