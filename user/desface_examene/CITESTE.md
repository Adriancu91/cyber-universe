# desface_examene — examenele noi ale lui Kronos, desfăcute fără Python

- **Ce face:** programele `examene/<examen>/program/construieste.py` din hub (raționament, planificare, context, cod), scrise de noi în Rust:
  din dosarul `EXAMEN/` fac fișierele desfăcute (`itemi_*.jsonl`, `generare_cod.jsonl`), identice la octet cu ale lui Python, cu aceleași refuzuri.
  Aici nu e niciun text de examen.
- **Cine îl folosește:** `user/src/bin/desface.rs` (`run desface …`).
- **De ce depinde:** de nimic (`no_std + alloc`).
- **De unde vine:** hub, `echipa-25/e25-note/desface_examene/` (Echipa 25, cod propriu); sursele neschimbate, fără `src/bin/` și fără rândul lui din `Cargo.toml`.
  Ce nu e în el (rularea testelor la cod, fișierul parquet): `LEGARE-DESFACERE.md`, acolo.
- **Cum se testează:** în hub, `cargo test --release` (vectorii și proba de aur stau acolo); în OS, scenariul `desface`.
