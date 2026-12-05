# P6-TUF-21 — Terminal cu tab-uri și istoric căutabil (coada #19 a Laboratorului TUF)

## Scop
Mai multe shell-uri într-o singură fereastră de terminal, câte unul pe tab, și comenzile de dinainte la îndemână:
săgeata în sus le aduce înapoi, iar Ctrl+R le caută după un cuvânt. Istoricul rămâne și după repornire.

## Pași
1. `user/src/bin/terminal.rs` rescris (cu memorie dinamică): fiecare tab are terminalul lui (`term::open`, deci
   shell-ul lui), cu 2000 de rânduri păstrate în urmă. Ctrl+T tab nou (cel mult 6, sau clic pe „+”), Ctrl+W închide
   tab-ul (shell-ul primește `exit`), Ctrl+J / Ctrl+K tab-ul din stânga / dreapta (sau clic), Ctrl+U / Ctrl+D derulează,
   Ctrl+L golește ecranul tab-ului. Tab-ul poartă numele ultimei comenzi.
2. Istoricul, comun tuturor tab-urilor: fereastra ține minte rândul scris de la ultimul Enter. Sus / Jos înlocuiesc
   rândul cu o comandă de dinainte (prin Backspace-uri trimise shell-ului, care nu trebuie schimbat). Ctrl+R caută:
   cea mai nouă comandă care conține textul, Ctrl+R din nou = una mai veche, Enter = o rulează, Tab = doar o pune pe
   rând, Esc = renunță.
3. Istoricul se scrie în `config/istoric-terminal.txt` pe stick (sau pe /disk): ultimele 500 de comenzi, fără dubluri
   una după alta, întâi în `.nou` și apoi pe loc.
4. Compatibil: `terminal <comanda>` (Setările pornesc `terminal run actualizeaza`), `exit`, rândurile `terminal: …` pe
   portul serial pentru primul tab; celelalte tab-uri scriu `terminal#N: …`.

## Fișiere
`user/src/bin/terminal.rs`, `kernel/src/main.rs` (test), `kernel/Cargo.toml`, `tests/scenarios.txt`,
`tests/disk/terminal2/config/istoric-terminal.txt`, `tests/screens/terminal2.png`, `user/README.md`.

## Test
Scenariul nou `terminal2`: pe disc e un istoric „de ieri” (`ls /disk/config`, `uptime`). `mem` în primul tab; Ctrl+T;
Ctrl+R „conf” + Enter rulează `ls /disk/config` în al doilea tab; Sus Sus + Enter rulează `mem` (scris în primul tab);
Ctrl+J înapoi, `uptime`; Ctrl+R „me” (captura cu căutarea); Ctrl+K, Ctrl+W închide tab-ul 2; `exit` închide fereastra;
toate shell-urile s-au oprit; fișierul de istoric e exact cel așteptat. Scenariul vechi `terminal` (taste reale prin
QEMU) trece neschimbat.

## Riscuri
- Fereastra nu știe când un program din terminal citește el însuși un rând: și acel rând intră în istoric.
- Ctrl+W pe un tab în care rulează un program scrie `exit` programului; tab-ul se închide abia când shell-ul îl primește.

## Surse
Doar idei: ferestrele de terminal cu tab-uri ale sistemelor desktop și căutarea înapoi în istoric a shell-urilor
obișnuite (Ctrl+R). Codul e scris de la zero.
