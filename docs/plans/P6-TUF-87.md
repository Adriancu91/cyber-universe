# P6-TUF-87 — Modulele de documente K.G.B. în OS (coada #87 a Laboratorului TUF, lotul „office în OS”) — PLAN

## Scop
Cele patru module de documente ale lui Adrian din `Adriancu91/K.G.B` (commit `90c42f0`) să ruleze în OS, la fel ca `calc` / `notes` / `contracts` de la #86:
- `kgb-write`: texte `.docx`;
- `kgb-docs`: documente din modele, cu PDF;
- `kgb-pdf`: citire, desenare și semnare PDF;
- `kgb-extract`: scoaterea textului din PDF / foi de calcul.

K.G.B. nu se modifică. Copia stă în `office/kgb/modules/`, cu schimbările în `PATCH.md`.

## Cât de mari sunt (numărate pe 5 dec)
| Modul | Rânduri | Cutii străine (toate, cu dependențele lor) | Ce cer greu |
|---|---|---|---|
| `kgb-write` | 366 | 61 | `zip` (deflate) |
| `kgb-extract` | 946 | 392 | `lopdf`, `csv`, `kgb-pdf`, `kgb-sheets` |
| `kgb-docs` | 1 949 | 376 | `zip`, `quick-xml`, `typst` (+ fonturi), `lopdf`, `kgb-sheets` |
| `kgb-pdf` | 1 991 | 354 | `lopdf`, `hayro` (desenare PDF), `typst` |

Pentru comparație, `calc` + `notes` + `contracts` + nucleul au avut nevoie de ~20 de cutii străine.

## Proba făcută (5 dec): cutii străine construite pentru ținta OS
Aceeași metodă ca la #86: copia cutiei primește 7 rânduri în `lib.rs` (`extern crate cyber_std as std` doar pe OS) și o dependență în `Cargo.toml`. Tot ce lipsește se adaugă în `cyber_std`.
- **`quick-xml` 0.42: se construiește.** A cerut doar `memchr` fără funcțiile implicite.
- **`csv` 1.4: se construiește.**
- **`zip` 9 (deflate, prin `flate2` în Rust curat): aproape.**
  - Au lipsit și s-au adăugat în `cyber_std`: `OnceLock`, `Read::bytes`, `Read::chain`, `DefaultHasher`.
  - Mai rămân 34 de erori, de 19 feluri. Sunt piese mici:
    - feluri de erori (`BrokenPipe`, `FileTooLarge`, `CrossesDevices`);
    - `io::repeat`, `Take::limit`;
    - `Path::canonicalize`, `fs::read_link`, `fs::set_permissions`, `symlink_metadata` (pe FAT32 nu există legături: răspuns „nu e legătură”);
    - `IndexMap` fără hasher implicit: un rând în `zip`, cu `RandomState` dat explicit.
  - Estimare: o zi de lucru.
- **`lopdf`, `hayro`, `typst`: neîncercate.** Fiecare aduce 70–300 de cutii: fonturi, imagini, compresie, desenare, `rayon` (fire paralele).
  - Metoda „7 rânduri + piese în `cyber_std`” merge, dar fiecare cutie copiată e încă un fișier de diferențe de ținut la zi.
  - La ~350 de cutii nu mai e o cale bună.

Completările din `cyber_std` sunt pe `wip/tuf-kgb` (commit `241e27d`). Scenariul `kgb` trece în continuare (142 de teste).

## Variantele
**A. Pe bucăți, cu copii de cutii (metoda de acum).**
- `kgb-write` acum: `zip` + `flate2` + ~5 cutii mici, toate MIT / Apache.
- Apoi partea din `kgb-extract` care nu cere PDF (foi de calcul / CSV), după `kgb-sheets` (#88).
- PDF-ul (`lopdf` / `hayro` / `typst`) mai târziu.
- Plus: rezultat repede, totul testat în QEMU.
- Minus: PDF-ul rămâne pe dinafară o vreme, și fiecare cutie copiată cere întreținere.

**B. Un `std` adevărat pentru OS.** Ținta OS-ului devine cunoscută de biblioteca standard Rust (`std` construit din sursă, cu un strat „sys” al nostru).
- Plus: cele ~350 de cutii se construiesc neschimbate, fără copii. Merge la fel pentru `typst`, `hayro` și `kgb-sheets`.
- Minus: e o lucrare mare (estimare 1–2 săptămâni).
  - Stratul „sys” al lui `std` e cod nou al nostru.
  - Mai cere fire, timp, fișiere și variabile de mediu complete.
  - Se schimbă la fiecare versiune nouă de Rust.
- `cyber_std` de azi e deja o bună parte din stratul „sys”.

**C. A acum, B ca sarcină separată.** `kgb-write` (și `zip`) pe calea A, apoi o sarcină nouă de plan pentru B, înainte de PDF.

**Propun C.**

## Pași (pentru C)
1. `zip` + `flate2` copiate în `office/vendor/` (notificările MIT / Apache păstrate, `PATCH.md` cu diferențele).
2. Piesele lipsă din `cyber_std`, fiecare cu un test în `kgb-proba`.
3. `kgb-write` copiat. Testele lui intră în tabela din `kgb-proba` și rulează în scenariul `kgb`, plus un `.docx` scris pe disc și verificat din Linux (`unzip -t` în `after-kgb.sh`).
4. Planul B (`P6-TUF-89`, după planul foilor de calcul `P6-TUF-88`) scris separat, cu proba unui `std` minim pe țintă (un „hello” cu `std::fs`).

## Test
- Scenariul `kgb`: testele `kgb-write` trec în OS, iar documentul `.docx` scris în OS trece `unzip -t` și are `word/document.xml`.
- Regresii: `fs-seek`, `fatwrite`, `shell`.

## Riscuri
- **`flate2` în Rust curat e mai lent decât zlib.** Pentru documente de birou nu contează.
- **`zopfli`** (compresia „deflate” a lui `zip`) e lentă: în OS se folosește doar `flate2`. Arhivele ies puțin mai mari, dar se deschid la fel.

## Surse
- Codul lui Adrian (K.G.B.).
- Cutiile străine `zip`, `flate2`, `quick-xml`, `csv`: MIT / Apache, cu notificări păstrate.
- Ideea variantei B: documentația publică Rust despre ținte noi pentru `std`. Nu e copiat cod.

## Întrebări pentru centru (în `raport.md`)
1. **A, B sau C?** Propun C.
2. **`kgb-docs` / `kgb-pdf` fac PDF cu Typst.** Așteaptă varianta B? Până atunci, OS-ul are doar cititorul PDF propriu (`pdf`, P6-TUF-23: textul paginilor), care nu scrie PDF.
