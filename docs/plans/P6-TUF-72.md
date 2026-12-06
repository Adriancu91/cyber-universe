# P6-TUF-72 — `kronos intreaba "<întrebare>"` în terminal (coada #71 a laboratorului TUF)

## Scop
O întrebare rapidă pentru Kronos din terminal, pe procesor (fără placa video), cu forma cerută de centru.

## Pași
1. `kronos intreaba "<întrebare>"` = `kronos --intreaba <întrebare>` (P6-61): prompt-ul are ultimele schimburi din istoric
   (`/usb/kronos/conversatie.txt`, același cu fereastra Kronos și `--conversatie`), răspunsul se oprește la capătul
   primului rând, schimbul se adaugă în istoric. Opțiunile (`--model`, `--n`, `--istoric`) merg înainte sau după.
2. Pagina de ajutor `kronos` o arată (și cuvântul „intreaba” la căutare); `docs/MANUAL.md` refăcut.

## Fișiere
`user/src/bin/kronos.rs`, `kernel/src/tests/kgr.rs`, `boot/initrd/ajutor/kronos.txt`, `docs/MANUAL.md`,
`tests/scenarios.txt` (`kronos-kgr-1` cu `-cpu qemu64`, ca pe `main`).

## Test
`tools/test.sh kronos-kgr-1`: a doua întrebare a testului e pusă în forma nouă, cu ghilimele
(`kronos intreaba "Si acum?"`), și istoricul are „Intrebare: Si acum?” — trece (70 de verificări).

## Riscuri
Niciunul nou: e doar altă scriere a aceleiași opțiuni. Modelul doar continuă text (nu e antrenat pentru conversație);
programul o spune la fiecare întrebare.

## Surse
Cod propriu.
