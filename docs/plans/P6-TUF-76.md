# P6-TUF-76 — Import / export de setări (coada #75 a Laboratorului TUF)

## Scop
Mutarea setărilor pe alt calculator: un singur fișier text, verificat, fără secrete.

## Pași
1. `user/src/setari_mutare.rs`: formatul (`# Setari Cyber Universe - export v1`, `# facut:`, `# sha256:` peste
   rândurile de după, apoi `cheie = "valoare"` și `poza_profil` în base64), exportul, verificarea, ce se schimbă,
   contopirea și copia veche (`settings.toml.inainte-import`).
2. Verificarea refuză tot fișierul când: antetul nu e al nostru, SHA-256 nu se potrivește, un rând nu e
   `cheie = "valoare"`, o cheie cunoscută are o valoare necunoscută (temă, tastatură, putere, fus orar -12..+14 ...),
   o cheie apare de două ori, o cheie pare secretă (`parola`, `token`, `cheie`, `secret`) sau poza nu e 96 × 96.
   Cheile pe care versiunea asta nu le știe (de la o versiune nouă) se iau și se numesc.
3. `settings export [cale] | verifica <cale> | import <cale>`; în fereastră, panoul „Fisiere”: „Exporta setarile” și
   „Importa setarile” (prima apăsare verifică, a doua, „Sigur?”, ia setările).
4. Pagină de ajutor `mutare-setari` cu captură; MANUAL.md refăcut.

## Fișiere
`user/src/setari_mutare.rs` (nou), `user/src/bin/settings.rs`, `user/src/setari_lista.rs`, `kernel/src/main.rs`
(`test_settings_move`), `kernel/Cargo.toml`, `tests/scenarios.txt`, `boot/initrd/ajutor/mutare-setari.txt`, capturile.

## Test
Scenariul `setari-mutare`: export (secretul lipsește, poza e acolo), verifica (nu schimbă nimic), import (contopit,
secretul celuilalt calculator rămâne, copia veche, poza identică), fișier schimbat de mână și fișier străin refuzate
fără nicio schimbare; în fereastră Exporta, apoi Importa de două ori. Trec și setari, ajutor, profil, cautare-globala.

## Riscuri
Ora din antet e UTC. Fișierul poartă și calea pozei de pe primul calculator (`poza`), doar ca informație: poza însăși
vine în fișier.

## Surse
Idei doar: exportul / importul setărilor din programele desktop. Cod propriu (SHA-256 și base64 din crate-urile noastre).
