# P6-TUF-66 — Panoul: workstation-ul separat de OS-ul din QEMU de pe TUF (cererea centrului, 5 dec 18:53)

## Scop
Adrian a crezut că workstation-ul e în același timp în Windows și în OS: banda „OS PORNIT” și cartonașul „OS-ul, direct”
arătau de fapt OS-ul din QEMU de pe TUF. Panoul trebuie să spună mereu despre ce calculator e fiecare lucru.

## Pași
1. Banda de sus = doar workstation-ul: „WINDOWS · LIBER”, „WINDOWS · KRONOS”, „TEST OS PE PLACĂ”, „OS PORNIT PE
   WORKSTATION”, deduse din hub (rândurile centrului, rapoartele `ciclu-auto`, `live/kronos.json` de pe ramura
   `kronos/live` dacă e proaspăt de cel mult 5 min) și din OS-ul workstation-ului (agentul de bord, canalul viu, starea
   directă din rețeaua de acasă). Deasupra titlului scrie „WORKSTATION”.
2. Stările care vin de la 127.0.0.1 (OS-ul din QEMU de pe TUF) intră în sursa lor, `os_qemu`, cu un cartonaș mov separat
   „TUF · OS de test în QEMU (nu e workstation-ul)” și un cartonaș de jurnal la fel; nu schimbă banda, pastila sau
   anunțurile despre workstation.
3. Pastila de sus: „Workstation: …”; când banda spune Windows, e neutră („în Windows · OS-ul nu rulează acolo acum”),
   nu roșie.
4. Fiecare cartonaș spune în titlu calculatorul („Workstation · …”, „TUF · …”, „Hub · …”); raportul de sănătate spune
   cine l-a trimis. Fila Kronos arată `live/kronos.json` când există.

## Fișiere
`tools/panou/{panou.py,test_panou.py,README.md,pagina/index.html}`.

## Test
`python3 -m unittest` în `tools/panou`: 79 de teste (2 noi: `live/kronos.json` proaspăt / vechi / LIBER; o stare din
QEMU nu face banda și nu înverzește pastila, una din rețeaua de acasă da). Copia vie de pe TUF repornită și văzută în
navigator: banda „WINDOWS · LIBER”, cartonașul mov al OS-ului din QEMU.

## Riscuri
- Forma lui `live/kronos.json` e cea anunțată de centru (S162); un câmp lipsă doar nu se arată.

## Surse
Cererea centrului din `laborator-tuf/SARCINA-03-panou-complet.md` (5 dec 18:53). Cod scris de la zero.
