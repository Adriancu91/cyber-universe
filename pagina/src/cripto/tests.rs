//! `probe.txt`: what another implementation (Python's `cryptography`, over OpenSSL) answers to the same questions;
//! each line = what, its numbers, the answer.

use super::*;
use alloc::string::String;

fn data(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 + 3) as u8).collect()
}
fn unhex(t: &str) -> Vec<u8> {
    (0..t.len() / 2).map(|i| u8::from_str_radix(&t[2 * i..2 * i + 2], 16).unwrap()).collect()
}

#[test]
fn same_answers_as_another_implementation() {
    let key: Vec<u8> = (0..32).collect();
    let iv: Vec<u8> = (0..16).collect();
    for line in include_str!("probe.txt").lines() {
        let mut w: Vec<&str> = line.split(' ').collect();
        let want = unhex(w.pop().unwrap());
        let n: Vec<usize> = w[1..].iter().map(|x| x.parse().unwrap()).collect();
        let kind = || Kind::of(n[0] as u32).unwrap();
        let aes = || aes::Aes::new(&key[..n[0]]).unwrap();
        let curve = || curbe::Curve::new(n[0] as u32).unwrap();
        let len = n.first().map_or(0, |b| b.div_ceil(8));
        let have = match w[0] {
            "hash" => hash::digest(kind(), &[&data(n[1])[..n[1] / 2], &data(n[1])[n[1] / 2..]]),
            "hmac" => hash::hmac(kind(), &data(150), &[&data(300)]),
            "hkdf" => hash::hkdf(kind(), &key, &iv, b"abc", 77).unwrap(),
            "pbkdf2" => hash::pbkdf2(kind(), &key, &iv, 100, 77),
            "cbc" => {
                let c = aes::cbc_seal(&aes(), &iv, &data(290));
                assert_eq!(aes::cbc_open(&aes(), &iv, &c), Some(data(290)));
                c
            }
            "ctr" => aes::ctr(&aes(), &[&[0xff; 15][..], &[0xfe]].concat(), 128, &data(300)).unwrap(),
            "gcm" => {
                let mut c = aes::gcm_seal(&aes(), &data(n[1]), &data(33), 16, &data(290));
                assert_eq!(aes::gcm_open(&aes(), &data(n[1]), &data(33), 16, &c), Some(data(290)));
                c[5] ^= 1;
                assert_eq!(aes::gcm_open(&aes(), &data(n[1]), &data(33), 16, &c), None);
                c[5] ^= 1;
                c
            }
            "wrap" => {
                let c = aes::wrap(&aes(), &data(40)).unwrap();
                assert_eq!(aes::unwrap(&aes(), &c), Some(data(40)));
                c
            }
            "ecpub" => [&want[..len], &curve().public(&want[..len]).unwrap()].concat(),
            "ecshort" => {
                let long = curve().check(&want).unwrap();
                assert_eq!(curve().check(&long), Some(long.clone()));
                let mut bad = long.clone();
                bad[9] ^= 1;
                assert_eq!(curve().check(&bad), None);
                [&[2 + (long[2 * len] & 1)], &long[1..=len]].concat()
            }
            "ecdh" | "ecdsa" => {
                let line = include_str!("probe.txt").lines().find(|l| l.starts_with(&alloc::format!("ecpub {}", n[0]))).unwrap();
                let pair = unhex(line.rsplit(' ').next().unwrap());
                let (d, public) = pair.split_at(len);
                if w[0] == "ecdh" {
                    [&want[..len], &curve().shared(&want[..len], public).unwrap()].concat()
                } else {
                    let s = curve().sign(Kind::Sha256, d, &data(300)).unwrap();
                    assert!(curve().verify(Kind::Sha256, public, &data(300), &s));
                    assert!(!curve().verify(Kind::Sha256, public, &data(299), &s));
                    s
                }
            }
            "ed" => {
                let (p, s) = (curbe::ed25519_public(&key).unwrap(), curbe::ed25519_sign(&key, &data(300)).unwrap());
                assert!(curbe::ed25519_verify(&p, &data(300), &s));
                assert!(!curbe::ed25519_verify(&p, &data(299), &s));
                [p, s].concat()
            }
            "x" => [&want[..32], &curbe::x25519(&key, &want[..32]).unwrap()].concat(),
            other => panic!("{other}"),
        };
        let hex = |b: &[u8]| b.iter().map(|x| alloc::format!("{x:02x}")).collect::<String>();
        assert_eq!(hex(&have), hex(&want), "{:?}", w);
    }
}

#[test]
fn rsa_keys() {
    let mut seed = 9u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for (size, e) in [(1024, &[1, 0, 1][..]), (2048, &[3])] {
        let k = rsa::generate(size, e, &mut random).unwrap();
        let [n, d, p, q, dp, dq, qi] = &k;
        let parts: [&[u8]; 5] = [p, q, dp, dq, qi];
        for crt in [parts, [&[][..]; 5]] {
            let key = rsa::Private { n, e, d, crt };
            let len = size / 8;
            let m = rsa::pkcs1(Kind::Sha256, len, b"abc").unwrap();
            let s = rsa::secret(&key, &m).unwrap();
            assert_eq!(rsa::open(n, e, &s), Some(m));
            let m = rsa::pss(Kind::Sha384, size, &[7; 20], b"abc").unwrap();
            assert_eq!(rsa::open(n, e, &rsa::secret(&key, &m).unwrap()), Some(m.clone()));
            assert!(rsa::pss_fits(Kind::Sha384, size, 20, b"abc", &m));
            assert!(!rsa::pss_fits(Kind::Sha384, size, 20, b"abd", &m));
            let m = rsa::oaep(Kind::Sha1, len, b"l", &[9; 20], b"secret").unwrap();
            let c = rsa::open(n, e, &m).unwrap();
            assert_eq!(rsa::unoaep(Kind::Sha1, b"l", &rsa::secret(&key, &c).unwrap()), Some(b"secret".to_vec()));
            assert_eq!(rsa::unoaep(Kind::Sha1, b"m", &rsa::secret(&key, &c).unwrap()), None);
        }
    }
}

#[test]
fn squares() {
    let mut x = 5u64;
    let mut random = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        x ^ (x >> 29)
    };
    for n in 1..9 {
        for top in [u64::MAX, 1 << 63, 3] {
            let mut m: Vec<u64> = (0..n).map(|_| random()).collect();
            m[n - 1] = top;
            m[0] |= 1;
            let f = numar::Mod::new(&m).unwrap();
            for a in [(0..n).map(|_| random()).collect::<Vec<u64>>(), alloc::vec![u64::MAX; n]] {
                let a = numar::rem(&a, &m);
                let mut t = alloc::vec![0; 2 * n + 2];
                f.square_to(&a, &mut t);
                assert_eq!(t[..n], f.mul(&a, &a)[..]);
                assert_eq!(f.leave(&f.mul(&f.enter(&a), &f.enter(&a))), numar::rem(&numar::mul(&a, &a), &m));
            }
        }
    }
}
