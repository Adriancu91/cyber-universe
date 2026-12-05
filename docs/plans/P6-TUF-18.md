# P6-TUF-18 — Captura de ecran (coada #16 a Laboratorului TUF)

## Scop
O poză a întregului ecran sau doar a ferestrei de sus, salvată ca fișier PNG. Merge din fereastră (butoane, cu
întârziere de 3 secunde la cerere) și din terminal sau de către agent (`captura ecran|fereastra [fisier] [--dupa N]`).

## Pași
1. Nucleul: serverul de ferestre compune o copie a ecranului fără cursorul mouse-ului și fără ferestrele programului
   care cere (desenarea ferestrelor e acum o funcție comună pentru ecran și pentru captură). Apel nou
   `SYS_SCREEN_CAPTURE` (48), în grupul de drepturi „ui”: ecranul întreg sau doar fereastra de sus (cu ramă și bară).
2. `user/src/png_fa.rs`: scriere PNG RGB, cu filtrele None / Sub / Up alese pe fiecare rând și compresia DEFLATE din
   `arhiva.rs` (un ecran obișnuit iese în zeci de KiB, nu în 3 MiB).
3. `user/src/bin/captura.rs`: fereastra mică (e = tot ecranul, f = fereastra, 3 = întârziere, Esc = închide) și
   linia de comandă. Fără nume: `capturi/captura-NNN.png` pe stick (sau pe disc), primul număr liber; un fișier existent
   nu e niciodată suprascris.
4. Intrare în lansator („captura”, „screenshot”, „poza ecranului”).

## Fișiere
`kernel/src/ui/server.rs`, `kernel/src/ui/mod.rs`, `kernel/src/syscall/mod.rs`, `kernel/src/syscall/ui.rs`,
`user/src/lib.rs`, `user/src/png_fa.rs`, `user/src/bin/captura.rs`, `user/src/bin/lansator.rs`, `kernel/src/main.rs`
(test), `tests/scenarios.txt`, `tests/disk/captura/`, `tools/after-captura.sh`, `user/README.md`.

## Test
Scenariul `captura`: fără ecran grafic iese cu 1; cu calculatorul deschis, `captura ecran` și `captura fereastra`
(cu nume și fără nume: 001, 002), refuzul de a scrie peste un fișier existent, apoi fereastra capturii apasă `e` (003)
și rămâne deschisă. `tools/after-captura.sh` citește pozele cu Python (PIL): ecranul are 1280x800, fereastra 422x563 și
e identică pixel cu pixel cu locul ei din ecran, iar 003 (făcută cu fereastra capturii deschisă) e identică cu ecranul
fără ea.

## Riscuri
- Orice program cu dreptul „ui” poate citi ecranul (și ferestrele altor programe). Același drept îi dă deja ferestre;
  dacă vine un seif de parole (coada mare #18), ferestrele lui trebuie scoase din capturi.
- O tastă „Print Screen” nu există încă în driverul de tastatură; captura pornește din lansator sau din terminal.

## Surse
Doar idei: uneltele de captură ale sistemelor desktop (tot ecranul / o fereastră / cu întârziere). Formatul PNG după
specificația W3C și RFC 1950/1951; codul e al nostru.
