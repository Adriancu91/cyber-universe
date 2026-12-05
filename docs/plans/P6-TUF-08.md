# P6-TUF-08 — Revenire la versiunea anterioară, aleasă de Adrian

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

## Răspunsul centrului (5 dec, 09:35) și ce s-a făcut
**Varianta A**, `limine.conf` neatins; B nu. Comanda e 🔴: refuzată cât placa poate fi ocupată.
- `revenire::swap_refused` refuză când:
  - pe stick e `laborator-ocupat.txt` care nu începe cu LIBER (centrul a scris „`laborator-ocupat` ≠ LIBER”; OS-ul nu
    vede discul Windows, deci se uită la o copie pe stick, dacă există);
  - pe stick e `auto/teste.txt` (o listă de teste a centrului);
  - o versiune nouă e în încercare (`boot/incercare.txt`; revenirea ei automată decide).
- `revenire::swap_with_old`: nucleul, initrd și VERSIUNE își schimbă locul cu cele din `boot/vechi/`. Fiecare e scris
  `.nou` și citit înapoi înainte să se înlocuiască ceva; VERSIUNE e ultima. Povestea merge în `boot/revenit.txt` și în
  raportul pe stick (ca la revenirea automată).
- Shell: `porneste vechi`; `porneste` fără argumente arată și cele două versiuni. Nu e pe lista albă a listei automate
  / a agentului (testul din `auto.rs` verifică refuzul).
- „Despre sistem”: butonul „Versiunea anterioara” (`v` de două ori) rulează `porneste vechi` într-un shell propriu și
  arată răspunsul; anunțul „repornire necesară” apare singur (P6-TUF-07).
- Ramura conține `wip/tuf-repornire` (deci și jurnale + despre).

Test făcut: scenariul `revenire-aleasa` (stickul de test, `snapshot=on`): o versiune „de acum” (nucleu 300 KiB) și una
de rezervă → `v v` → schimbate, verificate octet cu octet, se cere repornire → cu `auto/teste.txt` pe stick: refuzat,
nimic schimbat → `v v` → totul identic ca la început.
