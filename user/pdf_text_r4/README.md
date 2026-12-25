# pdf_text_r4

**Ce face:** textul unui PDF exact ca `examene/r4/program/pdftext.py` (modul „propriu”) al examenului R4, fără Python: fluxuri (Flate), fonturi WinAnsi / ToUnicode, zona privată Symbol, ordinea pe pagină (hub `echipa-25/e25-note/PDF-TEXT-R4.md`, 600 / 600 + 5.000 nesalvate).
**De unde:** scris de sesiunea `e25-note` a Echipei 25, în hub `echipa-25/e25-note/pdf_text_r4/`. Aici e `Cargo.toml` (fără `[profile.test]`) + `src/` fără `src/bin/`, din commit-ul hub-ului `a00a4b36`; **testele și vectorii rămân în hub**.
**De ce depinde:** de nimic (`no_std + alloc`). Nu înlocuiește `user/src/pdf.rs` (cititorul PDF al OS-ului, cu alte reguli: hub `echipa-25/e25-note/LEGARE-PDF.md`).
**Cine îl folosește:** `construieste_r4` (`/bin/construieste-r4`).
**Cum se testează:** în hub, `cd echipa-25/e25-note/pdf_text_r4 && cargo test --release`; în OS, scenariul `construieste-r4`.
**Nu se schimbă aici:** o schimbare se face în hub și se aduce din nou.
