//! Cyber Universe's own TLS client: TLS 1.3 (P5-06) with one suite (TLS_CHACHA20_POLY1305_SHA256) and, for servers without
//! 1.3, TLS 1.2 with the ECDHE ChaCha20-Poly1305 suites (P6-TUF-125); X25519, certificates
//! checked with crypto/x509. `no_std`, no heap: the caller gives the buffer. Not audited (D-011).
#![cfg_attr(not(test), no_std)]

pub mod client;
pub mod record;

pub use client::{Error, MIN_BUFFER, Tls};
pub use record::Io;
