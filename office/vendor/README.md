# office/vendor — cutii străine adaptate pentru OS (P6-TUF-87)

Cutii Rust publice copiate de pe crates.io și adaptate ca să se construiască pentru Cyber Universe OS (ținta `x86_64-cyber-user`, fără `std`): `std` vine din `office/cyber_std`.
- Fiecare cutie își păstrează fișierul de licență, lângă cod.
- Fiecare are un `PATCH.md` cu toate schimbările față de original.
- Pe calculatoarele obișnuite (Windows / Linux) ele se comportă exact ca originalul: toate schimbările de cod sunt sub `cfg(target_os = "none")` sau sunt echivalente.

Regula centrului (răspunsul la #87): doar licențe MIT / Apache / BSD, nimic GPL / AGPL / LGPL.

| Cutie | Versiune | Licență | De ce |
|---|---|---|---|
| `zip` | 9.4.1 (cea din K.G.B. `90c42f0`) | MIT | `.docx` = arhivă zip (`kgb-write`) |
| `flate2` | 1.1.11 | MIT OR Apache-2.0 | compresia deflate a lui `zip` (cu `miniz_oxide`, Rust curat) |

Se folosesc prin `[patch.crates-io]` în `office/kgb-proba/Cargo.toml`. Copia pentru teste pe gazdă (`office/kgb`) folosește originalele de pe crates.io.

Cum se reface la o versiune nouă: se copiază sursa noii versiuni și se refac pașii din `PATCH.md`-ul cutiei. Apoi se rulează scenariul `kgb`.
