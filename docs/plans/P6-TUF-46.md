# P6-TUF-46 — Monitorul: istoricul temperaturii și al memoriei pe 24 h (coada #44)

## Scop
Să se vadă cum au evoluat temperatura procesorului și memoria în ultima zi, chiar dacă monitorul n-a fost deschis.

## Pași
1. `kernel/src/hw/istoric.rs`: un fir de sistem ia o măsurătoare pe minut (temperatura cea mai mare citită de
   `hw/temp.rs` — doar citiri MSR —, memoria folosită și totală, încărcarea procesorului), păstrează ultimele 1440.
2. Scrie `/etc/istoric-sistem.txt` (în memorie) la fiecare măsurătoare; la fiecare 10, copia în
   `/disk/config/istoric-sistem.txt` (doar pe un disc marcat pentru scriere).
3. La pornire ia înapoi din copia de pe disc măsurătorile mai noi de 24 h (cele vechi sau din viitor se aruncă).
4. Monitorul: tasta `i` sau butonul „24 h” schimbă graficele pe ultimele 24 h (o coloană = 4,8 minute, valoarea cea
   mai mare din ea); „-24 h / -12 h / acum” sub grafic; fără senzor scrie de ce.
5. Pornit la fiecare pornire reală (nu în testele QEMU, decât în scenariul lui). Aduce și ramura `wip/tuf-monitor`
   (P6-TUF-09, graficele pe 60 s), pe care lanțul acesta nu o avea.

## Fișiere
`kernel/src/hw/istoric.rs`, `kernel/src/hw/mod.rs`, `kernel/src/main.rs` (pornire + `test_history`),
`kernel/Cargo.toml` (`test-istoric`), `user/src/bin/monitor.rs`, `boot/initrd/ajutor/monitor.txt`,
`tests/scenarios.txt`, `tests/screens/istoric.png`, `tests/screens/monitor.png`.

## Test
Scenariul `istoric`: formatul dus-întors, rânduri stricate sărite, păstrarea ultimelor 24 h; o zi salvată pe disc
(90 de măsurători în ultimele 3 ore + una de acum 25 h) e luată înapoi fără cea veche, măsurătoarea nouă se adaugă,
copia de pe disc se rescrie; monitorul cu `i` arată graficele pe 24 h (captura). `monitor` trece cu butonul nou.

## Riscuri
O scriere pe disc la 10 minute (~35 KiB). Pe un calculator fără ceas minutul e numărat de la pornire și nu se salvează.

## Surse
Idei doar: graficele de istoric ale monitoarelor de sistem și colectoarele de tip `sar`. Registrele termice: Intel SDM
vol. 3B §15.8 (deja în `hw/temp.rs`).
