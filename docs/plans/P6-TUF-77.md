# P6-TUF-77 — Trei jocuri: 2048, Mine, Șah (coada #76 a Laboratorului TUF)

## Scop
Trei jocuri simple, ca probă a ferestrelor, a tastaturii și a mouse-ului (și ca ceva de făcut pe OS).

## Pași
1. `user/src/noroc.rs`: un generator xorshift64*, cu sămânța din nucleu sau din `--samanta <n>` (teste repetabile).
2. `joc-2048`: tabla 4 × 4; săgețile sau butoanele de sub tablă; regula de contopire o singură dată pe mutare; o
   piesă nouă (2, rar 4); scorul și cel mai bun scor al sesiunii; sfârșitul când nicio mutare nu schimbă tabla.
3. `mine`: 9 × 9 cu 10 mine sau 16 × 16 cu 40; primul pătrat și vecinii lui fără mină; pătratele goale se deschid
   singure; steag cu F sau cu butonul „Steag” (serverul de ferestre trimite programelor doar butonul stâng).
4. `sah`: toate regulile (rocadă, en passant, promovare, șah, mat, pat, doar regii); clic piesă + pătrat sau mutare
   scrisă („e2e4”); calculatorul slab: alpha-beta pe 2 semimutări (1/2/3), material + puțină poziție; Înapoi, Joc nou.
5. Fiecare are `--verifica`: 2048 regulile de alunecare; Mine numărarea și descoperirea; Șah perft pe 4 poziții
   publicate și găsirea matului într-o mutare.
6. Lansatorul le știe („joc”), `test-unelte` le pornește, pagina de ajutor `jocuri`.

## Fișiere
`user/src/noroc.rs`, `user/src/bin/joc-2048.rs`, `user/src/bin/mine.rs`, `user/src/bin/sah.rs` (noi);
`user/src/bin/lansator.rs`, `kernel/src/shell/unelte_hw.rs`, `kernel/src/main.rs` (`test_games`), `kernel/Cargo.toml`,
`tests/scenarios.txt`, `boot/initrd/ajutor/jocuri.txt`.

## Test
Scenariile `joc-2048`, `mine`, `sah`: `--verifica`, apoi jocul în fereastră cu tastatura și mouse-ul, cu sămânță fixă,
și o captură. Trec și lansator, cautare-globala, ajutor, test-unelte (41 din 43).

## Riscuri
Clicul dreapta nu ajunge la programe (doar butonul stâng): Mine are butonul „Steag”. Șahul nu știe remiza prin
repetare și regula celor 50 de mutări (jocul continuă; nu e nevoie pentru un motor slab).

## Surse
Idei doar: regulile publice ale jocurilor; metoda perft și numerele ei publicate pentru verificarea generatorului de
mutări; căutarea minimax cu alpha-beta din manuale; xorshift (G. Marsaglia). Cod propriu.
