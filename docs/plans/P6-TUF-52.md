# P6-TUF-52 — Vizualizator de tabele CSV, cu sortare și căutare (coada #50; bază pentru suita office)

## Scop
Adrian deschide un tabel salvat din Excel sau primit pe e-mail (.csv) și îl citește: sortează după o coloană,
caută rândurile care-l interesează, păstrează ce a găsit.

## Pași
1. `user/src/csv.rs` (de la zero, după RFC 4180): câmpuri între ghilimele cu separator, `""` și rânduri noi în ele;
   separatorul ghicit (`;` `,` tab) din primul rând; UTF-8 cu sau fără BOM, altfel Windows-1250 (literele românești
   după pagina de cod publicată de Microsoft); numere scrise românește („1 234,50”, „1.500”, „99,9”, „-5”).
2. `/bin/tabele <fisier.csv>`: grilă cu capul de tabel fix, coloanele cât textul (cel mult 28 de caractere),
   numerele la dreapta; clic pe numele coloanei = sortare crescătoare / descrescătoare (numere ca numere, text în
   ordine fără diacritice, celulele goale la urmă); scrisul filtrează rândurile (fiecare cuvânt, cu sau fără
   diacritice); Sus/Jos/Home/End, Stânga/Dreapta; rândul ales scris întreg jos.
3. Ctrl+S: ce se vede (filtrat, sortat) în `<nume>-vedere.csv` lângă fișier, niciodată peste un fișier existent.
4. Fișierele `.csv`/`.tsv` se deschid cu Tabele din Fișiere și Căutare (`opener.rs`); intrare în lansator; ajutor.

## Fișiere
`user/src/csv.rs`, `user/src/bin/tabele.rs`, `user/src/opener.rs`, `user/src/bin/lansator.rs`,
`boot/initrd/ajutor/tabele.txt`, `kernel/src/main.rs` (`test_tables`), `kernel/Cargo.toml` (`test-tabele`),
`tests/disk/tabele/{vanzari,vechi}.csv`, `tests/scenarios.txt`, `tests/screens/tabele.png`.

## Test
Scenariul `tabele`: `vanzari.csv` (`;`, virgule zecimale, un câmp cu `;`, ghilimele și rând nou, o sumă goală,
diacritice): sortare după Suma crescător (primul -5) și descrescător (primul 1.500), filtrul „brasov” găsește cele 2
rânduri din Brașov, Ctrl+S scrie exact acele rânduri în ordine; captura; `vechi.csv` în Windows-1250 se deschide.

## Riscuri
Fișiere mari: cel mult 6 MiB și 100 000 de rânduri (memorie ~40 MiB). Formulele Excel nu există în CSV (doar valori).

## Surse
RFC 4180 (CSV); pagina de cod Windows-1250 publicată de Microsoft. Idei: grilele programelor de calcul tabelar.
