# P6-TUF-89 — Un `std` adevărat pentru Cyber Universe OS (varianta B de la #87) — PLAN, fără cod

## Scop
Biblioteca standard Rust (`std`) să știe de OS-ul nostru. Așa, orice cutie Rust care cere `std` (fișiere, fire, timp, rețea) se construiește pentru OS **neschimbată**:
- `typst`, `hayro`, `lopdf` (PDF, ~350 de cutii);
- `calamine`, `ironcalc`, `umya-spreadsheet` (foi de calcul, ~130);
- programele noastre viitoare.

Azi facem asta pe bucăți, cu `office/cyber_std` și copii adaptate în `office/vendor/` (varianta A). Merge, dar fiecare cutie copiată e încă un fișier de diferențe de întreținut.

Răspunsul centrului la #87: **doar plan, fără cod până nu-l vede sesiunea OS.**

## Cum stă `std` azi față de un OS nou (citit în sursa `rust-src` a nightly-ului instalat, 6 dec)
- **`std` are deja un strat de sistem, `library/std/src/sys/`.** Pentru fiecare sistem, același set de module: `alloc`, `args`, `env`, `fs`, `io`, `os_str`, `path`, `random`, `stdio`, `thread`, `thread_local`, `time`, `sync`, `net`, `process`, `pipe`, `exit`. Restul lui `std` e comun.
- **Ținta OS-ului are azi `os = "none"`.** Pentru un sistem pe care `std` nu-l cunoaște, se construiește doar ramura `unsupported`: totul răspunde „nu se poate” (`restricted_std`). Nu ajută singură.
- **Model de mărime:** sistemele mici adăugate recent (de exemplu Motor OS, alt OS scris în Rust, pe care `std` îl cunoaște deja) au cam 2 200 de rânduri proprii în `sys/`, plus ~30 de locuri unde `std` alege sistemul (un rând `cfg` fiecare). Apelurile propriu-zise stau într-o cutie a lor. Am citit doar ca să estimez mărimea, fără cod luat.

## Ce ar însemna pentru noi
1. **Ținta `x86_64-cyber`**, cu `os = "cyber"`, în locul lui `x86_64-cyber-user.json` cu `os = "none"`, doar pentru programele care vor `std`. Programele `no_std` de azi rămân neatinse.
2. **Stratul `sys/cyber`**, scris de noi peste apelurile de sistem existente (`cyber_user`). Bună parte există deja în `office/cyber_std`:
   - `fs`: fișiere, dosare, poziție / scurtare (P6-TUF-86);
   - `thread`: firele K6-04;
   - `time`: ceasul și timpul de la pornire;
   - `random`: `SYS_RANDOM`;
   - `alloc`: `mem_map`;
   - `stdio`: consola;
   - `args`: argumentele programului.

   La început, `process`, `pipe` și `net` răspund „nu se poate”. Rețeaua (TCP din `tls/`) e un pas al doilea.
3. **Un apel nou în nucleu, `SYS_FUTEX`** (așteaptă / trezește pe o adresă). E un singur apel, cu test în QEMU. Blocările din `std` (`Mutex`, `Condvar`, `Once`) sunt construite peste el. Fără el merg și cu „cedează rândul” (cum face acum `cyber_std`), dar consumă procesor. 🟡 E o schimbare de nucleu, deci o decide sesiunea OS.
4. **Firul principal cu stivă mai mare:** azi stiva are 64 KiB (`STACK_PAGES = 16`). Programele `std` se așteaptă la ~8 MiB. E o schimbare de nucleu, sau o rezolvă stratul `sys/cyber` pornind `main` pe un fir mare.
5. **Unde stă codul `std` schimbat.** Varianta propusă:
   - nightly-ul se fixează la o dată (azi `rust-toolchain.toml` spune doar `nightly`);
   - se ține o copie a lui `library/` din acea dată, cu stratul nostru adăugat, într-un dosar al repo-ului (`std-cyber/`), cu licențele Rust (MIT / Apache-2.0) păstrate și un `PATCH.md`;
   - construirea folosește copia (`-Zbuild-std` peste un `rust-src` local).

   La o schimbare de nightly se reface copia și se mută stratul nostru.
