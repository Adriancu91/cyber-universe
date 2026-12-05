# Diferențele copiei față de K.G.B.

- **Sursa:** `Adriancu91/K.G.B`, commit `90c42f0` (13 nov). Copiate:
  - `crates/kgb-store/` (cu testele și `src/bin/`);
  - `LICENSES.md`.
- **K.G.B. nu se modifică.** La o versiune nouă: se copiază din nou dosarele de mai sus, apoi se refac schimbările de jos. Fiecare e marcată în cod cu `Cyber Universe OS (office/kgb/PATCH.md)`.

## `kgb/Cargo.toml` (nou, nu e din K.G.B.)
- Spațiul de lucru are aceleași `[workspace.package]` și aceleași versiuni din `[workspace.dependencies]` ca în K.G.B., doar cele folosite aici.
- Dependențele sunt fără funcțiile `std` (`default-features = false`). Le primesc înapoi pe Windows / Linux, din `kgb-store/Cargo.toml`.
- În plus: `cyber_std = { path = "../cyber_std" }`.

## `kgb-store/Cargo.toml`
Adăugat înainte de `[target."cfg(windows)".dependencies]`:
```toml
[target.'cfg(target_os = "none")'.dependencies]
cyber_std.workspace = true

[target.'cfg(not(target_os = "none"))'.dependencies]
serde = { workspace = true, features = ["std"] }
serde_json = { workspace = true, features = ["std"] }
uuid = { workspace = true, features = ["std"] }
blake3 = { workspace = true, features = ["std"] }
crc32fast = { workspace = true, features = ["std"] }
```

## `kgb-store/src/lib.rs`
După comentariul de început:
```rust
#![cfg_attr(target_os = "none", no_std, feature(prelude_import), allow(internal_features))]
#[cfg(target_os = "none")]
#[macro_use]
extern crate cyber_std as std;
#[cfg(target_os = "none")]
#[prelude_import]
#[allow(unused_imports)]
use std::prelude::rust_2024::*;
```
Pe Windows / Linux nu se schimbă nimic. În OS, `std` e `cyber_std`, cu aceleași căi.

## `kgb-store/src/fsutil.rs`
- În `read_exact_at` și `write_all_at`, lângă ramurile `cfg(windows)` / `cfg(unix)`, s-a adăugat ramura OS-ului:
  ```rust
  #[cfg(target_os = "none")]
  let n = file.read_at(&mut buf[done..], off)?;   // respectiv file.write_at(buf, off)?
  ```
- `replace` (`cfg(not(windows))`) rămâne neschimbat. Pe OS:
  - `fs::rename` peste un fișier existent face înlocuirea cu copie veche (`cyber_std::fs`);
  - `File::open(dosar)?.sync_all()` scrie tot ce e în așteptare pe disc.

## Ce nu s-a schimbat
- Formatul datelor (jurnal cu CRC32 pe cadru, `MANIFEST`, blobs) e **același** ca pe Windows (răspunsul centrului la #85, punctul 2).
- Testele din `kgb-store/tests/` sunt neschimbate. Rulează pe gazdă (`cargo test`) și în OS (`kgb-proba`).
