# office/ — modulele de birou ale lui Adrian (K.G.B.) în Cyber Universe OS

Planurile: `docs/plans/P6-TUF-86.md` (nucleul, depozitul, modulele mici), `docs/plans/P6-TUF-87.md` (documentele).

- **`kgb/`**: copia cutiilor K.G.B. pe care le folosește OS-ul, luate din `Adriancu91/K.G.B`, commit `90c42f0`, 13 nov.
  - Proprietar: Adrian, cu licența K.G.B. Registrul licențelor e în `kgb/LICENSES.md`.
  - Codul e cel din K.G.B. Diferențele sunt doar cele scrise în `kgb/PATCH.md`.
  - **K.G.B. nu se modifică.** O versiune nouă se ia copiind din nou și refăcând `PATCH.md`.
  - Copia are `kgb-store` (depozitul de date) și `kgb-core` (spațiul de lucru, modulele, permisiunile, documentele, partenerii etc.), fără știrile RSS și fără jurnalul Windows.
  - Modulele mici (#86): `modules/kgb-calc`, `modules/kgb-contracts`, `modules/kgb-notes`. `kgb-planner` și `kgb-vault` așteaptă: cer `kgb-sheets` / `kgb-extract` / `kgb-docs` (lotul #87 / #88).
  - Documentele (#87, varianta C a centrului): `modules/kgb-write` (texte `.sdoc` / `.docx`). `kgb-docs`, `kgb-pdf` și `kgb-extract` așteaptă planul unui `std` adevărat pentru OS (Typst, hayro, lopdf: ~350 de cutii).
- **`cyber_std/`**: partea din `std` de care au nevoie cutiile K.G.B. (fișiere, căi, erori, timp, liste, blocări), scrisă de noi peste apelurile de sistem ale OS-ului (`cyber_user`).
  - O cutie K.G.B. o leagă cu `extern crate cyber_std as std;`, așa că `std::fs::File` din codul lui Adrian rămâne la fel.
  - Ce e diferit față de Windows sau Linux e scris la începutul fiecărui fișier. De exemplu, înlocuirea unui fișier prin `rename` se face cu o copie veche, pusă la loc dacă s-a tăiat curentul.
  - Dependențe străine:
    - `hashbrown` (MIT OR Apache-2.0), pentru `HashMap` / `HashSet`;
    - `getrandom` (MIT OR Apache-2.0), cu sursa noastră de numere aleatoare (`SYS_RANDOM`).
- **`vendor/`** (P6-TUF-87): cutii străine copiate și adaptate pentru OS, fiecare cu licența ei lângă cod și cu `PATCH.md`: `zip` 9.4.1 și `flate2` 1.1.11. Vezi `vendor/README.md`.
- **`LICENTE.md`**: toate cutiile străine care intră în programele office ale OS-ului, cu licența fiecăreia.
- **`kgb-proba/`**: programul `/bin/kgb-proba`. Rulează în OS **testele cutiilor K.G.B. copiate**, adică fișierele din `kgb/*/tests/`, aceleași pe care le rulează `cargo test` pe Windows sau Linux: 145 de teste în OS.
  - Pe lângă `kgb-store` și `kgb-core`, rulează și testele modulelor calc, contracts, notes și write.
  - Totul rulează pe un fir cu stivă de 8 MiB, ca un program pe Windows / Linux: stiva proprie a unui program în OS are 64 KiB, iar compresia `zip` cere mai mult.
  - `build.rs` scoate doar rândurile `#[test]`; testele nu se rescriu.
  - Testele lăsate deoparte în OS sunt listate, cu motivul, în `build.rs`:
    - jurnalul aplicației Windows;
    - prinderea panicii;
    - cheia dispozitivului sigilată DPAPI (identitate, invitații, organizație, replicare: pică și pe Linux, în K.G.B.-ul original);
    - procesul copil;
    - știrile RSS.
  - Apoi programul scrie un depozit și un document `.docx` comprimat (`kgb-proba pastreaza`), iar alt program le recitește de pe disc (`kgb-proba verifica`).

- **Modulele de documente** (P6-TUF-95, planul 5.1–5.3): `modules/kgb-sheets` (foi `.xlsx` / `.ods` / `.csv`, formule cu `ironcalc`, șabloane),
  `modules/kgb-pdf` (PDF: citire, pagini, ștampile, zone ascunse, formulare), `modules/kgb-docs` (modele `.docx` și PDF cu `typst`),
  `modules/kgb-extract` (date scoase din facturi și foi), plus `testdata/` (fișierele de probă K.G.B.). Copiate neschimbate; se construiesc
  pentru OS doar cu `std`-ul adevărat: programul `std-cyber/office-std`, scenariul `office-std`.
- **`std-cyber/kgb-std`** (P6-TUF-89 pasul 5): aceleași teste, construite cu `std`-ul adevărat al OS-ului, fără `cyber_std` și fără `vendor/`. Scenariul `kgb-std`.

## Cum se testează
- **În QEMU:** `tools/test.sh kgb`.
  - Rulează toate testele `kgb-store` pe discul FAT32, apoi depozitul păstrat și recitit.
  - `tools/after-kgb.sh` verifică discul cu `fsck.fat`, citește `MANIFEST`-ul depozitului din Linux și deschide `.docx`-ul scris în OS cu `zipfile` din Python (sumele CRC, textul).
- **Pe gazdă (Linux), aceleași teste pe copie, ca dovadă că `PATCH.md` nu a stricat nimic:**
  `cd office/kgb && cargo test -p kgb-store`.
- **Construirea:** `tools/build.sh` construiește `office/kgb-proba` (setări Cargo proprii în `kgb-proba/.cargo/`) și pune programul în `/bin`.

## Surse
- Codul lui Adrian: K.G.B., preluat cu permisiunea din `OFFICE-IN-OS.md` din hub.
- `cyber_std`: scris de la zero după documentația publică a lui `std` (semnăturile funcțiilor). Nu e cod copiat din biblioteca Rust.
