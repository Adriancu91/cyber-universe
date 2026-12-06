# P6-TUF-70 — Panoul: fila „Aplicații” cu starea reală a fiecărei unelte (coada #70 a laboratorului TUF)

## Scop
În fila „Aplicații” a panoului, lângă fiecare unealtă, starea adevărată, nu cea scrisă de mână în catalog:
codul unit în `main` sau doar pe ramura lui, testele QEMU (din raportul săptămânal #64) și hardware-ul adevărat
(rândurile `test-unelte` ale unui test de placă, #68).

## Pași
1. `unelte.py`: fiecare rând primește `programe`, adică programele OS-ului (`user/src/bin/<nume>.rs`) adăugate de
   commit-urile planului lui. Pentru un rând care doar a îmbunătățit programe existente, sunt cele schimbate, dacă
   sunt cel mult 3.
2. `panou.py`: `parse_cycle` citește rândurile `unelte: <nume>: OK|PICA …` din rapoartele `ciclu-auto`. Panoul
   ține cele mai noi rânduri de acest fel dintre ultimele 3 rapoarte ale unui test de placă (`unelte_hw` în sursa
   `rezultate`).
3. Pagina: fiecare intrare din catalog e legată de rândul ei din coadă, după numele programului sau după
   „coada #N” din textul ei. Are trei pastile:
   - „în main” / „doar pe ramură” (cu numele ramurii la trecerea mouse-ului);
   - „QEMU: trec / pică / netestat” (cu rezultatele pe scenarii);
   - „hardware: pornește / pică / încă nu”.
   Uneltele din coadă care nu sunt încă în catalog apar la sfârșit, în „Alte unelte din coada laboratorului”.
   Fila se redesenează când vine raportul uneltelor sau când se schimbă rândurile de hardware.

## Fișiere
`tools/panou/{unelte.py,panou.py,pagina/index.html,test_panou.py,test_unelte.py,README.md}`.

## Test
- `test_panou.py`: `test_cycle_hardware_tools` citește rândurile `unelte:` (OK / PICA și textul lor); un raport
  fără astfel de rânduri dă `{}`.
- `test_unelte.py`: programul adăugat de commit-urile planului (`calculator`).
- Copia vie de pe TUF, văzută în navigator: 39 de pastile „în main”, 14 „doar pe ramură”, 31 de unelte în plus
  față de catalog; hardware „încă nu” peste tot (#68 nu a rulat încă pe workstation).

## Riscuri
- Intrările din catalog fără program și fără „coada #N” își păstrează vechea stare scrisă de mână.

## Surse
Cod scris de la zero.
