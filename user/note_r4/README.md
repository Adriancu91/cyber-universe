# note_r4

**Ce face:** nota examenului R4 fără Python: `examene/r4/program/noteaza.py` întreg și `scurgeri.py` (cu fișierele `.txt`, `.jsonl`, `.parquet`), cu bucățile din `comun.py` de care au nevoie; ieșirea e identică la octet cu programele Python (vectorii din hub `echipa-25/e25-note/vectori/r4*.json`).
**De unde:** scris de sesiunea `e25-note` a Echipei 25, în hub `echipa-25/e25-note/note_r4/` (regulile: `echipa-25/e25-note/LEGARE-R4.md`). Aici e doar `Cargo.toml` + `src/` fără `src/bin/`, din commit-ul hub-ului `a00a4b36` (suma dosarului: `a65a64dc…`, vezi legarea); **testele și vectorii rămân în hub**.
**De ce depinde:** de nimic (`no_std + alloc`).
**Cine îl folosește:** `/bin/note-r4` (`user/src/bin/note-r4.rs`): `run note-r4 noteaza …` și `run note-r4 scurgeri …`.
**Cum se testează:** în hub, `cd echipa-25/e25-note/note_r4 && cargo test --release`; în OS, scenariul `note-r4`.
**Nu se schimbă aici:** o schimbare se face în hub și se aduce din nou.
