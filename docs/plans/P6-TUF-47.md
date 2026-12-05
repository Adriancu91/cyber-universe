# P6-TUF-47 — Raport automat de sănătate la pornire → în panou (coada #45)

## Scop
La fiecare pornire OS-ul se verifică singur și spune panoului de pe TUF ce e bine și ce nu, fără ca Adrian să deschidă ceva.

## Pași
1. `kernel/src/shell/sanatate.rs`: 9 verificări, fiecare „bun / atenție / rău” cu o explicație:
   disc și stick (montat, spațiu liber: sub 15 % atenție, sub 5 % rău, scriere permisă), memorie (sub 25 % / 10 % liberă),
   rețea (placa, adresa DHCP), ceas, temperatură (`hw/temp.rs`, doar citiri), căderi (de la pornire + rapoartele
   `raport/cadere-*.txt` de pe stick și disc, cu ora lor), jurnal (erori și avertismente de la pornire), servicii oprite.
2. La pornire (după ce rețeaua a avut 15 s pentru DHCP): o linie în jurnal, avertismente pentru rândurile proaste, textul
   în `/etc/sanatate.txt`.
3. Trimiterea la panou: firul `panou`, după prima stare primită, trimite o dată `POST /os/sanatate` (JSON
   `cyber-sanatate-1`, semnat cu `panou.cheie` peste `cyber-sanatate-1\n` + corp). `sanatate trimite` o face la cerere.
4. Comanda `sanatate` (verde: doar citire, și în catalogul panoului); `sanatate trimite` nu e pe lista verde.
5. Panoul: `tools/panou/sanatate.py` (verifică semnătura și forma, ține ultimul raport și istoricul pornirilor,
   notificare la un rând „rău”), cardul din fila „Acum”.

## Fișiere
`kernel/src/shell/sanatate.rs`, `kernel/src/shell/{mod,panou,auto}.rs`, `kernel/src/main.rs` (pornire + `test_health`),
`kernel/Cargo.toml` (`test-sanatate`), `tools/panou/{sanatate.py,test_sanatate.py,panou.py,catalog.json,README.md}`,
`tools/panou/pagina/index.html`, `tools/{before,after}-sanatate.sh`, `tests/scenarios.txt`.

## Test
`test_sanatate.py` (semnătura = cea a nucleului, 403/400/200, notificarea, păstrarea după repornire, doar pe ascultătorul
OS-ului). Scenariul QEMU `sanatate`: cele 9 rânduri pe mașina de test (disc da, stick nu, rețea din DHCP, un raport de
cădere lăsat pe disc), textul din `/etc`, `sanatate trimite` → 200 pe panoul de test, altă cheie → 403; după test,
panoul a păstrat un singur raport, cu rândurile așteptate. `panou`, `aplicatii`, `copii-tuf` trec neschimbate.

## Riscuri
Un panou vechi (fără `/os/sanatate`) răspunde 404: OS-ul încearcă o singură dată pe pornire și scrie în jurnal.

## Surse
Idei doar: rezumatele de sănătate la pornire ale serverelor și paginile „starea sistemului” ale NAS-urilor.
