# P6-TUF-57 — Prezentarea de imagini (coada #55 a laboratorului TUF)

## Scop
Pozele unui dosar, una după alta, pe tot ecranul, cu trecere singură după câteva secunde, pauză și navigare din taste.
Se pornește din lansator, din linia de comandă (`prezentare [dosar | poză] [--secunde N]`) sau din Imagini cu tasta `f`.

## Pași
1. Serverul de ferestre: ferestre „pe tot ecranul” (`Window.full`) — fără bară de titlu și chenar, desenate ca fundalul,
   peste bara de jos; `ui::create_full`, bitul 62 la `window_create`; în biblioteca utilizator `Window::open_full`.
2. `user/src/poze.rs`: citirea și decodarea pozelor (PNG, JPEG, BMP) și lista pozelor dintr-un dosar, folosite acum
   și de Imagini, și de Prezentare (fără cod dublat).
3. `user/src/bin/prezentare.rs`: potrivirea pe ecran (proporțiile păstrate, centrat pe negru), N secunde pe poză
   (5 la început; + / - prin 2, 3, 5, 8, 10, 15, 30), Spațiu = pauză, săgeți / n / p, Home / End, Esc / q,
   clic = următoarea; numele și numărul jos 3 s după fiecare schimbare și cât timp e pauză.
4. Imagini: tasta `f` pornește prezentarea de la poza curentă. Lansator: „Prezentare de imagini”. Ajutor:
   `prezentare.txt`, rândul nou în `imagini.txt`.

## Fișiere
`kernel/src/ui/{server.rs,mod.rs}`, `kernel/src/syscall/ui.rs`, `kernel/src/main.rs`, `kernel/Cargo.toml`,
`user/src/gfx.rs`, `user/src/poze.rs`, `user/src/bin/{prezentare.rs,imagini.rs,lansator.rs}`,
`boot/initrd/ajutor/{prezentare.txt,imagini.txt}`, `tests/disk/prezentare/poze/`, `tests/scenarios.txt`.

## Test
Scenariul `prezentare`: 4 poze pe disc; pornește pe tot ecranul, trece singură la următoarea, pauză (nu mai trece),
săgeți înainte / înapoi, Home / End, + / - schimbă secundele, Esc închide; captura `prezentare.png`.
`imagini`, `lansator`, `ajutor`, `desktop`, `blocare`, `f1` trec.

## Riscuri
- Mărirea e cu „cel mai apropiat pixel”: pozele mici mărite arată în pătrățele (fără netezire, ca să fie rapidă).
- O poză prea mare pentru memorie (peste `MAX_FILE`) arată mesajul de eroare și prezentarea merge mai departe.

## Surse
Idei: prezentarea de poze a programelor obișnuite de vizualizare a imaginilor; cod scris de la zero, fără cod preluat.
