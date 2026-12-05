# flate2 1.1.11 — schimbările pentru Cyber Universe OS (P6-TUF-87)

Originalul: crates.io `flate2` 1.1.11, MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE` lângă cod, neschimbate). S-au scos `tests/`, `benches/`, `examples/` și fișierele de lucru ale depozitului original; sursa e întreagă.

1. **`src/lib.rs`:**
   - prima linie de atribute: `#![cfg_attr(target_os = "none", feature(prelude_import), allow(internal_features))]` (`flate2` e deja `no_std`);
   - după atributele interne: `extern crate cyber_std as std` și preludiul lui, doar pe `target_os = "none"`;
   - `extern crate std;` (rândul de sub `compile_error!`) primește în plus condiția `not(target_os = "none")`: pe OS, `std` e deja `cyber_std`.
2. **`Cargo.toml`:** `cyber_std` ca dependență doar pe `target_os = "none"`.

În OS se folosește doar `rust_backend` (`miniz_oxide`, Rust curat).
