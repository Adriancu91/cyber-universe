# note_examene

**Ce face:** nota celor patru examene noi ale lui Kronos (RAT-1 raționament, PLAN-1 planificare, context lung, COD-1 cod) din biții dați de model: partea de notare din `examene/<examen>/program/noteaza.py`; `nota.json` identic la octet cu programele Python (vectorii din hub `echipa-25/e25-note/vectori/examen_*.json`, 4 × 132).
**De unde:** scris de sesiunea `e25-note` a Echipei 25, în hub `echipa-25/e25-note/note_examene/` (regulile: `echipa-25/e25-note/REGULI-EXAMENE.md`, legarea: `LEGARE-EXAMENE.md`). Aici e doar `Cargo.toml` + `src/`, din commit-ul hub-ului `d15dfb3c` (suma dosarului: `0fe26781…`, vezi legarea); **testele și vectorii rămân în hub**.
**De ce depinde:** de nimic (`no_std + alloc`). Citirea fișierelor (JSON ca Python, SHA-256) o face programul cu `note_r4`.
**Cine îl folosește:** `/bin/note-examene` (`user/src/bin/note-examene.rs`): `run note-examene <rationament|planificare|context|cod> …`.
**Cum se testează:** în hub, `cd echipa-25/e25-note/note_examene && cargo test --release`; în OS, scenariul `note-examene`.
**Nu se schimbă aici:** o schimbare se face în hub și se aduce din nou. Contextul: `incarca` / `main` de după 24 dec 15:26 (`--doar-c1`) sunt în program, nu în crate.
