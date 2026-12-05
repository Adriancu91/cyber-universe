# P6-TUF-42 — teste de stres pentru uneltele noi (coada #40)

## Scop
Uneltele noi (setări, gestionarul de pornire, seiful, sincronizarea) încercate cu nume ciudate, fișiere mari și
disc plin, în QEMU. Ce se strică se repară în aceeași sarcină.

## Ce încearcă scenariul QEMU `stres` (`wip/tuf-stres`)
1. **Nume:**
   - spații, diacritice (și majuscule), un nume de 200 de caractere, emoji, punct la început, spații la capete;
   - 12 dosare unul în altul și redenumirea unui nume lung;
   - două nume care diferă doar prin majuscule înseamnă același fișier pe FAT32.
2. **Un fișier de 8 MiB**, scris și citit înapoi pe bucăți, cu SHA-256 comparat.
3. **Un fișier de setări de peste 3 KiB** (aplicațiile citesc 2 KiB):
   - nucleul (`servicii`) păstrează toate rândurile;
   - Setări refuză să salveze, în loc să taie fișierul.
4. **Disc plin** (umplut până la ultimul cluster):
   - `servicii` refuză, iar fișierul de setări rămâne exact cum era;
   - seiful refuză o intrare nouă și nu o mai ține nici în memorie, nu lasă `seif.cus.nou`, se redeschide cu intrările vechi;
   - după eliberare, totul merge din nou.

## Ce s-a reparat
- **`servicii` (nucleu) și `settings::save` (aplicații):** fișierul se scria după ce cel vechi era șters, deci un disc
  plin putea lăsa setările pe jumătate sau deloc. Acum textul nou merge întâi în `settings.toml.nou` și înlocuiește
  fișierul doar când e scris întreg.
- **`settings::read` (aplicații):** un fișier mai mare decât bufferul era tăiat în tăcere, iar următoarea salvare pierdea
  rândurile de la sfârșit. Acum citirea întoarce doar rânduri întregi, iar `save` refuză cu „fișierul de setări e prea
  mare pentru acest program” (codul -28).
- **Seiful:** o intrare care nu se putea salva rămânea în memorie, deci se vedea fără să fie pe disc, iar o scriere
  scurtă lăsa `seif.cus.nou`. Acum totul revine la starea dinainte.

## Sincronizarea
Pe `wip/tuf-sinc`, `test_sinc.py` primește aceleași încercări pe partea de pe TUF: nume ciudate, fișiere goale, un
fișier de câțiva MiB pe multe bucăți, sute de fișiere.

## Test
QEMU `stres` TRECUT. Regresii: seif, setari, servicii, prima-pornire, putere.

## Surse
Cod scris de la zero.
