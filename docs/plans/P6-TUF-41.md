# P6-TUF-41 — Copii de rezervă (coada #39 a laboratorului TUF, O2) — PLAN

> Ramura `wip/tuf-copii`, plecată din `wip/tuf-pornire`. Coada cere „plan întâi”. Codul începe după ce centrul citește
> planul și răspunde la întrebările de la sfârșit.

## Scop
Un dosar ales (sau câteva) se copiază, la ore stabilite, într-o **arhivă verificată**:
- pe stick: `/usb/copii/`;
- și / sau pe TUF: `~/CyberCopii/`, prin canalul rapid al panoului (ca sincronizarea, P6-TUF-35).

O copie se poate pune la loc oricând, întreagă sau un singur fișier. Nimic nu se suprascrie fără coș.

## Ce există deja
- Cititorul de arhive ustar (`kernel/src/fs/tar.rs`, pentru initrd și module).
- SHA-256, HMAC, ChaCha20-Poly1305 în `crypto/`.
- FAT32 cu scriere pe stickul marcat `cyber.rw`; coșul `/usb/.cos`.
- Canalul rapid spre `panou.py`, criptat (P6-TUF-35).
- Regula „placa ocupată” (`panou::busy`).
- Gestionarul de pornire (P6-TUF-40): copiile programate devin un serviciu `copii` acolo.

## Forma unei copii
- **Arhivă ustar** (`copie-<nume>-AAAALLZZ-HHMM.tar`): se deschide și pe Windows (7-Zip) sau pe Linux (`tar`), deci
  nu depinde de OS-ul nostru.
- **În arhivă, primul fișier e `CUPRINS.txt`:** pentru fiecare fișier calea, mărimea și SHA-256, plus suma întregului
  cuprins. Ultimul fișier e `GATA.txt`: o arhivă fără el e neterminată și nu se folosește la punerea la loc.
- **Scriitorul ustar e nou**, în `kernel/src/fs/tar.rs` (de la zero, după descrierea POSIX). Scrie în bucăți, deci un
  dosar mare nu trebuie ținut întreg în memorie.
- **Pe TUF arhiva e criptată** (ChaCha20-Poly1305 pe bucăți de 256 KiB, cu cheie proprie `copii.cheie`). Pe stick nu e
  criptată (stickul e al lui Adrian), dar poate fi, dacă centrul vrea (întrebarea 3).

## Verificarea
1. După scriere, arhiva se citește înapoi de pe stick și fiecare fișier se compară cu suma din `CUPRINS.txt`.
2. Abia apoi primește numele final (până atunci e `.tar.nou`).
3. Pe TUF, `panou.py` verifică la fel la primire și răspunde cu suma întregii arhive. OS-ul o compară cu a lui.
4. **O dată pe săptămână, o „probă de punere la loc”:** cea mai nouă copie se desface într-un dosar temporar și se
   compară cu sumele. Rezultatul ajunge în Jurnale și, pe TUF, ca notificare în panou (P6-TUF-38) dacă pică.

## Programarea
- Fișierul `/usb/config/copii.toml`: dosarele, unde (stick / TUF / amândouă), la cât timp (ore) sau la ce oră, câte
  copii se păstrează.
- O copie nu pornește cât placa e ocupată și nici în primele 5 minute după pornire. Una ratată se face la prima ocazie.
- **Păstrarea:** ultimele N copii (implicit 7), plus cea mai veche din fiecare săptămână, până la 4 săptămâni. Ce iese
  din listă merge în coș, nu se șterge direct.

## Discul plin
- Înainte de copie se socotește mărimea. Dacă spațiul liber (minus 64 MiB rezervă) nu ajunge, copia nu începe și apare
  un avertisment (în Jurnale și în panou).
- O scriere care eșuează la jumătate lasă doar `.tar.nou`, șters la runda următoare. Copiile bune rămân.

