//! What `crypto.subtle` works with (the page's side is `js/79-chei.js`): digests, AES, RSA, elliptic curves. All from
//! the standards named in each file. Work with secrets does not choose its steps by their values; the first wish is to
//! be right, speed comes second.

pub mod aes;
pub mod curbe;
pub mod hash;
pub mod numar;
pub mod rsa;

use alloc::vec::Vec;
use hash::Kind;

/// Random numbers, good enough for secrets.
pub type Random<'a> = &'a mut dyn FnMut() -> u64;

/// Are they equal? Always looks at all of it.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |x, (a, b)| x | (a ^ b)) == 0
}

pub enum Answer {
    Bytes(Vec<u8>),
    Many(Vec<Vec<u8>>),
    Is(bool),
    /// It cannot be done (a wrong key, mark, padding).
    No,
}
impl From<Option<Vec<u8>>> for Answer {
    fn from(v: Option<Vec<u8>>) -> Answer {
        v.map_or(Answer::No, Answer::Bytes)
    }
}

/// One operation, by its name. `n` = its numbers, `b` = its byte strings; what is missing counts as 0 or empty.
#[inline(never)]
pub fn work(name: &str, n: &[f64], b: &[&[u8]], random: Random) -> Answer {
    let num = |i: usize| n.get(i).copied().unwrap_or(0.0) as u32;
    let arg = |i: usize| b.get(i).copied().unwrap_or(&[]);
    let Some(kind) = Kind::of(if n.is_empty() { 256 } else { num(0) }).or(match name {
        "ecPublic" | "ecCheck" | "ecNew" | "ecShared" | "rsaNew" => Some(Kind::Sha256),
        _ if name.starts_with("aes") || name.starts_with("gcm") => Some(Kind::Sha256),
        _ => None,
    }) else {
        return Answer::No;
    };
    let mut fresh = |len: usize| -> Vec<u8> {
        let mut v: Vec<u8> = (0..len.div_ceil(8)).flat_map(|_| random().to_le_bytes()).collect();
        v.truncate(len);
        v
    };
    let modulus = || {
        let m = numar::read(arg(0), 1);
        numar::bits(&m)
    };
    match name {
        "hmac" => Answer::Bytes(hash::hmac(kind, arg(0), &[arg(1)])),
        "same" => Answer::Is(same(arg(0), arg(1))),
        "hkdf" => hash::hkdf(kind, arg(0), arg(1), arg(2), num(1) as usize).into(),
        "pbkdf2" => Answer::Bytes(hash::pbkdf2(kind, arg(0), arg(1), num(1), num(2) as usize)),
        _ if name.starts_with("aes") || name.starts_with("gcm") => {
            let Some(k) = aes::Aes::new(arg(0)) else { return Answer::No };
            match name {
                "aesCbc" => Answer::Bytes(aes::cbc_seal(&k, arg(1), arg(2))),
                "aesCbcOpen" => aes::cbc_open(&k, arg(1), arg(2)).into(),
                "aesCtr" => aes::ctr(&k, arg(1), num(0), arg(2)).into(),
                "gcm" => Answer::Bytes(aes::gcm_seal(&k, arg(1), arg(3), num(0) as usize, arg(2))),
                "gcmOpen" => aes::gcm_open(&k, arg(1), arg(3), num(0) as usize, arg(2)).into(),
                "aesWrap" => aes::wrap(&k, arg(1)).into(),
                "aesUnwrap" => aes::unwrap(&k, arg(1)).into(),
                _ => Answer::No,
            }
        }
        "rsaNew" => rsa::generate(num(0) as usize, arg(0), random).map_or(Answer::No, |k| Answer::Many(k.into())),
        // The key, then the message: n, e, d, p, q, dp, dq, qi, message.
        "pkcs1" | "pss" | "oaepOpen" => {
            let key = rsa::Private { n: arg(0), e: arg(1), d: arg(2), crt: [arg(3), arg(4), arg(5), arg(6), arg(7)] };
            let (size, data) = (modulus(), arg(8));
            match name {
                "pkcs1" => rsa::pkcs1(kind, size.div_ceil(8), data).and_then(|m| rsa::secret(&key, &m)).into(),
                "pss" => {
                    let salt = num(1) as usize;
                    if salt > size {
                        return Answer::No;
                    }
                    rsa::pss(kind, size, &fresh(salt), data).and_then(|m| rsa::secret(&key, &m)).into()
                }
                _ => {
                    if data.len() != size.div_ceil(8) {
                        return Answer::No;
                    }
                    rsa::secret(&key, data).and_then(|m| rsa::unoaep(kind, arg(9), &m)).into()
                }
            }
        }
        // n, e, message, mark or label.
        "pkcs1Fits" | "pssFits" => {
            let (size, mark) = (modulus(), arg(3));
            let em = if mark.len() == size.div_ceil(8) { rsa::open(arg(0), arg(1), mark) } else { None };
            Answer::Is(em.is_some_and(|em| match name {
                "pkcs1Fits" => rsa::pkcs1(kind, em.len(), arg(2)).is_some_and(|m| m == em),
                _ => rsa::pss_fits(kind, size, num(1) as usize, arg(2), &em),
            }))
        }
        "oaep" => rsa::oaep(kind, modulus().div_ceil(8), arg(3), &fresh(kind.size()), arg(2)).and_then(|m| rsa::open(arg(0), arg(1), &m)).into(),
        "ecPublic" => curbe::Curve::new(num(0)).and_then(|c| c.public(arg(0))).into(),
        "ecCheck" => curbe::Curve::new(num(0)).and_then(|c| c.check(arg(0))).into(),
        "ecNew" => curbe::Curve::new(num(0)).map(|c| c.generate(random)).into(),
        "ecShared" => curbe::Curve::new(num(0)).and_then(|c| c.shared(arg(0), arg(1))).into(),
        "ecdsa" => curbe::Curve::new(num(1)).and_then(|c| c.sign(kind, arg(0), arg(1))).into(),
        "ecdsaFits" => Answer::Is(curbe::Curve::new(num(1)).is_some_and(|c| c.verify(kind, arg(0), arg(1), arg(2)))),
        "x25519" => curbe::x25519(arg(0), arg(1)).into(),
        "edPublic" => curbe::ed25519_public(arg(0)).into(),
        "ed" => curbe::ed25519_sign(arg(0), arg(1)).into(),
        "edFits" => Answer::Is(curbe::ed25519_verify(arg(0), arg(1), arg(2))),
        _ => Answer::No,
    }
}

#[cfg(test)]
mod tests;
