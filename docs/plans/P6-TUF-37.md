# P6-TUF-37 — fila Jurnale din panou: căutare, filtre, descărcare (coada #35)

## Scop
Fila Jurnale arăta doar ultimele 20 de rânduri din ultima stare a OS-ului. Acum: tot istoricul, căutare, filtre după
nivel și modul, jurnalul butoanelor și descărcare ca fișier text.

## Pași
1. `OsLog` în `tools/panou/panou.py`: păstrează rândurile noi din fiecare stare (sare suprapunerea cu cele păstrate),
   5000 în memorie și în `jurnal-os.txt` (tăiat peste 2 MiB).
2. `log_view` (filtre) și `command_entries` (jurnalul butoanelor).
3. `GET /jurnal.json` și `GET /jurnal.txt` (attachment), ambele cu adresele ascunse.
4. Pagina: cardul „Caută în jurnale” construit o singură dată (filtrele nu se pierd la fiecare stare nouă), lista
   reîncărcată la fiecare stare cât timp fila e deschisă.

## Fișiere
`tools/panou/panou.py`, `tools/panou/pagina/index.html`, `tools/panou/test_panou.py`, `tools/panou/README.md`.

## Test
`python3 tools/panou/test_panou.py` — clasa `Journals`: suprapunerea (fiecare rând o dată, istoric păstrat la
repornire), filtrele, cele două adrese, filtru greșit = 400. Verificat și în browser pe panoul de pe TUF.

## Riscuri
Un rând identic repetat legitim la granița dintre două stări poate fi socotit suprapunere (pierdere de cel mult câteva
rânduri identice, fără importanță). După o repornire a OS-ului rândurile încep din nou și se adaugă toate.

## Surse
Idee comună a vizualizatoarelor de jurnale (filtru după nivel, căutare, descărcare); cod scris de la zero.
