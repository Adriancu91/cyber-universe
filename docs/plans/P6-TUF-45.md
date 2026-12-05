# P6-TUF-45 — Editorul: deschidere / salvare pe stick și pe disc, cu coș la suprascriere (coada #43)

## Scop
Editorul să găsească fișierele fără să tastezi toată calea și să nu piardă niciodată un fișier peste care salvezi.

## Pași
1. Ctrl+O și „Salvează ca” arată lista dosarului (dosare întâi, apoi fișiere; `..` urcă; `.cos` ascuns).
2. Butoanele Stick / Disc (sau Tab) schimbă locul; un stick lipsă scrie „(nu e pus / nu exista)”.
3. Sus/Jos sau clic aleg rândul; la Deschide, începutul numelui scris alege primul rând potrivit; Enter intră în dosar.
4. Un `/` tastat primul înlocuiește calea (se poate scrie toată calea, ca înainte).
5. Salvarea peste un fișier existent: varianta de dinainte merge în `<loc>/.cos/editor/<dată-oră>/<cale>` — o dată
   pentru fiecare fișier deschis (salvările următoare nu umplu coșul); nume ocupat → `.2`, `.3`.
   Dacă mutarea în coș nu merge, fișierul nu se înlocuiește.
6. „Salvează ca” peste ALT fișier existent: cere Enter a doua oară; vechiul lui conținut merge tot în coș.

## Fișiere
`user/src/bin/editor.rs`, `boot/initrd/ajutor/editor.txt`, `kernel/src/main.rs` (`test_editor_files`),
`kernel/Cargo.toml` (`test-editor-fisiere`), `tests/scenarios.txt`, `tests/screens/editor-fisiere.png`.

## Test
Scenariul `editor-fisiere` (disc de test cu scriere): două salvări peste a.txt → o singură variantă în coș, cea veche;
Ctrl+O, Tab, Tab, „documente/scr” + Enter, „c” + Enter deschide scrisori/c.txt; tab nou, Salvează ca: lista (captura),
`..`, „b.txt” → cere confirmare, b.txt neatins; Enter → salvat, b vechi în coș. `editor` și `editor2` trec neschimbate.

## Riscuri
Coșul crește la fiecare fișier editat (o variantă pe deschidere); golirea lui rămâne în Fișiere / Confidențialitate.

## Surse
Idei doar: dialogurile de deschidere ale sistemelor desktop (locuri în stânga sus, lista dosarului, „înlocuiești?”).
