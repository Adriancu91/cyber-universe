# P6-TUF-78 — Ajutor vocal: DOAR PLAN (coada #77 a Laboratorului TUF)

Starea: plan, nimic implementat. Leagă sunetul (HDA, #22; înregistrarea, #59 / P6-TUF-61), Kronos (#71 / P6-TUF-72:
`kronos intreaba`) și ajutorul (#31, #69).

## Scop
Să poți spune calculatorului câteva lucruri („deschide fișierele”, „ce oră e”, „ajutor setări”) și să-ți răspundă cu
voce, totul local: nimic nu pleacă din calculator, microfonul ascultă doar cât ții apăsat.

## Ce e mare și ce nu
- **Recunoașterea vorbirii libere** (orice propoziție) cere un model acustic antrenat pe ore de vorbire românească.
  De la zero înseamnă: date (un corpus deschis, de ex. Common Voice ro, licență CC0), antrenare pe placa video,
  un model de 5–20 milioane de parametri, rulare int8 în OS. Este un proiect separat, cu durata lui.
- **Câteva zeci de comenzi** spuse de același om se pot recunoaște fără model mare: trăsături MFCC + comparare cu
  modele înregistrate (DTW). Cod mic, merge pe procesor, se poate testa în QEMU.
- **Vocea care răspunde** (citirea unui text): un sintetizator cu formanți; româna se scrie aproape cum se citește,
  deci regulile literă → sunet sunt scurte. Sună robotic, dar se înțelege.

## Pași propuși (fiecare = o sarcină a laboratorului)
- **V0 — Ascultă cât ții apăsat.** O tastă (de ex. F12 ținută) sau un buton pe bară: înregistrare în memorie
  (din `inregistrare`), 16 kHz mono, oprire la eliberare sau după 1 s de liniște (prag de energie). Indicator vizibil
  cât timp microfonul e deschis.
- **V1 — Comenzi (vocabular mic).** `voce` cu: FFT, banc de filtre mel, MFCC; DTW față de 3 exemple pe cuvânt;
  o fereastră „Învață vocea mea” (spui fiecare cuvânt de 3 ori). Vreo 30 de cuvinte: deschide, închide, fișiere,
  setări, ajutor, caută, ora, da, nu, cifrele, „întreabă”. Comanda recunoscută trece prin aceeași listă ca agentul
  (`auto.rs::allowed` / lansatorul), deci nu poate face nimic ce nu poți face din meniu.
- **V2 — Vocea OS-ului.** `spune <text>`: reguli literă → fonem pentru română (diacritice, „ce/ci”, „che/chi”,
  „ge/gi”), sinteză cu formanți (sursă glotală + 3–5 rezonatori), ieșire prin HDA. Răspunsurile Ajutorului și ale
  ceasului pot fi citite.
- **V3 — Kronos.** „Întreabă …” + text dictat ar avea nevoie de V4; până atunci, „întreabă” deschide Kronos cu
  întrebarea scrisă, iar răspunsul lui se citește cu V2.
- **V4 — Vorbire liberă (proiect separat, doar dacă centrul vrea).** Corpusul, antrenarea unui model CTC mic pe
  TUF (aceeași infrastructură ca antrenarea Kronos), rularea int8 în OS.

## Test
- V1 fără microfon real: `voce recunoaste <fisier.wav>` pe fișiere de test. Ca să nu depindem de înregistrări
  făcute de Adrian, testele pot folosi vocea sintetizată de V2 (același cuvânt, câteva viteze și înălțimi).
- Unități: MFCC pe sinusoide cunoscute; DTW pe secvențe întinse în timp; regulile literă → fonem pe liste de cuvinte.
- V0 și V2 în QEMU cu placa HDA emulată (ca `inregistrare` și `player`); pe placa reală, doar după testul sunetului.

## Riscuri
- Intrarea HDA nu a fost încercată pe placa reală (doar QEMU).
- DTW e bun pentru o singură voce și puține cuvinte (~90% la un vorbitor); zgomotul din cameră îl strică.
- V4 e mare: date, timp de antrenare, memorie; nu se începe fără decizia centrului.

## Întrebări pentru centru
1. Mergem pe V0 → V2 (comenzi + voce sintetizată), fără vorbire liberă deocamdată?
2. Tasta de vorbit: F12 ținută sau un buton pe bară (sau amândouă)?
3. V4 intră vreodată în coadă? (cere corpus și ore de antrenare pe TUF)

## Surse (doar idei)
Literatura publică despre MFCC și DTW (recunoașterea cuvintelor izolate), sinteza cu formanți (modelul sursă-filtru),
CTC. Cod propriu; niciun cod de la alte proiecte.
