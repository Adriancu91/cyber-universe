# P6-TUF-58 — Panoul: exportul jurnalului de comenzi și al notificărilor (coada #56 a laboratorului TUF)

## Scop
Ce s-a apăsat în panou (jurnalul butoanelor) și ce a anunțat panoul (notificările) se pot păstra într-un fișier text:
de pe telefon / laptop cu un clic sau pe TUF din terminal.

## Pași
1. `panou.py`: `Notices.all()` (toate cele 50 păstrate) și `export_text(ce, comenzi, notificari)` — un antet,
   apoi secțiunile „Jurnalul de comenzi” și „Notificări”, cele vechi primele, adresele ascunse (`redact`).
2. `GET /export.txt?ce=toate|comenzi|notificari` (descărcare, `Content-Disposition: attachment`); altceva = 400.
   Jurnalul butoanelor se citește din fișierul lui chiar dacă butoanele sunt oprite (`Panel.command_journal`).
3. Pagina: legătura „Descarcă toate notificările (fișier text)” în lista clopoțelului și „Export comenzi + notificări”
   în fila Jurnale, lângă „Descarcă” (care rămâne pentru jurnalul filtrat).
4. Linia de comandă: `panou.py --exporta FISIER [--ce …]` scrie fișierul și iese (nu pornește serverul).

## Fișiere
`tools/panou/{panou.py,pagina/index.html,test_panou.py,README.md}`.

## Test
`test_panou.py`: `test_export` (ordinea, adresele ascunse, cele trei feluri, mesajele pentru liste goale,
descărcarea HTTP cu numele fișierului, 400 pentru `ce` greșit, `--exporta` din linia de comandă) și legăturile
din pagină. Toate cele 50 de teste ale panoului trec, plus `test_copii`, `test_sinc`, `test_sanatate`.
Verificat și în browser pe un panou de probă (cu HOME separat, fără să ating notificările reale).

## Riscuri
- Notificările păstrate sunt doar ultimele 50 (cât ține panoul); jurnalul butoanelor e citit din coada fișierului.
- Exportul nu trimite nimic din TUF: fișierul ajunge doar în browserul care l-a cerut.

## Surse
Idee proprie (exportul jurnalelor ca text, obișnuit în orice panou de administrare); cod scris de la zero.
