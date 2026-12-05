# P6-TUF-20 — Editorul de text mai bun (coada #18 a Laboratorului TUF)

## Scop
Editorul de text primește ce cere coada #18: numere de rând, căutare și înlocuire, mai multe fișiere deschise (tab-uri)
și culori pentru Rust și Markdown. Rămâne compatibil cu ce îl folosea deja: `editor <fisier>`, deschiderea din Files,
Ctrl+S / Ctrl+Q și mesajele `editor: deschis …` / `editor: salvat …`.

## Pași
1. `user/src/bin/editor.rs` rescris pe rânduri (`Vec<Vec<char>>`), cu fișiere de până la 1 MiB (înainte: 64 KiB),
   memoria mare prin `heap_mare!`.
2. Tab-uri: până la 5 fișiere; `editor a b c` le deschide pe toate; Ctrl+O deschide (cu dosarul fișierului curent
   scris deja), Ctrl+N fișier nou (Ctrl+S cere numele), Ctrl+T tab-ul următor sau clic pe el, Ctrl+W închide
   (de două ori dacă e nesalvat), Ctrl+Q iese (de două ori dacă ceva e nesalvat).
3. Numerele de rând în stânga, rândul curent evidențiat.
4. Ctrl+F caută (Enter = următorul, se reia de sus; toate potrivirile se colorează, cea curentă mai tare), Ctrl+H
   înlocuiește (Enter = următoarea, Ctrl+A = toate), Ctrl+G merge la un rând. Ultima căutare rămâne scrisă, iar prima
   tastă o înlocuiește.
5. Culori: Rust (cuvinte cheie, tipuri cu majusculă, șiruri, caractere, numere, macro-uri, comentarii `//` și `/* */`
   pe mai multe rânduri) și Markdown (titluri, liste, `cod`, blocuri ```, **îngroșat**, legături, citate).
6. Salvarea scrie întâi `<fisier>.nou` și abia apoi îl pune în locul celui vechi.

## Fișiere
`user/src/bin/editor.rs`, `kernel/src/main.rs` (test), `kernel/Cargo.toml`, `tests/scenarios.txt`,
`tests/disk/editor2/cod/` (a.rs, b.md), `tests/screens/editor2.png`, `user/README.md`.

## Test
Scenariul nou `editor2`: două fișiere în tab-uri, înlocuire în tot fișierul (3 locuri), salt la rândul 2 și text
adăugat, salvare; căutarea „Punct” cu potrivirile colorate (captura); tab-ul următor, salt la sfârșit, salvare;
Ctrl+O un fișier nou, salvare, Ctrl+W; Ctrl+N, Ctrl+S cu nume. Conținutul fiecărui fișier e verificat exact.
Scenariul vechi `editor` (taste reale prin QEMU, deschidere din Files) trece neschimbat.

## Riscuri
- Fără „anulează” (Ctrl+Z) deocamdată; salvarea prin `.nou` protejează doar fișierul de pe disc.
- Culorile sunt reguli simple (nu un analizor Rust complet): un `'` de durată de viață lângă un caracter poate păcăli
  rar colorarea, nu textul.

## Surse
Doar idei: editoarele cu tab-uri ale sistemelor desktop (un fișier pe tab, coloana cu numere de rând, bara de căutare
de jos) și regulile obișnuite de colorare pentru Rust și Markdown. Codul e scris de la zero.
