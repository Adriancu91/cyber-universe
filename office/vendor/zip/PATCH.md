# zip 9.4.1 — schimbările pentru Cyber Universe OS (P6-TUF-87)

Originalul: crates.io `zip` 9.4.1, MIT (`LICENSE` lângă cod, neschimbat). S-au scos `tests/`, `benches/`, `examples/`, `fuzz/` și fișierele de lucru ale depozitului original; sursa (`src/`) e întreagă.

1. **`src/lib.rs`:**
   - prima linie: `#![cfg_attr(target_os = "none", no_std, feature(prelude_import), allow(internal_features))]`;
   - după atributele interne: `extern crate cyber_std as std` și preludiul lui, ambele doar pe `target_os = "none"`;
   - tipul `IndexMap<K, V>`: pe OS cu `RandomState` dat explicit, fiindcă `indexmap` fără `std` nu are hasher implicit. Pe celelalte sisteme rămâne `use indexmap::IndexMap`.
2. **În `src/types.rs`, `src/write.rs`, `src/read/{mod,stream,extract,zip_archive}.rs`:**
   - `use indexmap::IndexMap` / `indexmap::IndexMap` → `crate::IndexMap`;
   - `IndexMap::new()` → `IndexMap::default()`;
   - `IndexMap::with_capacity(n)` → `IndexMap::with_capacity_and_hasher(n, Default::default())`.

   Pe celelalte sisteme fac același lucru.
3. **`Cargo.toml`:**
   - `default-features = false` la `constant_time_eq`, `crc32fast`, `indexmap`, `memchr`;
   - `zeroize`: fără funcțiile implicite, cu `alloc`;
   - `cyber_std` ca dependență doar pe `target_os = "none"`.

   Cu `std` pe Windows / Linux, funcțiile `std` ale acestor cutii vin oricum din restul programului.

Funcțiile folosite în OS: `deflate-flate2` (prin `flate2` cu `rust_backend`). Altele (`aes-crypto`, `zstd`, `bzip2`, `lzma`…) nu sunt încercate în OS.
