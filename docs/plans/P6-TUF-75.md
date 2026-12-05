# P6-TUF-75 — Căutare globală (coada #74 a Laboratorului TUF)

## Scop
Un singur loc de căutare: lansatorul găsește programe, setări, pagini de manual și fișiere (leagă #10 lansator,
#11 căutare în fișiere, #31 ajutor).

## Pași
1. Lista setărilor (panouri + rânduri cu cuvinte de căutare) mutată în `user/src/setari_lista.rs`, folosită de
   `settings` și de `lansator` (o singură sursă).
2. `lansator`: sub programe vin setările (max 5), paginile de manual (max 5, din `/ajutor/*.txt`: titlu + `cuvinte:`),
   fișierele după nume (max 8, din indexul de nume pe care Căutarea îl ține în `/tmp/index-cauta.txt`), apoi rândul
   „Caută ... și în conținut”. Grupurile sunt despărțite de o linie; în dreapta fiecărui rând scrie ce este.
3. Enter: programul pornește; setarea deschide Setările cu eticheta scrisă în căutare; pagina deschide Ajutorul la ea
   (`ajutor pagina <subiect>`, nou); fișierul se deschide cu programul lui (`opener`), dosarul în Fișiere.
4. Rândul de program din jurnal rămâne cel vechi (testele vechi merg); grupurile noi au un rând separat.

## Fișiere
`user/src/setari_lista.rs` (nou), `user/src/bin/lansator.rs`, `user/src/bin/settings.rs`, `user/src/bin/ajutor.rs`,
`kernel/src/main.rs` (`test_global_search`), `kernel/Cargo.toml`, `tests/scenarios.txt`, `boot/initrd/ajutor/lansator.txt`,
`docs/MANUAL.md`, capturile.

## Test
Scenariul `cautare-globala` (discul de test al căutării): face indexul, apoi „cozonac” → al doilea fișier în editor,
„aranjament” → Setări la Tastatura, „scurtaturi” → Ajutor la pagina taste, „craciun” → Căutarea în conținut;
captura cu „fisiere” (toate grupurile). Trec și `lansator`, `cauta`, `diacritice`, `setari`, `ajutor`.

## Riscuri
Fără index (Căutarea nu a rulat în sesiune) nu apar fișiere: rândul de jurnal spune „fara index”, iar ultimul rând
duce la Căutare, care îl face. Indexul mare (200 000 de nume) se citește o dată, într-o regiune proprie de memorie.

## Surse
Idei doar: căsuțele de căutare ale sistemelor desktop (un câmp pentru programe, setări, ajutor și fișiere). Cod propriu.