6. **După ce merge:** `office/cyber_std` și `office/vendor/` nu mai trebuie. Cutiile K.G.B. se copiază fără blocul `cyber_std`, iar `PATCH.md` rămâne doar cu diferențele de Windows.

## Pași (după „da”)
1. Fixarea nightly-ului. Copia `library/` în `std-cyber/`, cu ținta `x86_64-cyber` și un `sys/cyber` care întâi doar răspunde „nu se poate”. Proba: un „hello” cu `println!` construit cu `std`.
2. `alloc`, `stdio`, `args`, `exit`, `time`, `random`. Test în QEMU: `hello-std` afișează argumentele, ora și un număr aleator.
3. `fs` + `path` + `os_str`, din ce e deja scris în `cyber_std`. Test: scenariul `fs-seek` refăcut cu `std::fs`, plus `fsck.fat` curat.
4. `thread` + `thread_local` + `sync`, cu `SYS_FUTEX` dacă e aprobat. Test: testul de concurență K.G.B. (`concurrency.rs`) cu `std`.
5. `kgb-proba` construit cu `std`: aceleași 145 de teste, fără `cyber_std`.
6. Abia apoi cutiile mari: `calamine` (foi de calcul) și `typst` (PDF), fiecare cu testul lui.

## Test
- Fiecare pas are scenariul lui în `tests/scenarios.txt`.
- Programele `no_std` de azi nu se schimbă, deci toate scenariile vechi trebuie să treacă neatinse.

## Cât durează
O estimare: 1–2 săptămâni de lucru în laborator.
- pașii 1–3: ~4 zile;
- pasul 4: ~2 zile;
- pașii 5–6: ~3 zile, plus ce cer cutiile mari.

Fiecare nightly nou adaugă ~o oră de refăcut copia.

## Riscuri
- **`std` se schimbă des pe nightly.** Copia legată de o dată fixă evită surprizele, dar actualizarea cere muncă.
- **Mărimea programelor crește.** `std` adaugă câteva sute de KB la fiecare program care îl folosește. Programele mici de azi rămân `no_std`.
- **Panica:** `std` vrea să poată „desface” stiva. La noi rămâne `panic = abort`, ca acum.
- **Licența.** Codul `std` copiat e MIT / Apache-2.0. Se păstrează notificările. Stratul nostru e proprietar, ca restul OS-ului.

## Surse
- Sursa `std` din `rust-src` (MIT / Apache-2.0): structura `sys/` și lista de sisteme, citite.
- Motor OS (portul lui `std`): doar pentru estimarea mărimii. Nu e cod copiat.

## Întrebări pentru sesiunea OS / centru
1. Se aprobă direcția (copie fixă a lui `std` cu stratul nostru), înainte de orice cod?
2. **`SYS_FUTEX`** în nucleu: da / nu? Fără el, blocările merg cu „cedează rândul”, mai încet.
3. **Stiva firului principal:** se mărește în nucleu pentru programele `std`, sau o rezolvă stratul `sys/cyber`?

## Hotărârea și lucrul (D-018; „da”-ul lui Adrian 10 dec 2026 22:08, nota centrului 22:15)
Direcția: DA. `SYS_FUTEX` îl scrie sesiunea OS, la pasul „fire”. Stiva firului principal o face stratul nostru (2 MiB din
`SYS_MEM_MAP`), nucleul rămâne la 64 KiB. Lucrul pe `wip/tuf-std`; în `main` intră pas cu pas, unit de sesiunea OS.

**O schimbare față de plan, pasul 5:** în repo nu stă o copie întreagă a lui `library/` (84 MB), ci doar
`std-cyber/std.patch` (diferențele noastre, ~500 de rânduri). `tools/std-cyber.sh` ia `library/` din `rust-src`-ul
nightly-ului fixat (`std-cyber/NIGHTLY` = `nightly-2026-12-04`), aplică patch-ul în `build/std-cyber/library-<cheie>/` și
construiește cu `-Zbuild-std` din acea copie (`__CARGO_TESTS_ONLY_SRC_ROOT`). Efectul e același cu o copie fixă: aceeași
sursă la fiecare construire, iar la un nightly nou se reface doar patch-ul.

