# P6-TUF-08 — Revenire la versiunea anterioară, aleasă de Adrian (PLAN, de citit de centru înainte de cod)

> Coada laboratorului TUF, unealta #6 (`laborator-tuf/COADA-UNELTE.md`, ideea #5 din `idei-ubuntu.md`: „ultimele 2 OS
> pe stick, alegere la pornire”). Ramura `wip/tuf-revenire`. Atinge pornirea stickului real, deci întâi planul.

## Ce există deja
- `actualizeaza` păstrează versiunea de dinainte în `boot/vechi/` (nucleu, initrd, VERSIUNE).
- Revenirea **automată** (P6-50): dacă versiunea nouă nu se confirmă în 5 minute, la pornirea următoare se pune la loc
  cea veche.
- Revenirea **la cerere** există doar în ciclul de test (`revenire::return_to_old`, P6-75), nu ca o comandă.
- Ce lipsește: Adrian nu poate alege singur „pornește versiunea de dinainte”, iar după o revenire versiunea nouă se
  pierde (nu mai sunt două pe stick).

## Varianta A (propunerea laboratorului): alegerea din OS, fără să schimb meniul de pornire
- **Comanda `porneste vechi`** (și un buton în „Despre sistem”, „Pornește versiunea anterioară”, care cere a doua
  apăsare): schimbă între ele versiunea de acum și cea din `boot/vechi/`. Fiecare fișier e scris ca `.nou`, citit înapoi
  și abia apoi pus pe loc, ca la `put_back`. Apoi cere repornirea (bara galbenă de la P6-TUF-07).
- Pe stick rămân **mereu două versiuni**; a doua comandă `porneste vechi` duce înapoi la cea nouă.
- `porneste` fără argumente arată și cele două versiuni (de acum și cea de rezervă).
- **Nu se schimbă** `limine.conf`, garda Windows (P6-102) sau revenirea automată (P6-50).
- Limită: dacă versiunea de acum nu ajunge până la shell, alegerea din OS nu e posibilă. Acolo rămâne revenirea
  automată, care există deja.

## Varianta B: alegerea în meniul de pornire (Limine)
- O intrare nouă în `limine.conf`, „Cyber Universe OS (versiunea anterioară)”, cu `boot/vechi/kernel` + `initrd.tar`.
- **Schimbă pornirea:** azi `timeout: 0` (meniul nu apare). Ca Adrian să poată alege, meniul ar trebui să apară 3
  secunde la fiecare pornire. Mai trebuie:
  - să mut intrarea Windows pe poziția 3 (comutatorul `porneste` o caută după nume, deci merge);
  - ca OS-ul să scrie intrarea doar când `boot/vechi/` există (altfel Limine dă eroare dacă e aleasă).
- Riscul e mai mare: orice greșeală în `limine.conf` oprește pornirea de pe stick.

## Test (pentru varianta A)
Scenariul QEMU `revenire-aleasa` pe stickul de test (scriere, `snapshot=on`): `boot/vechi/` cu o versiune inventată →
`porneste vechi` → fișierele sunt schimbate între ele (citite înapoi identic), VERSIUNE e cea veche, iar anunțul
„repornire necesară” apare → a doua oară `porneste vechi` → totul e ca la început.

## Surse (clean-room)
Comportamentul observat al „Revenire la versiunea anterioară” din Windows (Setări → Recuperare) și al intrărilor vechi
de nucleu din meniul GRUB din Ubuntu (doar ideea, fără cod); ideea #5 din `laborator-tuf/idei-ubuntu.md`; Limine
CONFIG.md pentru varianta B.
