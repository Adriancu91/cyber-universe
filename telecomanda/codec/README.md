# codec — codorul și decodorul `CEC3` (T0-c)

**Ce face:** `Encoder` ține minte ce ecran are pagina și scrie doar ce s-a schimbat; `Screen` reface ecranul. Forma octeților: `../PROTOCOL.md` §3.
**Nou de la T4:** `look_at(x, y)` = la cadrul următor, bucățile de lângă locul acela pleacă primele; contează doar când bugetul taie cadrul. Octeții de mai jos ies la fel ca înainte.
**Nou de la P6-730 (RO80-1):** textul derulat se caută și în cadrele cu o fereastră mutată (pe bucățile pe care mutarea nu le atinge). Fereastră trasă lângă un terminal care derulează: 16 153 → 1 771 octeți pe cadru (1280 × 720), 33 938 → 2 317 (1920 × 1080); celelalte scene ies la octet ca înainte.
**De ce depinde:** de nimic. `no_std + alloc`, fără `unsafe`.
**Cum se folosește în OS:** un `Encoder::new(lățime, înălțime)` pe sesiune, apoi `frame(pixeli, pas, mutări, ultimul rând făcut, buget, &mut octeți)` la fiecare cadru. `Ok(None)` = nimic de trimis. Mutările sunt doar indicii: una greșită costă octeți, nu strică imaginea.
**Memoria:** o copie a ecranului (8,3 MB la 1920 × 1080).
**Cum se verifică:** `cargo test --release` (10 probe; `the_examples_in_the_document` cere `../PROTOCOL.md`, care stă în hub); fără sistem: `cargo build --release --target x86_64-unknown-none`; cifrele: `cargo run --release --example masura`.

## Rezultatele (24 dec 2026) — SIMULARE în cloud
Un fir, procesor virtual de 2,1 GHz, ecrane făcute de program. **Nu** sunt cifre din OS sau de pe workstation. Octeții ies la fel la fiecare rulare; timpii sunt din 3 rulări.

| Scena, 1920 × 1080 | octeți pe cadru `CEC3` | `CEC2` (azi) | de câte ori mai mic | codor, ms (median pe rulare) |
|---|---|---|---|---|
| primul cadru | 85 111 | 566 366 | 6,7 | 6,1–7,7 |
| mouse | 101 | 3 177 | 31 | 0,7 |
| o literă scrisă | 29 | 1 599 | 55 | 0,7 |
| text derulat | 2 897 | 232 356 | 80 | 4,2–5,2 |
| fereastră trasă, cu indiciu | 405 | 65 459 | 162 | 0,9–1,4 |
| fereastră trasă, fără indiciu | 8 112 | 65 459 | 8,1 | 2,2–2,7 |
| meniu deschis / închis | 3 327 | 22 678 | 6,8 | 1,3–1,7 |
| poză nouă, 640 × 480 | 312 707 | 1 334 305 | 4,3 | 3,9–5,3 |
| tot ecranul zgomot | 6 222 350 | 8 303 090 | 1,3 | 21,5–30,1 |

| Scena, 1280 × 720 | octeți pe cadru `CEC3` | `CEC2` (azi) | codor, ms (prima rulare) |
|---|---|---|---|
| primul cadru | 36 955 | 252 410 | 2,2 |
| mouse | 98 | 3 490 | 0,3 |
| o literă scrisă | 49 | 3 397 | 0,3 |
| text derulat | 1 838 | 114 984 | 1,5 |
| fereastră trasă, cu / fără indiciu | 291 / 5 197 | 41 932 | 0,4 / 1,0 |
| poză nouă, 640 × 480 | 303 141 | 1 321 202 | 4,7 |
| tot ecranul zgomot | 2 765 540 | 3 690 500 | 7,8 |

## Față de predicții (`../predictii/T0-c.md`, scrise înainte)
| Nr. | Cifra | Verdict |
|---|---|---|
| P1 dus-întors la octet | 0 diferențe, în toate probele | DA |
| P2 primul cadru | 83 KiB, de 6,7 ori mai mic | DA |
| P3 mouse | 101 octeți | DA |
| P4 o literă | 29 de octeți | DA |
| P5 text derulat | **prima rulare: 33 001 de octeți, de 7,0 ori mai mic → NU**; după reparație: 2 897, de 80 de ori | NU, apoi DA |
| P6 fereastră trasă | 405 cu indiciu, 8 112 fără | DA |
| P7 timpul, cadru obișnuit (mouse, literă) | cel mult 1,24 ms în cele 3 rulări de după reparație | DA |
| P8 timpul, cel mai rău | cel mult 30,9 ms | DA |

**Ce a fost cu P5:** căutarea derulării compara rânduri de pixeli unul câte unul. La litere mărite de 2 ori fiecare rând e dublu, deci niciunul nu era „unic” și derularea nu era găsită. Acum compară blocuri de 12 rânduri; proba `scrolled_text_is_found` o păzește.

**Judecata, după regula scrisă înainte:**
- `CEC3` merge mai departe: P1 = DA, iar scenele obișnuite sunt toate de cel puțin 6,7 ori mai mici decât `CEC2` (cerut: 2).
- **DEFLATE nu se adaugă.** Pragul era 32 KiB (32 768) pe cadru; cea mai grea scenă obișnuită are 8 112. La prima rulare derularea trecea pragul cu puțin (33 001), din cauza greșelii de mai sus.

## Ce nu spun cifrele
- Timpul nu include criptarea și luarea imaginii. Nu se compară cu cele 62 ms de pe workstation (altă mașină, altă sarcină); comparația dreaptă e aceeași probă (`--ecran-ab`) cu codorul nou.
- Ecranele sunt inventate. Un ecran adevărat, cu litere netezite sau poze, poate cere mai mult.
- Pozele rămân grele: 313 KB = ~1 s pe legătura de 320 KiB / s măsurată de Laborator (CALCUL). Bugetul pe cadru le trimite pe bucăți; altceva se hotărăște la T4.
