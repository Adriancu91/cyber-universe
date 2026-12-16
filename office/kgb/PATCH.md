# Diferențele copiei față de K.G.B.

- **Sursa:** `Adriancu91/K.G.B`, commit `90c42f0` (13 nov). Copiate:
  - `crates/kgb-store/` (cu testele și `src/bin/`);
  - `crates/kgb-core/` (cu testele și `tests/data/`);
  - `modules/kgb-calc/`, `modules/kgb-contracts/`, `modules/kgb-notes/` (#86), cu testele și `manifest.json`;
  - `modules/kgb-write/` (#87), cu testele și `manifest.json`;
  - `modules/kgb-sheets/`, `modules/kgb-pdf/`, `modules/kgb-docs/` (cu `models/`), `modules/kgb-extract/` (P6-TUF-95), cu testele și `manifest.json`, **neschimbate**;
  - `testdata/` (P6-TUF-95): fișierele de probă ale testelor de mai sus (`testdata/etapa3`: foi, PDF-uri, CSV-uri, fișiere stricate), neschimbate;
  - `LICENSES.md`.
- **K.G.B. nu se modifică.** La o versiune nouă: se copiază din nou dosarele de mai sus, apoi se refac schimbările de jos. Fiecare e marcată în cod cu `Cyber Universe OS (office/kgb/PATCH.md)`.

## `kgb/Cargo.toml` (nou, nu e din K.G.B.)
- P6-TUF-95: membrii `modules/kgb-sheets`, `modules/kgb-pdf`, `modules/kgb-docs`, `modules/kgb-extract` și, în `[workspace.dependencies]`,
  rândurile lor din K.G.B. (`kgb-sheets`, `kgb-pdf`, `rust_xlsxwriter`, `typst*`), aceleași versiuni. Cele patru module se construiesc
  pentru OS doar cu `std`-ul adevărat (`std-cyber/office-std`); `kgb-proba` (fără `std`) nu le folosește.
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
- Pentru `std`-ul adevărat al OS-ului (ținta `x86_64-cyber`, `target_os = "cyber"`, P6-TUF-89 pasul 5), încă o ramură, la fel:
  ```rust
  #[cfg(target_os = "cyber")]
  let n = std::os::cyber::fs::FileExt::read_at(file, &mut buf[done..], off)?;   // respectiv write_at(file, buf, off)?
  ```
- `replace` (`cfg(not(windows))`) rămâne neschimbat. Pe OS:
  - `fs::rename` peste un fișier existent face înlocuirea cu copie veche (`cyber_std::fs`);
  - `File::open(dosar)?.sync_all()` scrie tot ce e în așteptare pe disc.

## `kgb-core/Cargo.toml`
- `quick-xml` și `tracing-subscriber` au trecut din `[dependencies]` în `[target.'cfg(not(target_os = "none"))'.dependencies]`. Ambele cer `std`: unul e pentru știrile RSS, celălalt pentru jurnalul pe disc al aplicației Windows.
- `base64 = { version = "0.22.1", default-features = false, features = ["alloc"] }`, în loc de `base64 = "0.22.1"`.
- Același bloc ca la `kgb-store`:
  - `cyber_std` pe OS;
  - funcțiile `std` pe Windows / Linux, pentru `serde`, `serde_json`, `uuid`, `blake3`, `base64`, `tracing`, `getrandom`, `zeroize`, `semver`.

## `kgb-core/src/lib.rs`
- Același început ca la `kgb-store` (`cyber_std` ca `std` pe OS).
- `pub mod news;` are deasupra `#[cfg(not(target_os = "none"))]`. Știrile RSS cer `quick-xml`, care nu merge fără `std`.

## `kgb-core/src/log.rs`
- `#![cfg_attr(target_os = "none", allow(dead_code, unused_imports))]` după comentariul de început.
- `#[cfg(not(target_os = "none"))]` pe:
  - cele 3 rânduri `use tracing_subscriber::…`;
  - `impl Layer for FileLayer`;
  - `init`;
  - `install_panic_hook`.
- Pe OS rămân:
  - scrierea cu rotație (`RotatingWriter`);
  - `recent_problems`;
  - `scrub`;
  - `diagnostic_report`;
  - `format_utc`.

## Modulele `kgb-calc`, `kgb-contracts`, `kgb-notes` (#86)
- **`src/lib.rs`:** după comentariul de început, același bloc ca la `kgb-store` (`cyber_std` ca `std` pe OS).
- **`Cargo.toml`:** blocul `cyber_std` pe OS / funcțiile `std` pe Windows și Linux, pentru dependențele lor (`serde`, `serde_json`, `uuid`, `blake3`, `base64`).
- **La `kgb-notes`:**
  - `base64` e fără funcțiile implicite;
  - rândul de comentariu despre ora de vară stă acum deasupra lui `[target."cfg(windows)".dependencies]`.
- **Altceva nu s-a schimbat.** Ora locală a mementourilor folosește pe OS ramura `cfg(not(windows))` a lui Adrian, la fel ca pe Linux.

## Modulul `kgb-write` (#87)
- **`src/lib.rs`:** blocul `cyber_std` ca `std` pe OS, înaintea primului `use`.
- **`Cargo.toml`:**
  - `base64` fără funcțiile implicite, cu `alloc`; înapoi cu `std` pe Windows / Linux;
  - `zip` mutat în secțiunile pe ținte. Pe Windows / Linux rămâne exact ca în K.G.B. (`deflate`). Pe OS: `deflate-flate2` + `flate2` cu `rust_backend`, adică compresie în Rust curat (`office/vendor/`, P6-TUF-87).
- **Codul nu e schimbat.** Arhivele scrise pe OS sunt zip standard, comprimate deflate, și se deschid la fel pe Windows.

## Fără schimbări în cod, acoperite de `cyber_std`
- `Uuid::now_v7()`: `uuid` îl dă doar cu `std`. `cyber_std` îl dă ca funcție a unei trăsături din preludiu, cu ceasul OS-ului. Ordinea e păstrată în aceeași milisecundă.
- `std::panic::catch_unwind`: pe OS doar rulează funcția, pentru că o panică oprește programul (`panic = abort`). Diferența față de Windows: un modul care intră în panică oprește programul lui, nu doar comanda. Testul `module_panic` nu rulează în OS.
- `std::thread`: firele OS-ului. Testul de concurență (`concurrency.rs`) rulează în OS.
- `PathBuf` în JSON: scris ca text, ca pe Windows.

## Ce nu s-a schimbat
- Formatul datelor (jurnal cu CRC32 pe cadru, `MANIFEST`, blobs) e **același** ca pe Windows (răspunsul centrului la #85, punctul 2).
- Testele din `kgb-store/tests/` și `kgb-core/tests/` sunt neschimbate. Rulează pe gazdă (`cargo test`) și în OS (`kgb-proba`). Cele câteva lăsate deoparte în OS sunt în `office/kgb-proba/build.rs`, fiecare cu motivul ei.
- **Identitatea dispozitivului** (`identity.rs`) are protecția cheii doar pe Windows (DPAPI). Pe Linux pică și în K.G.B.-ul original (4 teste). În OS lipsește la fel, până decide centrul cu ce se sigilează cheia (propunere: seiful OS-ului).
