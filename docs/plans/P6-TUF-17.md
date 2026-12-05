# P6-TUF-17 — Calculator (coada #15 a Laboratorului TUF)

## Scop
Un calculator obișnuit și științific într-o singură fereastră, cu conversii de unități. Merge și din terminal
(`calculator 2+2`), ca să-l poată folosi scripturile și agentul.

## Pași
1. `user/src/mate.rs`: funcțiile matematice scrise de la zero (rădăcină, exp, ln, sin/cos/tan, inversele, putere,
   rotunjiri), fără bibliotecă de matematică; cititorul de expresii (+ − × ÷ mod ^, paranteze, n!, %, înmulțire
   implicită ca `2pi`, constante pi / e / ans, unghiuri în grade sau radiani); conversiile „X unitate in unitate”
   (lungime, arie, volum, masă, temperatură, viteză, timp, date în MB/MiB/GB/GiB).
2. `user/src/bin/calculator.rs`: fereastra 420x540 cu 35 de butoane, istoricul ultimelor 4 calcule, comutator
   grade/radiani; Enter sau „=” calculează, Backspace șterge, Esc golește (al doilea Esc închide).
   Cu argumente: tipărește `calculator: <expresie> = <rezultat>` și iese cu 0, sau eroarea și iese cu 1.
3. Intrare în lansator („calcul”, „conversii”, „unitati”).

## Fișiere
`user/src/mate.rs`, `user/src/bin/calculator.rs`, `user/src/bin/lansator.rs`, `kernel/src/main.rs` (test),
`kernel/Cargo.toml`, `tests/scenarios.txt`, `tests/screens/calculator.png`, `user/README.md`.

## Test
Scenariul `calculator`: 14 expresii din terminal (aritmetică, funcții, factorial, procente, conversii, trei erori
cu codul 1), apoi fereastra: tastele `2^10+sqrt(16)` Enter = 1028, `ans/4` = 257, `12 in in cm` = 30.48 cm, captură.
Pe gazdă, funcțiile din `mate.rs` au fost comparate cu biblioteca standard Rust pe 200 000 de valori la întâmplare:
eroarea cea mai mare ~6e-14.

## Riscuri
- Precizia: 12 cifre semnificative afișate; erorile de rotunjire mai mici nu se văd.
- Conversiile de monede nu există (ar cere internet și cursuri; nu e în cerință).

## Surse
Doar idei: calculatoarele de birou cu mod științific și liniile de conversie din căsuțele de căutare. Algoritmii
(reducerea argumentului, serii Taylor, coborârea recursivă) sunt manuale clasice, scriși de la zero.
