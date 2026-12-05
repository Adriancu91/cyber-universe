# P6-TUF-83 — Telefon ↔ OS prin panou (coada #82 a Laboratorului TUF = A1)

## Scop
Trimiți o poză sau un fișier de pe telefon în OS, și invers, fără cablu. Totul trece prin panoul de pe TUF și prin
sincronizarea care există deja (P6-TUF-35). Nu se adaugă niciun canal nou spre OS.

## Pași
1. **Panoul** (`tools/panou/telefon.py`, ramura `wip/tuf-panou-telefon`):
   - cardul „Telefon ↔ OS” în fila Sincronizare;
   - telefonul trimite → `~/CyberSync/primite/` (și numai acolo);
   - cel mult 25 MB pe fișier și 500 MB în tot dosarul;
   - numele e curățat; un nume care există deja primește „ (2)”, deci nimic nu se suprascrie;
   - fișierul e scris întâi întreg, sub un nume ascuns, și nu primește niciodată drept de executare;
   - fiecare fișier primit intră în notificări.
2. **Drumul spre OS:** sincronizarea, care e criptată și e pornită mereu de OS, îl duce în `/usb/sincron/primite/`. OS-ul doar păstrează fișierele; **nu rulează și nu deschide nimic singur**.
3. **Invers:** ce pui în OS în `/usb/sincron/trimise/` (din Fișiere sau cu `cp`) ajunge în `~/CyberSync/trimise/`. Telefonul îl ia din panou, mereu ca descărcare.

## Fișiere
- Panou: `tools/panou/telefon.py`, `panou.py` (rutele `POST /panou/telefon/trimite`, `GET /telefon/fisier/<nume>`), `pagina/index.html`, `test_telefon.py`, `README.md`.
- OS: `boot/initrd/ajutor/telefon.txt` și acest plan.

## Test
- `test_telefon.py`, 6 teste: numele, limitele, fără suprascriere, fără drept de executare, antetul cerut, ruta absentă pe ascultătorul OS-ului, descărcarea `attachment`, refuzul fără sincronizare.
- Toate cele 100 de teste ale panoului trec.
- Încercat în pagină, pe un ecran de telefon, cu un server local: trimiterea și lista merg.
- Drumul panou → OS e cel al sincronizării, deja testat în QEMU (`sinc`, inclusiv subdosare).

## Riscuri
- **Un fișier rău de pe telefon.** Rămâne doar un fișier în `primite/`: nu se rulează, nu are drept de executare, iar numele care arată a program sunt marcate.
- **Sincronizarea oprită** (lipsește `sinc.cheie` pe TUF): trimiterea e refuzată cu mesaj clar. Nu rămân fișiere „uitate” pe TUF.

## Surse (doar idei)
Butoanele „trimite pe dispozitiv” ale aplicațiilor de partajat fișiere. Fără cod copiat.
