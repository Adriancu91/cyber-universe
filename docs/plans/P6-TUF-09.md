# P6-TUF-09 — Monitorul de sistem cu grafice pe 60 de secunde

> Coada laboratorului TUF, unealta #7 (`laborator-tuf/COADA-UNELTE.md`, ideea #6 din `idei-ubuntu.md`). Ramura
> `wip/tuf-monitor` (din `main`, independentă de celelalte).

## Scop
`/bin/monitor` arăta doar cifrele de acum. Acum are și două grafice pe ultimele 60 de secunde, o măsurătoare pe
secundă: procesorul (%) și memoria folosită (% din total, cu MiB în titlu). Mai are un buton roșu „Opreste” pentru
programul ales (pe lângă tasta `o`).

## Pași
1. În monitor, două șiruri de câte 60 de valori; la fiecare secundă se mută cu una și se adaugă cea nouă.
2. Graficul: un chenar alb cu linii la 25 / 50 / 75 %, câte o coloană de 5 pixeli pe secundă, cele mai noi în dreapta.
3. Butonul „Opreste” apare doar când e ales un program. Fereastra e mai lată (660×330); lista rămâne în stânga, la
   aceleași coordonate (testul `sysapps` nu s-a schimbat).
4. Fără heap și fără apeluri de sistem noi (`mem_info` și `programs` existau).

## Fișiere
`user/src/bin/monitor.rs`, testul în `kernel/src/main.rs` + `kernel/Cargo.toml`, `tests/scenarios.txt`,
`tests/screens/monitor.png`, `user/README.md`.

## Test
Scenariul QEMU `monitor`:
- un fir al testului ține procesorul ocupat 2 secunde;
- după 6 secunde monitorul a scris „3 măsurători în grafice”;
- clic pe `demo`, apoi captura (graficele, rândul ales, butonul);
- clic pe „Opreste”: `demo` se oprește cu -9, iar monitorul iese cu 0.
`sysapps` (lista și tasta `o`) trece neschimbat.

## Riscuri
- Un grafic pe procesor pentru fiecare nucleu ar cere procentul pe nucleu de la nucleu (`sysinfo`); acum e totalul.
- Oprirea unui program nu cere confirmare (ca înainte). Monitorul se poate opri și pe el însuși.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Comportamentul observat al Task Manager (Windows, fila Performanță) și al System Monitor (Ubuntu): grafice pe 60 s și
butonul de oprire; ideea #6 din `laborator-tuf/idei-ubuntu.md`.
