# P6-TUF-59 — Editorul de imagini simplu (coada #57 a laboratorului TUF)

## Scop
Modificări de bază pe o poză (decupare, rotire, oglindă, mărime, lumină, gri) și salvarea ca PNG nou lângă ea,
fără să scrie vreodată peste original. În fereastră sau din terminal (pentru agent și scripturi).

## Pași
1. `user/src/bin/foto.rs`: operațiile pe poză — rotire un sfert (dreapta / stânga), oglindă, răsturnare,
   decupare, mărime (media zonei la micșorare, interpolare biliniară la mărire; până la 4096 pe latură),
   lumină ±N, gri (0,30 R + 0,59 G + 0,11 B).
2. Fereastra 800x600: poza potrivită în fereastră; modul „decupare” cu cadru galben și restul întunecat
   (săgețile mută colțul, Tab / clic = celălalt colț, Enter taie), modul „mărime” (5–400 %), anulare (ultimii 4 pași),
   salvare în `<nume>-editat.png` (sau `-editat-2.png`…), Esc de două ori când ceva nu e salvat; butoane jos.
3. Fără fereastră: `foto <poza> -o <iesire.png> <pași>` (`dreapta`, `stanga`, `oglinda`, `rastoarna`, `gri`,
   `lumina N`, `decupeaza X Y L I`, `marime L I` sau `N%`); un fișier care există nu se scrie peste.
4. Imagini: tasta `e` deschide poza curentă în editor. Lansator: „Editor de imagini”. Ajutor: `foto.txt`.
   PNG-ul se scrie cu `png_fa.rs` (același ca la capturi), citirea prin `poze.rs` (#55).

## Fișiere
`user/src/bin/{foto.rs,imagini.rs,lansator.rs}`, `boot/initrd/ajutor/{foto.txt,imagini.txt}`, `kernel/src/main.rs`,
`kernel/Cargo.toml`, `tests/disk/foto/poze/`, `tests/scenarios.txt`.

## Test
Scenariul `foto`: pașii fără fereastră pe `a-peisaj.png` (mărime 50 %, dreapta, lumină 20, decupare, gri), cu sumele
de control verificate și independent pe TUF (Python + PIL, același rezultat); PNG-ul scris se deschide din nou cu
aceeași sumă; refuzuri (fișier existent, decupare în afara pozei, pas necunoscut); fereastra: rotire, cadrul de
decupare (captura `foto.png`), tăiere, mărime 80 %, anulare, gri, Ctrl+S în `b-color-editat.png`, Esc de două ori.
`imagini`, `lansator`, `ajutor`, `f1` trec (captura `f1` are pagina nouă în listă).

## Riscuri
- O poză foarte mare ocupă de câteva ori memoria (poza + 4 pași de anulare); de aceea anularea ține doar 4 pași.
- Salvarea e doar PNG (fără pierderi); JPEG nu se scrie.
- Lumina se adaugă egal pe canale: albul rămâne alb, culorile foarte deschise se „ard”.

## Surse
Idei: editoarele de poze simple ale sistemelor obișnuite. Metode de manual: media zonei și interpolarea
biliniară; ponderile pentru gri din recomandarea ITU-R BT.601. Cod scris de la zero.
