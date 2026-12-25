# construieste_r4

**Ce face:** tăierea itemilor examenului R4 din PDF-urile subiectelor și baremelor fără Python: `examene/r4/program/construieste.py` (1.9) întreg; fișierele scrise (`text/`, `itemi_r4.jsonl`, `previzualizare.txt`, `raport_construire.json`, `MANIFEST.json`, `SHA256SUMS`) și ecranul sunt identice la octet cu programul Python (hub `echipa-25/e25-note/vectori/construieste_r4_*.jsonl.z`, 520 / 520).
**De unde:** scris de sesiunea `e25-note` a Echipei 25, în hub `echipa-25/e25-note/construieste_r4/` (regulile și limitele: `echipa-25/e25-note/CONSTRUIESTE-R4.md`). Aici e `Cargo.toml` (fără `[[bin]]` și `[profile.test]`) + `src/` fără `src/bin/`, din commit-ul hub-ului `e456b74b` (suma, vezi legarea); **testele și vectorii rămân în hub**.
**De ce depinde:** `note_r4` (JSON, SHA-256 ca Python) și `pdf_text_r4` (textul PDF, cititorul „propriu”), ambele aici în `user/`; `no_std + alloc`.
**Cine îl folosește:** `/bin/construieste-r4` (`user/src/bin/construieste-r4.rs`): `run construieste-r4 --dest D`.
**Cum se testează:** în hub, `cd echipa-25/e25-note/construieste_r4 && cargo test --release`; în OS, scenariul `construieste-r4`.
**Nu se schimbă aici:** o schimbare se face în hub și se aduce din nou.