### Pasul 1 — gata (10 dec 2026, laboratorul TUF)
- Ținta `std-cyber/x86_64-cyber.json` (`os = "cyber"`, `singlethread` până la pasul „fire”).
- Stratul nostru în `std` (`std.patch`): `sys/pal/cyber` (apelurile de sistem, `_start`, stiva de 2 MiB pentru `main`),
  `sys/alloc/cyber.rs` (dlmalloc, deja în `std`, peste `SYS_MEM_MAP`), `sys/stdio/cyber.rs` (consola),
  `sys/args/cyber.rs`, `sys/random/cyber.rs` (`SYS_RANDOM`), ieșirea (`SYS_EXIT`); restul răspunde „nu se poate”.
- `std-cyber/hello-std`: `println!`, argumentele, `Vec`, `HashMap`, 8 MiB odată, `std::process::exit`.
- Scenariul `std-hello` (QEMU): trece. `boot`, `fire`, `kgb` trec neschimbate.

### Pasul 2 — gata (13 dec 2026, laboratorul TUF)
- `sys/time/cyber.rs`:
  - `Instant` = timpul de la pornire al nucleului (`SYS_SYSINFO` 0), cu pasul de un tic (10 ms);
  - `SystemTime` = ceasul plăcii (`SYS_TIME`), citit ca UTC, cu pasul de o secundă. Fără ceas → `UNIX_EPOCH`.
- `sys/thread/cyber.rs`:
  - `thread::sleep` folosește `SYS_SLEEP_MS`, rotunjit în sus, deci nu trezește niciodată mai devreme;
  - `yield_now` folosește `SYS_YIELD`.
- `sys/stdio/cyber.rs`:
  - `stdin` citește câte o linie de la tastatură (`SYS_READ_LINE`, cu ecou și Backspace în nucleu) și pune `\n` la capăt;
  - când nucleul refuză (nu mai există terminal), `stdin` e la sfârșit și dă 0.
- **Pagina de pază:** nu trebuie cod nou.
  - Nucleul lasă 2 MiB nemapați după fiecare regiune, iar ținta are sondele de stivă `inline`.
  - Proba: `hello-std stiva` coboară recursiv, iar căderea apare imediat sub stivă
    (`page fault la 0xffffffffde8`, chiar sub `REGIONS_START`).
  - Programul e oprit cu −1, raportul de cădere se scrie, iar nucleul merge mai departe.
- Scenariul `std-hello` are acum trei rulări (`unu doi`, `ceas` cu „salut std” pus în coada tastaturii, `stiva`)
  și trece în QEMU.
- **Atenție la placă:** dacă Windows-ul workstation-ului ține ceasul plăcii pe ora locală, `SystemTime` e decalat
  cu fusul orar. Se rezolvă când OS-ul își ia ora din rețea (SNTP).

### Pasul 3 — gata (15 dec 2026, laboratorul TUF)
- `sys/fs/cyber.rs` = `std::fs` peste apelurile de fișiere ale OS-ului (`SYS_OPEN` / `READ` / `WRITE` / `SEEK` /
  `TRUNCATE` / `SYNC` / `CREATE` / `REMOVE` / `RENAME` / `STAT` / `LIST`), cu aceleași reguli ca `office/cyber_std`:
  - `rename` peste un fișier existent: vechiul primește întâi numele `<țintă>.inlocuit~`; după o pană de curent între
    pași, copia veche e pusă la loc la următoarea deschidere sau listare;
  - FAT32 nu ține ore și drepturi: orele dau „nesuportat”, iar fișierele nu sunt niciodată „doar citire”;
  - încuietorile (`lock` / `try_lock`) sunt ținute de bibliotecă, doar în programul care le-a pus;
  - un folder se deschide doar pentru citire (pentru `sync_all` sau listare).
- `sys/io/error/cyber.rs`: erorile OS-ului devin `ErrorKind`-urile lui `std`.
  - Exemplu: −3 → `NotFound`, iar `raw_os_error()` = `Some(3)`.
  - Textul e cel românesc al OS-ului: „nu exista (os error 3)”.
- `sys/path/unix_like.rs`: o cale care începe cu `/` e absolută și pe `cyber`. Fără schimbare, `is_absolute()` dădea
  `false` și `canonicalize` refuza. `canonicalize` doar adună `.` și `..`, fiindcă nu există legături sau folder curent.
