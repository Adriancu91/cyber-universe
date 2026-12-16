# std-cyber — biblioteca standard Rust (`std`) pentru Cyber Universe OS (P6-TUF-89, D-018)

**Ce face:** programele scrise cu `std` (Rust obișnuit: `println!`, `Vec`, `HashMap`, `std::env::args`, ...) se
construiesc pentru OS. Programele `no_std` de azi (`user/`) rămân neschimbate.

**Cum e făcut:**
- `NIGHTLY` — nightly-ul fixat la o dată; sursa lui `std` vine din componenta `rust-src` a acestui nightly.
- `std.patch` — diferențele noastre față de acea sursă: stratul `sys/*/cyber` (al nostru) și rândurile în care `std`
  își alege sistemul. `tools/std-cyber.sh` îl aplică într-o copie din `build/std-cyber/` și construiește cu `-Zbuild-std`.
- `x86_64-cyber.json` — ținta (`os = "cyber"`; aceleași setări ca `user/x86_64-cyber-user.json`).
- `hello-std/` — programul de probă (scenariul `std-hello`): `unu doi` = pasul 1, `ceas` = ceasul, somnul și o linie
  de la tastatură (pasul 2), `stiva` = stiva depășită oprește programul curat, `fisiere <folder>` = `std::fs` și
  `std::path` (pasul 3) într-un folder pe care îl face și apoi îl șterge.
  `fire` = firele, încuietorile și valorile `thread_local!` (pasul 4), 13 verificări.
- `kgb-std/` — pasul 5 (scenariul `kgb-std`): aceleași teste K.G.B. ca `office/kgb-proba`, construite cu `std`:
  - fără `cyber_std` și fără copiile adaptate din `office/vendor`; `zip` și `flate2` vin neschimbate de pe crates.io;
  - cutiile K.G.B. sunt aceeași copie (`office/kgb`); pe `target_os = "cyber"` iau ramura de Linux, cu `std` obișnuit.
    Singura diferență nouă: citirea / scrierea la o poziție (`std::os::cyber::fs::FileExt`, `office/kgb/PATCH.md`);
  - `build.rs` e cel din `kgb-proba` (aceleași teste lăsate deoparte, cu același motiv).
- `calc-std/` — pasul 6 (scenariul `calc-std`): foi de calcul cu cutii de pe crates.io, neschimbate:
  - `calamine` (MIT) citește un `.xlsx` și un `.ods` făcute pe calculator de `tools/calc-std-fisiere.py`
    (XML-ul scris de noi după formatele publice; fișierele stau în `tests/disk/calc-std/foi/`);
  - `rust_xlsxwriter` (MIT / Apache-2.0) scrie `/disk/calc-std.xlsx`, recitit apoi de `calamine` și de alt proces;
  - `tools/after-calc-std.sh`: `fsck.fat` curat și foaia scrisă în OS deschisă din Linux.
  Licențele celor ~60 de cutii: MIT / Apache-2.0 / Zlib / BSD-3 / Unicode, nimic GPL.
- `pdf-std/` — pasul 6b (scenariul `pdf-std`): `typst` face PDF pe OS, cu fonturile din `/fonts`, din
  `tests/disk/pdf-std/doc/factura.typ`; `tools/after-pdf-std.sh` îl citește din Linux (`pdfinfo`, `pdftotext`).
  Singura cutie schimbată: `stacker`, în `vendor/` (două rânduri, `vendor/PATCH.md`).

- `office-std/` — P6-TUF-95 (planul 5.1–5.3, scenariul `office-std`): testele celor patru module K.G.B. de documente
  (`kgb-sheets`, `kgb-pdf`, `kgb-docs`, `kgb-extract`), toate, pe fișierele de probă K.G.B. puse pe disc; apoi `pastreaza` scrie prin
  module o factură `.xlsx` cu formule, un model `.docx`, o ofertă PDF și un PDF cu ștampile, iar `verifica` (alt program) și
  `tools/after-office-std.sh` (din Linux) le recitesc. ~400 de cutii de pe crates.io, neschimbate (în afară de `stacker`, de mai sus).

**De ce depinde:** `rustup` (instalează singur nightly-ul fixat + `rust-src`), `patch`, `user/user.ld`.
Ce adaugă `std` doar pe acest OS: `std::os::cyber::fs::FileExt` (`read_at` / `write_at`, aceleași nume ca pe Unix).
`SystemTime` are pas de o milisecundă: ceasul plăcii (pas de o secundă) e citit o dată, apoi crește cu timpul de la pornire.

**Cum se testează:** `tools/build.sh` (îl cheamă pe `tools/std-cyber.sh`), apoi `tools/test.sh std-hello`.

**Un nightly nou:** se schimbă `NIGHTLY`, se reaplică `std.patch` pe sursa nouă, se rezolvă ce nu se mai potrivește,
se refac patch-ul și testele.

**Licențe:** sursa lui `std` e a proiectului Rust (MIT / Apache-2.0); patch-ul păstrează notificările lor neatinse.
Fișierele noi din `sys/*/cyber` sunt scrise de noi (proprietare, ca restul OS-ului). Excepție: tipul `SystemTime`
din `sys/time/cyber.rs` (o `Duration` de la 1970 și cele trei operații ale ei) e luat din `sys/time/unsupported.rs` al
lui `std` (MIT / Apache-2.0), cu aceeași licență; `sys/fs/cyber.rs` urmează forma lui `sys/fs/unsupported.rs` (aceleași
nume de tipuri și funcții), cu codul scris de noi după `office/cyber_std/src/fs.rs`. Alocatorul e `dlmalloc`
(MIT / Apache-2.0), deja dependență a lui `std`. `sys/sync/futex/cyber.rs` are aceeași formă ca `sys/sync/futex/hermit.rs`
(aceleași trei funcții și tipuri, cerute de `std`), cu apelul nostru `SYS_FUTEX` (58) dedesubt.

**Surse de inspirație:** structura `library/std/src/sys/` din `rust-src` (citită). Porturile altor sisteme
(Motor OS, Xous, zkVM) au fost citite doar ca model al locurilor de legătură. Nimic nu e copiat.
