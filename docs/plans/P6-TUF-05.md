# P6-TUF-05 — Vizualizatorul de jurnale (`/bin/jurnale`)

> Coada laboratorului TUF, unealta #3 (`laborator-tuf/COADA-UNELTE.md`, ideea #8 din `idei-ubuntu.md`). Ramura
> `wip/tuf-jurnale`; sesiunea OS verifică și unește.

## Scop
Un program cu fereastră care arată jurnalele fără shell:
- **jurnalul sistemului** (aceleași rânduri ca `log` din shell), cu ora ceasului în loc de secundele de la pornire;
- **rapoartele de pe discuri** (`/usb/raport`, `/disk/raport`): rapoartele de test, jurnalele plăcii `gpu-jurnal-NNN`
  care rămân după o panică sau o blocare.
Filtre: pe nivel (toate / avertismente și erori / doar erori), pe modul (net, gpu, usb...) și căutare după un cuvânt.

## Pași
1. Nucleul: `sysinfo` tip 3 dă programelor jurnalul (cele mai noi rânduri întregi care încap în buffer). Doar citire.
2. `cyber_user::kernel_log(buf)` în bibliotecă.
3. `/bin/jurnale`:
   - butoanele Sistem (`1`), Rapoarte (`2`), Nivel (`l`), Modul (`m`), Cauta (`/`), Reia (`f`); cel activ e auriu;
   - erorile sunt roșii, avertismentele portocalii;
   - derulare j / k / săgeți, J / K pe pagină, Home / End, stânga / dreapta pentru rândurile lungi;
   - rapoartele, cele mai noi primele; clic sau Enter deschide, Backspace înapoi;
   - fișierele mari: se păstrează partea de la sfârșit (acolo e ce contează după o blocare);
   - un argument `rapoarte` pornește direct în lista de rapoarte.

## Fișiere
`kernel/src/syscall/mod.rs`, `kernel/src/syscall/README.md`, `user/src/lib.rs`, `user/src/bin/jurnale.rs` (nou),
`kernel/src/main.rs` + `kernel/Cargo.toml` (testul), `tests/scenarios.txt`, `tests/disk/jurnale/raport/test-tot-proba.txt`,
`tests/screens/jurnale.png`, `user/README.md`.

## Test
Scenariul QEMU `jurnale` (taste simulate, disc de test cu un raport inventat):
- jurnalul sistemului se citește; căutarea „zumzet” găsește exact avertismentul scris de test;
- nivelurile schimbă numărul de rânduri;
- lista de rapoarte are fișierul; deschis, are 4 rânduri; nivelul „avertismente și erori” lasă 2, „doar erori” lasă 1;
- captura `tests/screens/jurnale.png`.

## Riscuri
- **Orice program poate citi jurnalul nucleului** (cu promisiunea `stdio`, ca restul lui `sysinfo`). Jurnalul nu are
  secrete (cheile și tokenurile nu se scriu niciodată în el) și se vede oricum pe ecran și pe portul serial. Dacă centrul
  vrea, se poate lega de un drept separat.
- **Nivelul rândurilor din rapoarte e ghicit** după cuvinte (ERR, EROARE, PICAT, ESUAT, PANIC / WARN, AVERTISMENT).
- Jurnalul de panică al nucleului (mesajul de panică) nu se scrie pe disc (`shell/raport.rs` explică de ce); se văd doar
  jurnalele plăcii scrise pe loc. Unealta #9 (raport la cădere) poate adăuga unul.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Comportamentul observat al „Event Viewer” din Windows și al „Logs” din Ubuntu (filtre pe nivel și sursă, căutare);
ideea #8 din `laborator-tuf/idei-ubuntu.md`. Formatul rândurilor e cel al jurnalului nostru (`kernel/src/log.rs`).
