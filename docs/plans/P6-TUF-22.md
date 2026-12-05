# P6-TUF-22 — Ceas, calendar și alarme (coada #20 a Laboratorului TUF)

## Scop
Un ceas mare cu data, un calendar pe luni cu sărbătorile legale din România și alarme care sună cât fereastra e
deschisă. Ora din rețea se poate citi și compara cu ceasul calculatorului, dar nu se schimbă nimic (cum cere coada).

## Pași
1. `user/src/bin/ceas.rs`: ora locală = ceasul calculatorului + fusul orar din Setări (`fus_orar`, ca bara
   desktopului); ceas mare cu secunde, ziua săptămânii, data, sărbătoarea zilei.
2. Calendarul: luna cu luni prima zi, azi marcat, sâmbăta / duminica și sărbătorile legale (Codul muncii, art. 139)
   colorate și numite dedesubt; Paștele ortodox calculat (regula iuliană, mutată în calendarul gregorian) și, din el,
   Vinerea Mare, a doua zi de Paște și Rusaliile. Stânga / Dreapta = luna, t = azi.
3. Alarmele: `config/alarme.txt` pe stick (sau /disk), rânduri `HH:MM da|nu text`; a = alarmă nouă, Sus / Jos,
   spațiu = pornită / oprită, Delete = ștearsă. La minutul ei, alarma pornită sună o singură dată: un panou roșu mare
   și un rând `ceas: alarma …` în jurnal; Esc / Enter / spațiu / clic o opresc.
4. Ora din rețea (n): o cerere SNTP (RFC 4330) scrisă de la zero peste UDP; arată ora României (EET / EEST, ora de
   vară calculată) și cât diferă ceasul de aici. Ceasul nu e niciodată schimbat.
5. Linia de comandă: `ceas acum | calendar [AAAA-LL] | paste AAAA | alarme | alarma HH:MM <text> | sterge N |
   retea [server [port]]`. Intrare în lansator („ceas”, „calendar”, „alarma”).

## Fișiere
`user/src/bin/ceas.rs`, `user/src/bin/lansator.rs`, `kernel/src/main.rs` (test), `kernel/Cargo.toml`,
`tests/scenarios.txt`, `tests/disk/ceas/`, `tools/before-ceas.sh` (serverul SNTP de test al lui `ora`),
`tests/screens/ceas.png`, `user/README.md`.

## Test
Scenariul `ceas`: calendarele pe decembrie, aprilie și mai 2026 (rândurile zilelor și sărbătorile, cu Paștele pe 12
aprilie și Rusaliile pe 31 mai), Paștele pe 2025 / 2026 / 2027 (20 aprilie, 12 aprilie, 2 mai), o lună greșită
refuzată, alarme din terminal (ora 25 refuzată, listă, ștergere), ora din rețea de la serverul de test (14:00:00 EET),
apoi fereastra cu o alarmă pusă pe minutul de acum: sună, Esc o oprește, Esc închide.

## Riscuri
- Alarmele sună doar cât fereastra Ceas e deschisă (nu există încă un serviciu în fundal); următorul pas firesc ar fi
  ca desktopul să le citească și el.
- Fără sunet: placa de sunet nu are încă driver (coada #22). Alarma e doar vizuală.
- Regula Paștelui e valabilă pentru 1900–2099 (diferența dintre calendare e calculată, dar comanda acceptă doar acești ani).

## Surse
Doar idei: aplicațiile de ceas / calendar / alarmă de pe telefoane și desktop. Regula Paștelui: computus-ul iulian
clasic (descris, de exemplu, de Meeus), ora de vară după regula UE, sărbătorile după Codul muncii. Cod scris de la zero.
