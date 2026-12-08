# Lucru automat (sarcina programată) și reluare după blocaje

Adus la zi la curățenia C-191 (8 dec 2026); versiunea veche: `docs/arhiva/2026-12-08/SCHEDULE.md`.

## Cum curge munca
- **O singură sarcină programată**, în cloud, **la 2 ore, la :35** (ora României), fără Adrian. Textul ei e în hub:
  `sedinta/2026-12-08/SARCINI-PROGRAMATE.md` §1 (aprobat de Adrian la repornirea din 8 dec, 12:02). Orarul tuturor
  proiectelor: `RESURSE.md` din hub. Sarcina „a doua pornire pe oră (:10)” rămâne oprită (SG-4).
- Fiecare sesiune: hub-ul (semnul `in-lucru`, comenzile, predările) → dacă are de lucru → **o sarcină întreagă** din
  „Coada” din `docs/TASKS.md` → `docs/STATE.md` rescris + jurnalul → un singur commit în hub. Fără lucru: „Nimic nou.”,
  niciun commit nicăieri.
- Repo-ul și hub-ul sunt singura „memorie” între sesiuni.

## Sesiuni cu Adrian prezent
Adrian deschide Claude în proiect și scrie ce vrea; regulile din `CLAUDE.md` rămân aceleași.

## Când sesiunea se oprește la mijloc (eroare, restart, limită de timp)
- Munca neterminată e pe ramura `wip/<ID>`, iar sarcina e marcată `[~]`.
- Sesiunea următoare: dacă găsește o sarcină `[~]`, verifică ramura `wip/` și o continuă, nu o ia de la zero.
- Dacă `main` nu se construiește sau CI-ul e roșu: prima prioritate e repararea lui.
- Semnul `in-lucru/cyber-universe.md` rămas `ocupat` mai vechi de 3 ore se consideră liber.

## Când e nevoie de o acțiune fizică sau de „da”-ul lui Adrian
Exemple: proba pe workstation, stick-ul, BIOS-ul, formatarea unui disc. Claude nu le poate face singur: le pregătește
(cod oprit implicit, SIMULARE, QEMU), le notează în starea din hub la „Blocaje / nevoie de Adrian” și trece mai departe.
Probele pe placă le pornește doar centrul de comandă.

## Oprire de siguranță
- Aceeași sarcină neterminată trei sesiuni la rând → `BLOCAT` în `docs/TASKS.md` și în `docs/BLOCKERS.md`; se ia următoarea.
- Dacă nu mai e nicio sarcină independentă: rezumat clar în `docs/STATE.md` și oprire.
