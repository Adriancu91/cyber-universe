# P6-TUF-10 — Files mai comod: adresă, sortare, previzualizare, deschidere după tip

> Coada laboratorului TUF, unealta #8 (`laborator-tuf/COADA-UNELTE.md`, ideile #17 și #20 din `idei-ubuntu.md`).
> Ramura `wip/tuf-files2`, pornită din `wip/tuf-cos` (același fișier, `files.rs`; așa se unesc fără conflict).

## Scop
- **Bara de adresă:** `l` sau clic pe calea de sus → scrii o adresă (pornește cu dosarul de acum), Enter. Un dosar se
  deschide; un fișier îți deschide dosarul lui, cu fișierul ales. O adresă fără `/` la început e față de dosarul curent.
- **Sortare:** `z` trece prin nume → mărime (cele mai mari primele) → tip (extensia). Dosarele rămân primele; sortarea
  de acum se vede sus, în dreapta.
- **Previzualizare:** în dreapta, ce e intrarea aleasă: dosar (câte intrări are), program, fișier binar sau text. La text
  se văd primele rânduri.
- **Deschidere după tip:** programele pornesc, textul merge în editor, iar un fișier binar nu mai e trimis în editor
  (îl arăta stricat); spune „fișier binar, niciun program pentru el încă”.
- Fereastra are 1080 de pixeli lățime. Pe un ecran mai îngust are 800 (fără previzualizare), ca până acum.

## Ce NU e în acest pas
**File (tab-uri)** în Files. Le-am lăsat pentru un pas separat: schimbă tot modelul ferestrei (mai multe dosare deschise),
iar bara de adresă + sortarea acoperă deja mare parte din nevoie.

## Fișiere
`user/src/bin/files.rs`, testul în `kernel/src/main.rs` + `kernel/Cargo.toml`, `tests/scenarios.txt`,
`tests/screens/files2.png` (nou), `files-usb.png` / `sysapps.png` (fereastra mai lată), `user/README.md`.

## Test
Scenariul QEMU `files2` pe discul de test:
- cele trei sortări, cu ordinea exactă a numelor;
- clic pe cale, apoi `/docs/mare.bin` + Enter → dosarul `docs` cu `mare.bin` ales;
- Enter pe `mare.bin` → „fișier binar, nu îl deschid în editor”;
- `j` → previzualizarea lui `mare.fnv` (captura).
Trec și `files-usb`, `sysapps` și `editor` (Files deschide un text în editor).

## Riscuri
- Tipul se ghicește din primii octeți (ELF, UTF-8 fără octeți 0); un text în altă codare apare „binar”.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Comportamentul observat al File Explorer (Windows: bara de adresă, sortare, panoul de previzualizare) și Nautilus
(Ubuntu); ideile #17 și #20 din `laborator-tuf/idei-ubuntu.md`.