- Proba `hello-std fisiere /acasa/std` face 10 verificări:
  - `create_dir_all`, `write` / `read_to_string`, `append`;
  - `seek` cu scriere la mijloc și citire de la capăt, `set_len` / `metadata`;
  - `rename` peste un fișier, `read_dir`;
  - erorile (lipsă, există deja, folder plin);
  - `Path` / `canonicalize`, `copy` + `remove_dir_all`.
- Proba rulează în memorie (ramfs), deci nu depinde de disc. Scenariul `std-hello` și `fs-seek` trec în QEMU
  (15 dec, TUF).

### Pasul 4 — gata (16 dec 2026, laboratorul TUF)
- Ținta nu mai e `singlethread`. Blocările lui `std` (`Mutex`, `RwLock`, `Condvar`, `Once`, `park`) sunt cele cu
  „futex” din `std`, peste `sys/sync/futex/cyber.rs` = apelul `58 futex` al OS-ului (P6-494). Firele care așteaptă nu
  consumă procesor.
- `sys/thread/cyber.rs` = `std::thread` peste firele K6-04 (`37` / `38` / `39`):
  - fiecare fir are o stivă de cel puțin 2 MiB, din `SYS_MEM_MAP`;
  - nucleul nu lasă `mem_unmap` cât programul are alte fire, deci stivele nu se dau înapoi. Un fir care se termină își
    marchează stiva liberă chiar înainte de `thread_exit` (doar din registre, fără să mai atingă stiva), iar firul
    următor o refolosește. Așa, 420 de fire pornite unul după altul folosesc aceleași câteva stive;
  - `available_parallelism` = procesoarele pornite (rândul „procesor:” din „Despre sistem”, `SYSINFO 4`).
- **`thread_local!`:** nucleul nu ține un registru propriu pentru fiecare fir (FS). Stratul nostru găsește tabelul
  firului după stivă: fiecare stivă e o regiune aleasă de `std` (cei 2 MiB ai lui `main` și stivele firelor), iar
  `sys/pal/cyber/tls.rs` ține 65 de rânduri (început, sfârșit, valorile). Destructorii rulează la sfârșitul firului,
  în `std`, ca la Hermit și Xous. Fără schimbare de nucleu.
- Proba `hello-std fire`, 13 verificări:
  - firele întorc valori; `Mutex` cu 4 fire × 20 000; `Condvar` cu 1 000 de predări; așteptarea de 50 ms;
  - `thread_local!` diferit în fiecare fir, plus destructorii lui; `OnceLock` făcut o singură dată din 8 fire;
  - `RwLock`, canalul `mpsc` cu 3 × 1 000 de mesaje, `thread::scope` + `Barrier`, numele firului + `park` / `unpark`;
  - 420 de fire (unite și neunite): memoria crește cu mai puțin de 200 MiB (fără refolosire ar fi 840 MiB).
- Scenariile `std-fire` (4 nuclee) și `std-fire-1` (un nucleu) trec în QEMU.

### Pasul 5 — gata (16 dec 2026, laboratorul TUF)
- `std-cyber/kgb-std` = testele K.G.B. din `office/kgb-proba`, construite cu `std`:
  - fără `cyber_std` și fără copiile adaptate din `office/vendor`; `zip` și `flate2` vin neschimbate de pe crates.io;
  - cutiile K.G.B. sunt aceeași copie (`office/kgb`). Pe `target_os = "cyber"` iau ramura de Linux, cu `std` obișnuit
    (inclusiv `tracing-subscriber` și `quick-xml`, care pe `cyber_std` nu mergeau);
  - `build.rs` e cel din `kgb-proba`, inclus (aceleași teste lăsate deoparte, cu același motiv).
- Ce a trebuit adăugat în `std`:
  - `std::os::cyber::fs::FileExt` (`read_at` / `write_at`), plus o ramură de două rânduri în
    `office/kgb/kgb-store/src/fsutil.rs` (scrisă în `office/kgb/PATCH.md`);
  - `SystemTime` cu pas de o milisecundă (ceasul plăcii citit o dată, apoi + timpul de la pornire, ca în `cyber_std`):
    K.G.B. ordonează copiile de siguranță după ora lor, iar multe se fac în aceeași secundă;
  - **o greșeală a pasului 4, găsită aici:** pe un procesor, un fir care elibera și relua încuietoarea în buclă o
    ținea aproape mereu, iar firele trezite nu mai ajungeau la rând (testul de concurență K.G.B. nu s-a terminat în
    25 de minute). Leacul: după o trezire, firul care trezește își cedează rândul (`sys/sync/futex/cyber.rs`).
