# P6-TUF-88 — Foi de calcul: `kgb-sheets` în OS (coada #88 a Laboratorului TUF, lotul „office în OS”) — PLAN

## Scop
Modulul de foi de calcul al lui Adrian din `Adriancu91/K.G.B` (`modules/kgb-sheets`, commit `90c42f0`) să ruleze în OS. Ce face:
- deschide `.xlsx` / `.xlsm` / `.xls` / `.xlsb` / `.ods` / `.csv`;
- editează și salvează `.xlsx`;
- recalculează formulele;
- are modele gata făcute;
- exportă CSV „românesc” (`;`, virgulă zecimală, Windows-1250 pentru Ş / Ţ cu sedilă).

Fiecare salvare e o versiune nouă în depozitul K.G.B., iar originalul nu se schimbă. Înainte de salvare arată ce se pierde (grafice, imagini).

K.G.B. nu se modifică. Copia merge în `office/kgb/modules/kgb-sheets`, cu `PATCH.md`.

În OS există deja `tabele` (P6-TUF-52): afișează CSV, sortează, filtrează. Nu are formule și nu citește `.xlsx`. `kgb-sheets` vine peste el ca „motor”. Fereastra `tabele` poate primi mai târziu formule și `.xlsx` prin el.

## Cât e de mare (numărat pe 5 dec)
- Cod Adrian: 2 733 de rânduri, plus 1 185 de rânduri de teste (4 fișiere).
- Din ele, `src/bin/ironcalc-probe.rs` e doar o probă pe Windows și rămâne afară.
- **133 de cutii străine** cu tot ce trag după ele, prin cinci biblioteci:

| Bibliotecă | La ce folosește | Ce trage greu |
|---|---|---|
| `calamine` 0.38 | citire XLSX / XLS / XLSB / ODS | `cfb` (fișiere `.xls` vechi), `codepage`, `quick-xml`, `zip` |
| `umya-spreadsheet` 4.0.0-beta.1 | editare și salvare XLSX | `fancy-regex`, `regex`, `chrono`, `html5gum`, `aes` / `cbc` / `sha2` (fișiere cu parolă), `imagesize` |
| `ironcalc` 0.9 | recalcularea formulelor | `chrono-tz`, `bitcode`, `statrs`, `regex`, `rand`, `jiff` |
| `rust_xlsxwriter` 0.102 | modelele (scriere XLSX) | `zip`, `zopfli` |
| `csv` + `encoding_rs` | CSV și paginile de cod vechi | nimic greu; `csv` se construiește deja pentru OS (proba #87) |

Cele mai multe sunt cod Rust curat, fără sistem de operare dedesubt.

Ce cer de la `std`:
- `zip` (piesele de la #87);
- ceas și fus orar (`chrono-tz` are tabelele în el, `iana-time-zone` citește fusul din sistem: în OS răspunde „Europe/Bucharest”);
- numere aleatoare (`rand` → `getrandom`, deja legat de `SYS_RANDOM`);
- `thread_local` (`tracing-subscriber`, care oricum rămâne afară, ca la #85).

## Variantele
Aceeași alegere ca la #87 (`P6-TUF-87.md`).

**A. Cutiile străine copiate și adaptate cu `cyber_std`.** Pe pași, fiecare cu testele lui în QEMU:
1. CSV + `encoding_rs`: importul și exportul CSV românesc. Mic, merge sigur.
2. `calamine`: citirea tuturor formatelor (după `zip` de la #87).
3. `ironcalc`: formulele.
4. `umya-spreadsheet` + `rust_xlsxwriter`: salvarea și modelele.

La pașii 3–4 sunt peste 100 de cutii de copiat și de ținut la zi.

**B. Un `std` adevărat pentru OS** (planul separat propus la #87). Cele 133 de cutii se construiesc neschimbate. Modulul se copiază la fel ca `calc` / `notes`.

**Propun:**
- pasul 1 din A (CSV) imediat după `kgb-write` de la #87;
- restul după răspunsul la întrebarea #87 (A / B / C).

Dacă B e aprobat, pașii 2–4 trec pe B și nu se mai copiază nimic.

## Pași (după alegere)
1. Copierea `modules/kgb-sheets` în `office/kgb/modules/`, fără `ironcalc-probe`.
2. CSV: `import` / `export_csv` din OS, cu testele din `import_export.rs` care țin de CSV în tabela `kgb-proba`.
3. `calamine` → `import` / `info` / `cells` pentru `.xlsx` / `.ods` / `.xls`. Testele din `sheets.rs` + `window_books.rs`.
4. `ironcalc` → recalcularea la `save`.
5. `umya` + `rust_xlsxwriter` → `save` / `templates` / `use_template` / `convert`. Testele din `templates.rs`.
6. Legătura cu `tabele`: deschide și `.xlsx` (doar citire) prin modul. Este o sarcină separată, cu fereastra ei.

## Test
- Scenariul `kgb` crește cu testele `kgb-sheets` rulate în OS, cu numele lor în textele așteptate.
- `after-kgb.sh`: un `.xlsx` salvat în OS trece `unzip -t` și se deschide în Linux cu `python3 -c 'import zipfile…'` (fără biblioteci noi).
- Un CSV exportat „ro” are `;` și virgulă zecimală.

## Riscuri
- **`umya-spreadsheet` e versiune beta** (fixată `=4.0.0-beta.1` în K.G.B.). La o versiune nouă, copia se reface.
- **Mărimea programului.** `ironcalc` + `umya` adaugă câțiva MB la `kgb-proba` / modul. Încape, iar imaginea are acum 37 MB.
- **Fusul orar.** Formulele cu dată (`TODAY`, `NOW`) cer ora locală. OS-ul citește ceasul calculatorului; fusul se ia din setări, iar dacă lipsește se folosește ora României și se notează.
- **Fișierele cu parolă sunt refuzate** de verificarea modulului (`book::guard`), ca pe Windows. Criptarea din `umya` nu se folosește.

## Surse
- Codul lui Adrian (K.G.B.).
- Bibliotecile străine sunt MIT / Apache (`calamine`, `umya-spreadsheet`, `ironcalc`, `rust_xlsxwriter`, `csv`, `encoding_rs`), cu notificările păstrate în `LICENSES.md`. Nimic GPL.
- Formatul XLSX: standardul public ECMA-376.

## Întrebări pentru centru (în `raport.md`)
1. Pasul CSV întâi (mic, sigur), iar restul legat de alegerea A / B / C de la #87?
2. Când merge, `tabele` din OS să folosească motorul `kgb-sheets` (formule, `.xlsx`)? Ar fi o sarcină nouă, cu fereastra ei.
