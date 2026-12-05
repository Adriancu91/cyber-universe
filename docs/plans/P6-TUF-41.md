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

## Stare
- **5 dec:** planul (acesta). Codul începe după răspunsurile centrului. Între timp lucrez la #40 și la lotul #41–#48.
