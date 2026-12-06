# P6-TUF-80 — Testează orice PC în 2 minute (coada #79 a Laboratorului TUF = U8)

## Scop
Pornești orice calculator de pe stick și afli repede cum stă, fără să scrii nimic pe discul lui.

## Pași
1. Comanda `test-pc [--fara-hub]` (`kernel/src/shell/testpc.rs`): un raport cu verdictul sus (BUN / ATENȚIE + lista),
   apoi: sistemul (ca „Despre”), procesorul (câte pornite, o viteză aproximativă), memoria (un sfert din cea liberă,
   cel mult 512 MiB, scrisă și citită de 2 ori: adresa și inversul ei), fiecare disc (sănătatea NVMe/SMART, temperatura,
   citirea începutului discului până la 3 s / 256 MiB, partițiile și cum sunt montate), dispozitivele și cele fără driver,
   temperaturile, rețeaua, sunetul.
2. Raportul: `/usb/raport/test-pc-AAAALLZZ-N.txt` (secretele ascunse, ca orice raport), apoi spre hub cu
   `gh-trimite --rapoarte` când există token (altfel rămâne pe stick).
3. În lista automată (`auto.rs::allowed`: `test-pc`, `test-pc --fara-hub`) → rulează singur la pornire; verificat și de
   `tools/verifica-rand.py`.
4. `/bin/test-pc` (lansatorul: „Testează calculatorul”) deschide terminalul cu `test-pc`; pagina de ajutor `test-pc`.

## Ce nu se scrie
Discurile calculatorului se montează cu scriere doar cu `cyber.rw` (un calculator străin nu-l are); `test-pc` scrie doar
raportul, pe stick (`raport::destinations()` = doar `/usb` în afara testelor). Memoria testată = cadre libere luate și
date înapoi (cele fixate pentru DMA sunt sărite).

## Test
Scenariul `test-pc` (QEMU, discul de test al raportului, tastatura USB): toate secțiunile, verdictul BUN, discul citit,
raportul scris. Trec și lansator, ajutor, auto.

## Riscuri
Viteza procesorului e doar o cifră de comparație, nu un benchmark. Temperatura procesorului se citește doar pe Intel
cu senzor digital; în rest scrie „necitită”.

## Surse
Idei doar: programele de verificare a calculatoarelor din service-uri (verdictul întâi, apoi detaliile). Cod propriu.
