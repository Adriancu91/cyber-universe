# office/ — modulele de birou ale lui Adrian (K.G.B.) în Cyber Universe OS

Planul: `docs/plans/P6-TUF-86.md`.

- **`kgb/`**: copia cutiilor K.G.B. pe care le folosește OS-ul, luate din `Adriancu91/K.G.B`, commit `90c42f0`, 13 nov.
  - Proprietar: Adrian, cu licența K.G.B. Registrul licențelor e în `kgb/LICENSES.md`.
  - Codul e cel din K.G.B. Diferențele sunt doar cele scrise în `kgb/PATCH.md`.
  - **K.G.B. nu se modifică.** O versiune nouă se ia copiind din nou și refăcând `PATCH.md`.
  - Copia are `kgb-store` (depozitul de date) și `kgb-core` (spațiul de lucru, modulele, permisiunile, documentele, partenerii etc.), fără știrile RSS și fără jurnalul Windows.
  - Modulele mici (#86): `modules/kgb-calc`, `modules/kgb-contracts`, `modules/kgb-notes`. `kgb-planner` și `kgb-vault` așteaptă: cer `kgb-sheets` / `kgb-extract` / `kgb-docs` (lotul #87 / #88).
- **`cyber_std/`**: partea din `std` de care au nevoie cutiile K.G.B. (fișiere, căi, erori, timp, liste, blocări), scrisă de noi peste apelurile de sistem ale OS-ului (`cyber_user`).
  - O cutie K.G.B. o leagă cu `extern crate cyber_std as std;`, așa că `std::fs::File` din codul lui Adrian rămâne la fel.
  - Ce e diferit față de Windows sau Linux e scris la începutul fiecărui fișier. De exemplu, înlocuirea unui fișier prin `rename` se face cu o copie veche, pusă la loc dacă s-a tăiat curentul.
  - Dependențe străine:
    - `hashbrown` (MIT OR Apache-2.0), pentru `HashMap` / `HashSet`;
    - `getrandom` (MIT OR Apache-2.0), cu sursa noastră de numere aleatoare (`SYS_RANDOM`).
- **`kgb-proba/`**: programul `/bin/kgb-proba`. Rulează în OS **testele cutiilor K.G.B. copiate**, adică fișierele din `kgb/*/tests/`, aceleași pe care le rulează `cargo test` pe Windows sau Linux: 142 de teste în OS.
  - Pe lângă `kgb-store` și `kgb-core`, rulează și testele modulelor calc, contracts și notes.
  - `build.rs` scoate doar rândurile `#[test]`; testele nu se rescriu.
  - Testele lăsate deoparte în OS sunt listate, cu motivul, în `build.rs`:
    - jurnalul aplicației Windows;
    - prinderea panicii;
    - cheia dispozitivului sigilată DPAPI (identitate, invitații, organizație, replicare: pică și pe Linux, în K.G.B.-ul original);
    - procesul copil;
    - știrile RSS.
  - Apoi programul scrie un depozit (`kgb-proba pastreaza`), iar alt program îl recitește de pe disc (`kgb-proba verifica`).

## Cum se testează
- **În QEMU:** `tools/test.sh kgb`.
  - Rulează toate testele `kgb-store` pe discul FAT32, apoi depozitul păstrat și recitit.
  - `tools/after-kgb.sh` verifică discul cu `fsck.fat` și citește `MANIFEST`-ul depozitului din Linux.
- **Pe gazdă (Linux), aceleași teste pe copie, ca dovadă că `PATCH.md` nu a stricat nimic:**
  `cd office/kgb && cargo test -p kgb-store`.
- **Construirea:** `tools/build.sh` construiește `office/kgb-proba` (setări Cargo proprii în `kgb-proba/.cargo/`) și pune programul în `/bin`.

## Surse
- Codul lui Adrian: K.G.B., preluat cu permisiunea din `OFFICE-IN-OS.md` din hub.
- `cyber_std`: scris de la zero după documentația publică a lui `std` (semnăturile funcțiilor). Nu e cod copiat din biblioteca Rust.
