# P6-TUF-86 — Adaptorul `kgb-core` + `kgb-store` pe OS (coada #85 a Laboratorului TUF, lotul „office în OS”) — PLAN

## Scop
Modulele de birou ale lui Adrian din `Adriancu91/K.G.B` (Rust, public, proprietar Adrian; versiunea citită: commit `90c42f0`,
13 nov) să ruleze în OS **neschimbate**. Pentru asta, nucleul lor (`kgb-core`) și depozitul lor de date (`kgb-store`)
primesc un strat sub ele care folosește discul / stick-ul, ceasul și numerele aleatoare ale OS-ului, în locul celor de Windows.
**Ce nu intră:** nimic din Suran (`app/cos/`, ERP, DEEE / SIATD / EWC / borderou), nimic din Tauri / WebView, `kgb-net`, `kgb-business`.

## Ce au nevoie modulele de la nucleu
Am numărat ce folosesc cele 5 module ale pasului următor (#86: `calc`, `notes`, `planner`, `contracts`, `vault`):
- Din `kgb_core`, doar:
  - `CoreError` / `CoreResult`;
  - `workspace::now_ms`;
  - `modules::{Module, ModuleContext}`;
  - `manifest::Manifest`;
  - `notifications::{Level, Notice}`;
  - `ids::cui_valid`.
- Din `kgb_store`: `Fields`, `RecordState`, `Write`, `Query`, `Cond`, `Sort`.
- `kgb-core` are în total ~15 000 de rânduri, iar `kgb-store` ~5 000.

## Dependențele, verificate pe ținta OS-ului (fără `std`, `x86_64-cyber-user`, 5 dec)
Am construit o cutie de probă cu exact versiunile din `Cargo.toml`-ul K.G.B.
- **Merg fără `std`** (doar `core` + `alloc`, fără funcțiile implicite):
  - `serde` (cu `derive`);
  - `serde_json` (`alloc`, `raw_value`);
  - `uuid` (`serde`, v4, v5, v7);
  - `blake3` (`pure`);
  - `crc32fast`, `base64`, `zeroize`, `semver`, `tracing`;
  - `ed25519-dalek` 3.0.
- **`getrandom` 0.4.3 merge** cu sursa noastră de numere aleatoare: `--cfg getrandom_backend="custom"` + `__getrandom_v03_custom`, care cheamă `SYS_RANDOM`.
- **Nu merge fără `std`:** `quick-xml` (cere `std` prin `memchr`). E folosit doar de știrile RSS (`news.rs`), care rămân afară.
- **`tracing-subscriber`** e doar `std`. Jurnalul (`log.rs`) se înlocuiește cu jurnalul OS-ului.
- **`tempfile`** e doar pentru teste pe gazdă.

## Ce folosesc nucleul și depozitul din `std`, și ce le dăm în loc
`kgb-store` folosește:
- fișiere (`File`, `OpenOptions`: adăugare la capăt, citire la o poziție, `set_len`, `sync_all`);
- `read_dir`, `create_dir_all`, `rename`, `remove_file`, `metadata`;
- `HashMap`, `Instant`, `SystemTime`;
- un fir (`thread::spawn` + `mpsc`, la compactare).

`kgb-core` mai folosește `catch_unwind` de două ori: un modul care se oprește cu panică nu închide aplicația.

**Soluția: o cutie mică `cyber_std`** (în `user/src/`), legată în cele două cutii cu `extern crate cyber_std as std;`. Așa, căile `std::fs::File`, `std::io::Write`, `std::path::Path` etc. din codul lui Adrian rămân la fel. Ea dă doar ce se folosește:
- `fs`: `File` / `OpenOptions` / `read_dir` / `rename` / `remove_file` / `create_dir_all` / `metadata`, peste apelurile OS-ului;
- `io`: `Read` / `Write` / `Seek` / `Error` / `ErrorKind`;
- `path`: `Path` / `PathBuf` (șiruri cu `/`);
- `time`: `Instant` din timpul de la pornire, `SystemTime` din ceasul calculatorului;
- `collections`: `HashMap` / `HashSet` din cutia `hashbrown` (MIT / Apache; e tabela pe care o folosește și `std` în interior). La implementare a fost mai simplu decât `BTreeMap`: interfața e aceeași cu cea din `std`;
- `sync`, `thread`, `mpsc`, peste firele OS-ului (K6-04).

**Rămân câteva schimbări mici în codul lui Adrian**, scrise într-un fișier de diferențe păstrat lângă copie (`office/kgb/PATCH.md`), ca să se poată reface la o versiune nouă:
- `#![no_std]` + `extern crate cyber_std as std;`;
- `fsutil.rs`: înlocuirea atomică (`MoveFileExW`) devine redenumirea OS-ului cu scrierea sigură de la P6-146;
- `log.rs` scos;
- `news` / `radio` / `weather` / `peers` / `replication` / `chat` puse sub o funcție Cargo `complet`, oprită în OS;
- `catch_unwind` devine apel direct. Programele noastre se opresc la panică (`panic = abort`), iar o panică oprește doar programul acelui modul, nu OS-ul. Scrierile depozitului sunt loturi atomice, deci nu rămâne nimic pe jumătate.

## Ce trebuie adăugat în OS
1. **Apeluri de sistem noi pentru fișiere:**
   - `SYS_SEEK` (poziția într-un fișier deschis: de la început / curentă / sfârșit);
   - `SYS_TRUNCATE` (`set_len`; în FAT32: eliberarea clusterelor de după).

   Azi un fișier se deschide doar de la început și nu se poate scurta. Jurnalul depozitului se scrie la capăt și se repară prin scurtare.
2. **`cyber_std`**, cu teste: un program `kgb-proba` care deschide un depozit și scrie, citește, caută, compactează, se închide și redeschide (jurnalul refăcut), plus un test de „curent tăiat la jumătatea unui lot”.

## Unde stau datele
Dosarul de lucru K.G.B. stă sub „acasă” (P6-TUF-81): `<acasa>/kgb/`, adică pe stick. Formatul depozitului e **același** ca pe Windows (jurnal cu CRC32 pe cadru), deci, dacă centrul vrea, același dosar se poate deschide pe amândouă.

## Pași
1. Copierea codului `crates/kgb-core` + `crates/kgb-store` în repo, la `office/kgb/` (commit-ul de plecare notat, `LICENSES.md` păstrat), plus `PATCH.md`.
2. `SYS_SEEK` + `SYS_TRUNCATE` în nucleu, cu testul lor în QEMU (FAT32, inclusiv `fsck.fat` curat după scurtare).
3. `cyber_std`, construit pe măsură: compilez, iau ce lipsește din eroare, adaug, iau următorul.
4. `kgb-store` compilat pentru OS. Testele lui de unitate rulează pe gazdă, neschimbate. Testul nou în QEMU: `kgb-proba`.
5. `kgb-core` (fără părțile din funcția `complet`) compilat pentru OS. Testul în QEMU: un modul de probă trece prin `ModuleContext` (permisiuni, notificări).
6. Abia apoi #86: modulele mici, fiecare cu testele lui rulate în QEMU.

## Test
- `fs-seek`: poziționare, scriere la capăt, scurtare, citire la o poziție; `fsck.fat` curat.
- `kgb-proba`: depozitul scris și redeschis, jurnalul refăcut după o „tăiere” intenționată la jumătatea unui lot (lotul întreg sau deloc).
- Testele de gazdă ale lui `kgb-store` trec pe copia din `office/kgb/` (`cargo test` pe Linux), ca dovadă că schimbările nu le-au stricat.

## Riscuri
- **`cyber_std` poate crește mult** dacă un modul folosește ceva rar din `std`. Răspunsul: se adaugă doar ce cere compilatorul, cu un test pentru fiecare piesă.
- **Versiunile noi ale lui K.G.B.:** copia se reface din `PATCH.md`. Dacă centrul preferă, aceleași schimbări pot intra direct în K.G.B. ca funcție `no_std`; vezi întrebarea 1.
- **`HashMap` din `hashbrown`:** ordinea de parcurgere e alta decât pe Windows, dar și acolo e întâmplătoare, deci codul nu depinde de ea. Aceleași teste trec pe gazdă și în OS.

## Surse
Codul lui Adrian (K.G.B., proprietar, preluat cu permisiunea din `OFFICE-IN-OS.md`). Dependențele străine au licențe MIT / Apache, cu notificările păstrate. Restul e cod scris de noi.

## Întrebări pentru centru (în `raport.md`)
1. **Copie în repo-ul OS** (`office/kgb/` + `PATCH.md`), sau **schimbările direct în K.G.B.** ca funcție `no_std` (o singură sursă, dar e alt proiect)? Propun copia acum. Mutarea în K.G.B. se poate face după ce merge.
2. **Același format de date ca pe Windows**, ca să deschizi același dosar `kgb/` de pe stick în amândouă? Propun da: formatul nu se schimbă.
3. **`SYS_SEEK` / `SYS_TRUNCATE`** sunt apeluri de sistem noi în nucleu. Sunt în regulă pe ramura laboratorului, cu testele lor?