## Unde se vede
- **Aplicația nouă `copii`** (fereastră):
  - lista copiilor (când, cât, verificată sau nu);
  - butonul „Fă o copie acum”;
  - „Pune la loc…”: alegi copia, apoi totul sau un fișier, iar ce se înlocuiește merge întâi în coș 🟡.
  - Pagină în Ajutor (#31), intrare în lansator.
- **În shell:** `copii acum`, `copii lista`, `copii verifica <arhiva>`, `copii pune-la-loc <arhiva> [fisier]`.
- **În panou** (fila Sincronizare sau una nouă): ultimele copii primite pe TUF și proba săptămânală.

## Siguranța
- Cheie separată `copii.cheie` (nu cea a sincronizării). Se mută în seif (#26) când seiful e pe aceeași ramură.
- Căile dintr-o arhivă pusă la loc se verifică: fără `..`, fără căi absolute, doar în dosarul ales.
- Seiful (`/usb/seif`) **nu** intră implicit în copii. E deja criptat, dar o copie a lui pe TUF ar fi încă un loc de
  păstrat (întrebarea 2).

## Test
- **QEMU `copii`:**
  - o copie a unui dosar de test (fișiere mici, unul de 1 MiB, nume cu spații și diacritice, dosare adânci);
  - verificarea trece, iar un octet stricat în arhivă e prins;
  - punerea la loc a unui fișier, cu cel vechi în coș;
  - păstrarea (8 copii devin 7, a 8-a în coș);
  - stickul „plin”: copia nu începe;
  - o arhivă fără `GATA.txt` refuzată la punerea la loc.
- **Pe TUF:** `test_copii.py` (primirea criptată, verificarea, refuzul cheii greșite), plus scenariul QEMU cu
  `panou.py --test-copii`.
- **În afara OS-ului:** arhiva de pe stick se deschide cu `tar -tf` pe Linux. Verific asta în `tools/after-copii.sh`.

## Riscuri
- **Viteza FAT32 pe stick:** o copie mare durează. Prima e întreagă; dacă centrul vrea, mai târziu pot fi copii doar
  cu ce s-a schimbat (întrebarea 4).
- **Memoria:** scriitorul lucrează pe bucăți, deci nu ține arhiva în memorie.

## Întrebări pentru centru
1. Ce dosare intră implicit? Propunerea mea: `/usb/documente`, `/usb/config`, `/usb/sincron`. Fără `/usb/kronos`
   (modelele sunt mari și se pot lua din nou).
2. Seiful intră în copii? (E criptat cu parola lui Adrian.) Propunerea mea: doar pe stick, nu pe TUF.
3. Copiile de pe stick criptate și ele, sau doar cele de pe TUF?
4. La început doar copii întregi? Copiile cu „doar ce s-a schimbat” ar veni mai târziu, dacă e nevoie.

## Surse
Idei din documentația publică a uneltelor de copii de rezervă: rotația pe zile și săptămâni, verificarea după scriere,
proba de punere la loc. Formatul ustar e cel din POSIX. Codul e al nostru.

## Răspunsurile centrului (5 dec, 15:13)
1. Implicit: `/usb/documente`, `/usb/config`, `/usb/sincron`, fără modelele Kronos. **Excluse oricum s-ar configura:**
   dosarul `firmware/`, `claude.cheie*`, `github.token`, `cyber.rw`, orice `*.cheie`. Lista neagră e în cod, cu test.
2. Seiful intră doar în copiile de pe stick, nu pe TUF.
3. **Criptate amândouă** (stick și TUF), aceeași schemă ca la sincronizare, cu cheia proprie a copiilor în seif.
4. La început doar copii întregi.

## Treapta 1 — GATA (`wip/tuf-copii`): copiile de pe stick
- **`kernel/src/fs/tar.rs`:**
  - scriitor ustar (`header`, `padding`, `END`), cu nume lungi împărțite în prefix + nume;
  - cititor pe bucăți (`Scan`), deci arhiva nu stă niciodată întreagă în memorie.
- **`kernel/src/shell/copii.rs`:** `copii`, `copii acum`, `copii verifica <copie>`, `copii pune-la-loc <copie> [fisier]`, `copii cheie`.
- **Forma:** `/usb/copii/copie-AAAALLZZ-HHMMSS.cc`.
  - Antetul are 32 de octeți: `CYBCOPI1`, versiunea, mărimea bucății și 16 octeți aleatori.
  - Urmează bucăți de 256 KiB criptate ChaCha20-Poly1305, fiecare cu eticheta ei.
  - Cheia unei copii este HMAC(copii.cheie, „cyber-copii-1 cheie” ‖ cei 16 octeți aleatori).
  - Datele asociate sunt antetul și un octet „ultima bucată”, deci o copie tăiată e prinsă.
- **Cheia:**
  - întâi din seif, cât e deschis (`/usb/hub/copii.cheie` ca secret), altfel din fișierul `/usb/hub/copii.cheie`;
  - `copii cheie` o face o singură dată și nu o înlocuiește niciodată.
- **Verificarea:**
  - după scriere, copia se citește înapoi de pe stick și fiecare fișier se compară cu SHA-256 din `CUPRINS.txt`;
  - abia apoi pierde `.nou` din nume;
  - un fișier care se schimbă în timpul copiei o oprește.
- **Punerea la loc:**
  - întâi o verificare completă a copiei;
  - apoi fiecare fișier merge în `<fișier>.nou` și ia locul celui vechi doar dacă suma e bună;
  - cel vechi merge în `/usb/.cos/copii/<oră>/`;
  - căile cu `..`, absolute sau de pe lista neagră sunt refuzate.
- **Păstrarea:** cele mai noi 7, plus cea mai nouă din fiecare dintre cele 4 săptămâni dinainte (dacă săptămâna aceea nu are deja una păstrată). Restul merge în coș.
- **Disc plin:** dacă mărimea calculată plus 64 MiB rezervă nu încape, copia nu pornește.
- **`tools/copii-deschide.py <copie> <cheie>`** deschide o copie pe orice calculator (Linux sau Windows, cu Python și `cryptography`) și scrie `.tar`-ul simplu.
- **Teste:**
  - scenariul QEMU `copii` a TRECUT:
    - lista neagră, căile, setările, rotația, ustar pe bucăți;
    - copia făcută și verificată;
    - refuzate: octet stricat, copie tăiată, cheie greșită, fără GATA.txt, cale cu `..`;
    - un fișier pus la loc, apoi toate;
    - 8 copii devin 7;
    - pe disc plin, copia nu pornește.
  - `tools/after-copii.sh` deschide pe gazdă ultima copie de pe discul de test, cu `tar` și sumele, și verifică că o cheie greșită e refuzată.
  - Regresiile `seif`, `servicii` și `stres` au TRECUT.

## Treapta 2 — GATA: programarea
- **Serviciul nou `copii`** (pornit implicit, se poate opri din Setări > Pornire sau cu `servicii opreste copii`).
- Un fir de sistem se uită la fiecare 10 minute, prima dată la 5 minute după pornire.
- Face o copie doar dacă:
  - există cheia copiilor;
  - cea mai nouă copie are cel puțin `ore` ore (implicit 24, din `copii.toml`);
  - placa nu e ocupată.
- O copie ratată (OS-ul era oprit) se face la prima ocazie.
- O eroare nouă se scrie o singură dată în jurnal, nu la fiecare 10 minute.
- Testat în scenariul `copii` (`time_of`, `due`, `ore = ...`). Captura `servicii.png` are rândul nou.

## Treapta 3 — GATA (`wip/tuf-copii-tuf` = `wip/tuf-aplicatii` + `wip/tuf-copii`): copia pe TUF
- **Trimiterea:**
  - după copia de pe stick, OS-ul o trimite și panoului, cu `tuf = "nu"` în `copii.toml` rămâne doar pe stick;
  - adresa e cea a panoului, din `hub/panou.conf`;
  - pentru TUF se scrie o arhivă separată, fără `seif.cus`;
  - transportul: `POST /os/copii/bucata` (bucăți de 1 MiB, cu poziția și totalul), apoi `POST /os/copii/gata` (nume, mărime, SHA-256);
  - totul e semnat cu HMAC(copii.cheie, „cyber-copii-1 transport”).
- **Pe TUF (`tools/panou/copii.py`):**
  - bucățile vin doar în ordine;
  - la „gata” se verifică suma întregii copii, apoi copia se deschide și se verifică pe dinăuntru (CUPRINS, sume, GATA);
  - se refuză seiful, cheile, `firmware/` și căile cu `..`;
  - abia apoi copia primește numele în `~/CyberCopii/`;
  - răspunsul e suma SHA-256, pe care OS-ul o compară cu a lui;
  - păstrarea e aceeași regulă ca pe stick, cu `.cos/` pe TUF.
- **Proba săptămânală:** pe TUF, cea mai nouă copie se deschide și se verifică din nou. Dacă pică, apare o notificare în panou (P6-TUF-38).
- **În panou:** fila „Sincronizare și copii” are cardul „Copii de rezervă pe TUF”, cu lista și proba.
- **Când TUF nu primește copia** (panoul oprit, cheie străină), copia de pe stick rămâne. Rândul spune „pe TUF: NU (motiv)”, iar jurnalul are un avertisment.
- **Cheia:** `os-qemu.sh pregateste` face `copii.cheie` pentru OS-ul din QEMU și pentru panou.
- **Teste:**
  - `test_copii.py` 9/9: forma, refuzurile, rotația (aceeași ca în nucleu), primirea pe HTTP, proba;
  - scenariul QEMU `copii-tuf` a TRECUT: 3 copii trimise și verificate, cea cu seif refuzată, `tuf = "nu"`, cheie străină refuzată;
  - `after-copii-tuf.sh`: pe TUF sunt 2 copii (testul păstrează 2), fără seif, iar cea veche e în coș;
  - regresiile `copii`, `aplicatii`, `panou`, `sinc` și `servicii` au TRECUT; `test_panou` și `test_sinc` OK.

## Treapta 4 (partea din OS) — GATA
- **Aplicația `copii`** (`user/src/bin/copii.rs`):
  - lista copiilor, cele mai noi primele, cu data și mărimea;
  - butoanele „Fă o copie acum”, „Verifică” și „Pune la loc tot”; ultimul cere „Sigur?” și abia la a doua apăsare face ceva;
  - fiecare buton deschide un terminal care rulează comanda `copii …`, deci se vede tot ce scrie nucleul;
  - Sus / Jos sau clic alege o copie, `r` recitește lista, Esc închide; `copii lista` merge fără fereastră.
- **Pagina din Ajutor:** `boot/initrd/ajutor/copii.txt`.
- **Test:** în scenariul `copii`, fereastra se deschide cu 7 copii (captura `tests/screens/copii.png`) și se închide cu Esc. Scenariul `ajutor` a TRECUT.

## Stare
- **5 dec:** planul.
- **5 dec, după răspunsuri:** treptele 1–4 sunt gata. Ramurile sunt `wip/tuf-copii` (OS) și `wip/tuf-copii-tuf` (OS + panou).
