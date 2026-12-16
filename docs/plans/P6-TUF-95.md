# P6-TUF-95 — Documentele suitei office în OS (planul 5.1, 5.2, 5.3; rândul 7 din coada laboratorului)

**Ramura:** `wip/tuf-office-std` · **Scenariul:** `office-std` · **Depinde de:** P6-TUF-89 (`std` pentru OS, gata).

## Scop
Modulele de documente ale lui Adrian din K.G.B. să ruleze în OS cu testele lor, pe fișierele de probă ale suitei:
- **5.1 documente:** `kgb-docs`: modele `.docx` completate, documente PDF făcute cu `typst` (fonturile incluse), formulare;
- **5.2 foi de calcul:** `kgb-sheets`: `.xlsx` / `.ods` / `.xls` / `.csv` citite, editate și salvate, formule calculate cu `ironcalc`, cele 12 șabloane;
- **5.3 PDF:** `kgb-pdf`: citire, rotire, pagini scoase / unite, ștampile ca adnotări, zone ascunse definitiv, datele formularelor;
  plus `kgb-extract` (datele scoase din facturi PDF și foi, cu confirmare).

## Cum
1. Cele patru module și `testdata/` se copiază **neschimbate** din `Adriancu91/K.G.B` (același commit `90c42f0`) în `office/kgb/`;
   singura schimbare e în `office/kgb/Cargo.toml` (membrii și dependențele lor din K.G.B.), scrisă în `office/kgb/PATCH.md`.
2. `std-cyber/office-std`: programul construit cu `std`-ul adevărat al OS-ului. `build.rs` transformă fișierele de test K.G.B. în
   funcții obișnuite, ca la `kgb-proba`; în plus, `env!("CARGO_MANIFEST_DIR")` devine dosarul modulului pe discul de probă
   (`/disk/kgb/modules/<modul>`), unde scenariul pune fișierele de probă. **Niciun test nu e lăsat deoparte.**
3. `office-std pastreaza` scrie prin module, cu aceleași comenzi ca aplicația: factura din șablon (`.xlsx` cu formule), un model
   `.docx` completat, oferta în PDF și un PDF de probă cu ștampilă pe fiecare pagină; `office-std verifica` (alt program) le recitește.
4. `tools/after-office-std.sh` le citește din Linux: `zipfile` (CRC, formulele, textul cu diacritice), `pdfinfo` / `pdftotext`, adnotările.

## Fișiere
`office/kgb/modules/kgb-{sheets,pdf,docs,extract}/`, `office/kgb/testdata/`, `office/kgb/Cargo.toml`, `office/kgb/PATCH.md`,
`std-cyber/office-std/`, `tests/disk/office-std/` (legături spre `office/kgb/testdata` și `models/`, ca fișierele să nu fie de două ori
în repo), `tools/test.sh` (urmează legăturile spre dosare când pune fișierele pe disc), `tools/after-office-std.sh`,
`kernel/src/main.rs` (`test_office_std`), `kernel/Cargo.toml`, `tests/scenarios.txt`, `tools/build.sh`, `tools/std-cyber.sh`.

## Test
`tools/test.sh office-std` (4 procesoare, 1 GiB): toate testele celor patru module, apoi fișierele păstrate și recitite, apoi
`tools/after-office-std.sh`. Pe gazdă, aceleași teste pe copie: `cd office/kgb && cargo test -p kgb-sheets -p kgb-pdf -p kgb-docs -p kgb-extract`.

## Riscuri
- Programul are ~48 MB (fonturile `typst-assets` sunt incluse): intră doar în imaginea scenariului lui (ca la P6-505).
- Prezentările `.pptx` (vedere, din 5.3) nu există în K.G.B.: rămân un pas separat, de scris de la zero.

## Licențe
~400 de cutii pe ținta OS-ului: MIT / Apache-2.0 / BSD / Zlib / Unicode / Unlicense / BSL-1.0 / CC0; niciuna GPL sau MPL
(`r-efi` are LGPL doar ca a treia variantă, alături de MIT / Apache-2.0, și nu intră în program). Fonturile din `typst-assets`:
SIL OFL 1.1 (Libertinus, New Computer Modern) și licența Bitstream Vera (DejaVu Sans Mono), ambele permit includerea.
Codul K.G.B. e al lui Adrian (proprietar).

## Surse
Codul și testele K.G.B. (Adrian). Bibliotecile de pe crates.io, neschimbate (doar `stacker`, deja potrivit la P6-TUF-89 pasul 6b).
Nimic copiat din alte proiecte.