- Scenariul `kgb-std` (QEMU, un procesor, discul FAT32): 145 de teste K.G.B. trec în 53 s (cu `cyber_std`: 135 s),
  apoi depozitul și `.docx`-ul păstrate și recitite de alt program. `tools/after-kgb-std.sh` le verifică din Linux.

### Pasul 6a — foile de calcul, gata (16 dec 2026, laboratorul TUF)
- `std-cyber/calc-std`: `calamine` 0.40 (citire `.xlsx` / `.ods`) și `rust_xlsxwriter` 0.106 (scriere `.xlsx`), luate
  neschimbate de pe crates.io; ~60 de cutii, nicio licență GPL. Nimic nou în `std`: s-au construit din prima.
- Fișierele de probă le face `tools/calc-std-fisiere.py` pe calculator (XML scris de noi după ECMA-376 și OpenDocument
  1.2, aceleași octeți la fiecare rulare), deci OS-ul citește fișiere pe care nu le-a făcut nicio cutie folosită aici:
  text cu diacritice, număr, adevărat / fals, dată, formulă cu rezultatul păstrat, a doua foaie.
- Scenariul `calc-std`: 11 verificări pe fiecare din cele trei fișiere (`.xlsx` străin, `.ods` străin, `.xlsx` scris
  în OS), apoi alt proces recitește foaia scrisă. `tools/after-calc-std.sh`: `fsck.fat` curat și foaia deschisă din Linux.
  Proba inversă: cu o valoare schimbată în fișierul străin, scenariul pică și spune care valoare.

### Pasul 6b — PDF cu `typst`, gata (16 dec 2026, laboratorul TUF)
- `std-cyber/pdf-std`: `typst` 0.15.1 + `typst-pdf` (~290 de cutii de pe crates.io; licențe MIT / Apache-2.0 / BSD /
  Zlib / Unicode, nimic GPL). Construit pentru OS, a picat o singură cutie: `stacker` (mărește stiva), care pe un
  sistem necunoscut cere `mmap` din `libc`. Copia ei din `std-cyber/vendor/stacker` are două rânduri schimbate (OS-ul
  nostru pus în lista lui Hermit / Motor OS: stiva nouă din alocator), scrise în `std-cyber/vendor/PATCH.md`.
- Programul: fonturile din `/fonts` ale OS-ului (Go, cu Ș / Ț), sursa și fișierele ei din dosarul ei (nimic din afară),
  data din ceasul OS-ului; lucrul pe un fir cu stivă de 32 MiB; PDF-ul scris, apoi recitit și comparat.
- Scenariul `pdf-std` (4 procesoare, 1 GiB): `/disk/doc/factura.typ` (tabel, sume calculate de document, o notă citită
  din fișier, data, două pagini) → `/disk/pdf-std.pdf`; apoi un document care vrea `../cyber.rw` e refuzat cu mesaj,
  fără PDF. `tools/after-pdf-std.sh`: `fsck.fat` curat, `pdfinfo` (2 pagini A4, titlul), `pdffonts` (Go), `pdftotext`
  (diacriticele, `921.5 lei`, nota, data, numerele paginilor).
- Mărime: programul are ~25 MB (fără simboluri), cel mai mare din OS; datele lui `typst` (silabisire, Unicode) sunt
  în el.

### Ce urmează
- **Unit în `main` (sesiunea OS, 16 dec 2026).** `cyber_std` și `office/vendor` rămân: `office/kgb-proba` le folosește, iar o ștergere cere „da”-ul lui Adrian.
- Pasul 6 e gata. `kgb-std`, `calc-std` și `pdf-std` intră doar în imaginea scenariului lor (P6-505).
- După ce sesiunea OS unește pasul 5: `kgb-proba` (cu `cyber_std`) și `kgb-std` merg una lângă alta. Ce se șterge sau
  rămâne din `cyber_std` / `office/vendor` hotărăște sesiunea OS (nimic nu se șterge fără hotărâre).
