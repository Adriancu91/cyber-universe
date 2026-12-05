# P6-TUF-67 — Raportul săptămânal al uneltelor: ce există, ce teste trec, ce lipsește (coada #64 a laboratorului TUF)

## Scop
Un singur loc în panou care spune, pentru fiecare rând din `laborator-tuf/COADA-UNELTE.md`: are plan, are cod, pe ce
ramură, e deja în `main`, ce teste QEMU îl acoperă și dacă trec acum. Se reface singur, o dată pe săptămână, noaptea.

## Pași
1. `tools/panou/unelte.py`: citește coada din hub (tabelele `| nr | unealta | din | stare |`), planurile
   `docs/plans/P6-TUF-NN.md` de pe toate ramurile `origin/wip/tuf-*` („coada #N” din titlu; primele 10 după numerele
   știute), ramura proprie a fiecărui plan (dintre ramurile care au cel mai nou commit „P6-TUF-NN: …”, cea cu cele mai
   puține commit-uri după el — ramurile sunt înlănțuite; dacă nu e niciun commit cu numele planului, commit-ul care a
   adăugat planul, și prin îmbinări), dacă vârful e în `main`, scenariile rândului (cele numite în secțiunea „## Test” a
   planului + cele adăugate în `tests/scenarios.txt` de commit-urile planului; „teste-panou” = `test_panou.py`).
2. Cu `--ruleaza`: scenariile fiecărui rând rulate pe vârful ramurii lui, într-un worktree separat
   (`~/.cache/cyber-unelte/lucru`, niciodată în copia de lucru a laboratorului), cel mult 40 min pe rând; fără
   `--ruleaza` rezultatele vechi se păstrează cât timp vârful e același. `--doar 15,56` rulează doar acele rânduri.
3. Stări: `merge` (toate trec), `pica`, `facut, netestat inca`, `plan`, `lipseste`. Ieșirea:
   `~/.local/share/cyber-panou/unelte.json` și un text scurt (`--text`).
4. Panoul: `GET /unelte.json` (doar pe portul paginii, nu pe cel al OS-ului) și fila „Unelte (raport)”: pe scurt,
   filtre pe stare, tabelul cu ✓ / ✗ pe fiecare scenariu.
5. `cyber-unelte.timer` (duminică 03:00, `Persistent=true`) + `cyber-unelte.service` (serviciu de utilizator,
   `Nice=10`), instalate pe TUF.

## Fișiere
`tools/panou/{unelte.py,test_unelte.py,cyber-unelte.service,cyber-unelte.timer,panou.py,test_panou.py,README.md,pagina/index.html}`.

## Test
- `python3 tools/panou/test_unelte.py`: 9 teste (coada, planul → rândul, secțiunea Test, tiparul commit-urilor,
  ieșirea lui `tools/test.sh`, alegerea ramurii pe un depozit git mic cu ramuri înlănțuite, raportul, păstrarea
  rezultatelor cât timp vârful e același).
- `python3 tools/panou/test_panou.py`: + `test_tools_report` (404 înainte de primul raport, apoi JSON-ul; nimic pe
  portul OS-ului).
- Pe TUF: raportul fără rulare pe depozitul real (71 de rânduri, ~8 s), apoi `--ruleaza --doar 15,56`: `calculator`,
  `log` și `teste-panou` rulate în worktree-ul separat, toate trecute; fila văzută în navigator.

## Riscuri
- Un plan care nu spune „coada #N” în titlu nu e găsit (rândul apare „lipseste”); se vede imediat în fila Unelte.
- Rularea completă durează ore (fiecare ramură se construiește); de aceea doar noaptea, cu `Nice=10`.
- Un scenariu numit în plan dar scos mai târziu din `scenarios.txt` nu se rulează (doar numele existente pe vârf).

## Surse
Ideea de „inventar al uneltelor” legat de teste: practică obișnuită de proiect (tabel de stare + rulări nocturne).
Cod scris de la zero.
