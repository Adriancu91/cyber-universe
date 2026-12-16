# P6-TUF-96 — Vederea prezentărilor PowerPoint (`.pptx`) (rândul 7 al laboratorului TUF, pasul 5.3 din `PLAN-OS.md`)

## Scop
Rândul 7 cere „.pptx (vedere)”. Celelalte trei părți (documente, foi, PDF) vin din K.G.B. (P6-TUF-95). K.G.B. nu are nimic pentru prezentări, așa că partea asta e scrisă de la zero, ca program al OS-ului: `/bin/diapozitive`.

Ce face:
- deschide un fișier `.pptx` și îl arată pe tot ecranul, diapozitivă cu diapozitivă;
- din terminal sau de la agent: informațiile despre prezentare, textul ei și o diapozitivă salvată ca poză PNG.

## Cum
- **`user/src/pptx.rs`** citește prezentarea și o desenează.
  - Fișierul `.pptx` e o arhivă ZIP, citită cu `arhiva.rs`. Înăuntru sunt fișiere XML, citite de un cititor mic, scris aici, fără recursie.
  - **Ordinea și mărimea:** se iau din `presentation.xml` și din legăturile lui (`_rels`).
  - **Diapozitiva, aspectul ei și masterul:**
    - fundalul: culoare, degradeu (desenat cu prima culoare) sau poză;
    - formele proprii ale masterului și ale aspectului, de exemplu o bară de jos. Textele lor de umplut („Faceți clic…”) nu apar;
    - câmpurile diapozitivei își iau locul și stilul de la aspect și de la master;
    - `showMasterSp="0"` ascunde formele masterului.
  - **Textul:**
    - paragrafe cu nivel, aliniere și bulină sau număr;
    - bucăți de text cu mărime, îngroșat, înclinat, subliniat, tăiat și culoare;
    - stilurile se moștenesc pe lanțul: textul formei → aspect → master (`titleStyle`, `bodyStyle`, `otherStyle`) → prezentare;
    - „micșorează textul” (`normAutofit fontScale`), așezarea sus / la mijloc / jos și marginile.
  - **Formele:**
    - dreptunghi, dreptunghi rotunjit, elipsă, triunghi și linie (cu oglindire); celelalte se desenează ca dreptunghi;
    - umplerea și conturul, proprii sau din stilul formei;
    - grupurile, cu coordonatele lor interioare;
    - pozele PNG, JPEG și BMP, cu decodoarele existente;
    - tabelele, cu aspectul stilului implicit: capul închis la culoare cu text alb îngroșat și rândurile în benzi;
    - graficele și SmartArt apar ca un chenar cu numele lor.
  - **Culorile:** RGB și culorile temei, prin harta masterului (`clrMap` / `clrMapOvr`), plus `lumMod`, `lumOff`, `tint` și `shade`.
  - **Literele** sunt cele ale sistemului (5 × 10), mărite la orice mărime. Bulinele (•, ▪, ◦…) se desenează separat, pentru că fontul nu le are.
- **`user/src/bin/diapozitive.rs`:**
  - prezentarea pe tot ecranul. Tastele:
    - săgeți, Spațiu, Enter sau clic = diapozitiva următoare;
    - săgeata stânga sau Backspace = cea de dinainte;
    - Home / End = prima / ultima;
    - `o` = notițele vorbitorului;
    - Esc = ieșire.
  - Diapozitivele ascunse se sar, ca în programele de prezentări.
  - Comenzile `info`, `text [n]` și `poza <n> <iesire.png> [lățime]`. `poza` nu scrie niciodată peste un fișier care există.
- `opener.rs`: un fișier `.pptx` din Fișiere se deschide cu `diapozitive`.

## Fișiere
- `user/src/pptx.rs`, `user/src/bin/diapozitive.rs`, `user/src/opener.rs`
- `boot/initrd/ajutor/diapozitive.txt`
- `kernel/Cargo.toml` (`test-diapozitive`), `kernel/src/main.rs` (`test_slides_pptx`), `tests/scenarios.txt`
- `tools/pptx-proba.py`, care scrie `tests/disk/diapozitive/prezentari/proba.pptx`
- `tools/after-diapozitive.sh`
- `tests/screens/diapozitive.png`
- `user/README.md`

## Test
- **Fișierul de probă** e scris pe calculator, nu de programul care îl citește (`tools/pptx-proba.py`). XML-ul e scris de mână, după ECMA-376. Are 5 diapozitive:
  - un titlu pe fundalul propriu al aspectului, fără bara masterului;
  - o listă pe două niveluri, cu stiluri de text și numerotare;
  - forme, un grup, o poză PNG și una JPEG;
  - un tabel, cu notițe;
  - o diapozitivă ascunsă.
- **Scenariul QEMU `diapozitive`:**
  - `info` și `text`: titlurile, numărul de forme, poze și tabele, lista, tabelul, notițele, diapozitiva ascunsă;
  - o diapozitivă care nu există e refuzată;
  - cele 5 diapozitive sunt desenate în PNG, iar `poza` refuză să scrie peste un fișier existent;
  - prezentarea pe ecran: pe tot ecranul, a 3-a diapozitivă fotografiată, notițele, End (sare peste cea ascunsă), Home, Esc.
- **`tools/after-diapozitive.sh`:**
  - `fsck.fat` trece curat;
  - pozele scrise în OS, citite din Linux, au 1280 × 720 și culorile așteptate în 23 de puncte: fundalurile, bara masterului doar unde trebuie, forma roșie și conturul ei, elipsa (culoarea temei la 75 %), forma cu stil, grupul mărit de două ori, cele patru sferturi ale pozei PNG, linia, capul și benzile tabelului;
  - poza JPEG e prezentă, iar titlul e desenat.
- **Pe Linux:** același `pptx.rs`, compilat pentru calculator, a citit 400 de variante stricate ale fișierului (tăiate, cu octeți schimbați, cu bucăți scoase). Toate au fost citite sau refuzate, fără nicio cădere.

## Riscuri și limite
- **Literele:** fontul sistemului nu seamănă cu fonturile prezentării. Textul lung poate ocupa mai mult sau mai puțin loc decât în PowerPoint.
- **Ce nu se desenează:** rotirea, umbrele, efectele 3-D, animațiile, tranzițiile, graficele (apar doar ca chenar), SmartArt, sunetul și filmele.
- **Aproximări:**
  - degradeurile se desenează cu prima lor culoare;
  - doar tabelele cu stilul implicit au culori automate.
- **Lipsesc fișiere reale.** Pe acest calculator nu există niciun `.pptx` făcut de PowerPoint sau LibreOffice. Cititorul e probat pe fișierul nostru și pe variantele lui stricate. Un fișier adevărat al lui Adrian e următoarea probă bună.

## Surse
- **Formatul:** specificația publică ECMA-376, ediția a 5-a.
  - Partea 1: PresentationML, DrawingML și relațiile OPC.
  - Partea 2: pachetul ZIP.
- **Ideea de prezentare pe tot ecranul:** programele de prezentări obișnuite.
- **Nimic copiat:** fără cod din LibreOffice, Apache POI, python-pptx sau alte programe. Codul e scris de noi.

## Stare
- 16 dec 2026 (Laboratorul TUF), ramura `wip/tuf-diapozitive`: gata. QEMU `diapozitive` TRECUT (29 de verificări + `after-diapozitive`: 23 de puncte de culoare), regresiile `prezentare`, `cauta` și `boot` trec. Verificarea din Linux a fost probată și invers: cu o poză greșită pică. Neprobat: un fișier `.pptx` făcut de PowerPoint sau LibreOffice (pe TUF nu există niciunul).
