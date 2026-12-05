# P6-TUF-25 — Actualizări automate (coada #23 a Laboratorului TUF) — DOAR PLAN

Codul pornește doar după „da”-ul lui Adrian (regula cozii pentru #23–#26).

## Ce există deja
- `actualizeaza` (P6-08, P6-50, P6-75):
  - ia ultimul Release `os-<N>` de pe GitHub prin HTTPS;
  - verifică fiecare fișier cu `SHA256SUMS`;
  - schimbă fișierele în siguranță (`.nou` → `.vechi`);
  - păstrează versiunea de acum în `boot/vechi/`;
  - pune `boot/incercare.txt`: prima pornire e o încercare. Dacă nu se confirmă în 5 minute, nucleul se întoarce singur la versiunea veche (`revenire.rs`).
- `/usb/actualizare-automata` pe stick: actualizare la fiecare pornire, fără nicio alegere.
- „Repornire necesară” (P6-TUF-07) și „Revenire” la versiunea veche din „Despre sistem” (P6-TUF-08).

Ce lipsește:
- **Semnătura:** azi încrederea vine doar din TLS-ul GitHub și din token. Un fișier schimbat pe server ar trece de `SHA256SUMS`, care vine de pe același server.
- **Felul actualizării:** nu se știe dacă e de securitate sau o versiune mare.
- **Alegerea lui Adrian:** nu poate spune ce se instalează singur și ce cere „da”.

## Scop
1. Reparațiile de securitate se instalează singure, la ora potrivită.
2. Versiunile mari se descarcă, dar se instalează doar după „da”.
3. Orice actualizare e semnată, iar OS-ul refuză ce nu e semnat de cheia proiectului.
4. Nu se poate trece la o versiune mai veche fără cererea explicită a lui Adrian.
5. Mecanismul de încercare și întoarcere rămâne neschimbat.

## Pași
1. **Manifestul versiunii.** Fiecare Release primește fișierul `ACTUALIZARE.toml` cu:
   - `versiune = 412` (număr crescător);
   - `fel = "securitate" | "mica" | "mare"`;
   - `minim = 400` (cea mai veche versiune din care se poate sări direct);
   - `note = "…"` (2–3 rânduri în română pentru Adrian).
   - Îl scrie CI-ul din eticheta commit-ului (de exemplu `[securitate]` în mesaj), sau sesiunea OS de mână.
2. **Semnătura.** CI-ul semnează `SHA256SUMS` și `ACTUALIZARE.toml` cu o cheie ECDSA P-256 și pune semnătura în `SHA256SUMS.sig`.
   - Verificarea ECDSA P-256 există deja în `crypto/` (pentru TLS). Nu e nevoie de cod criptografic nou.
   - Cheia publică intră în initrd (`/etc/cheie-actualizari.pub`), deci se schimbă doar printr-o actualizare semnată cu cheia veche (rotire).
   - `actualizeaza` refuză orice Release fără semnătură validă, cu mesaj clar, și scrie refuzul în raport.
3. **Politica**, în Setări → „Actualizări”, salvată în `config/actualizari.txt`:
   - `securitate = automat | intreaba` (implicit `automat`);
   - `mari = intreaba | oprit` (implicit `intreaba`);
   - `ora = 03:00` (fereastra de instalare);
   - `retea = oricare | doar-cablu`.
   - Fișierul vechi `/usb/actualizare-automata` devine echivalent cu „totul automat”, pentru compatibilitate.
4. **Verificarea periodică:** un fir de sistem întreabă GitHub la pornire și apoi la 24 de ore, cu așteptare crescătoare la erori.
   - Niciodată cât placa e ocupată de un test: aceeași regulă ca `swap_refused`, adică `laborator-ocupat.txt` ≠ LIBER, `auto/teste.txt` sau o versiune în încercare.
5. **Descărcarea în fundal** în `boot/nou/`, cu verificarea semnăturii și a sumelor. Locul de pe stick e verificat înainte.
   - O descărcare întreruptă se reia sau se șterge. Fișierele de pornire nu sunt atinse până la instalare.
6. **Instalarea:**
   - **securitate:** la fereastra de instalare, sau la următoarea repornire cerută de Adrian. Notificare pe desktop: „Reparație de securitate instalată, repornește când vrei”.
   - **mare:** o fereastră cu notele versiunii și butoanele „Instalează acum”, „Mai târziu”, „Sari peste versiunea asta”. Nimic fără clic.
   - Instalarea folosește schimbul existent (`boot/vechi/`, `incercare.txt`), deci o versiune care nu pornește se întoarce singură.
7. **Fără coborâre:** `versiune` mai mică decât cea de acum e refuzată. Excepțiile sunt doar `actualizeaza --versiune os-<N>` și butonul „Revenire” (P6-TUF-08), adică doar cererea lui Adrian.
8. **Raportul:** fiecare verificare, descărcare, instalare sau refuz merge în `raport/actualizare-<data>.txt` și, cu token, în hub (`rezultate/os-actualizari/`, ca acum).

## Fișiere
- `user/src/bin/actualizeaza.rs`: semnătura, manifestul, `--doar-descarca`, `--instaleaza-descarcata`.
- `kernel/src/revenire.rs`: firul de verificare periodică și regulile de „ocupat”.
- `user/src/bin/settings.rs`: panoul „Actualizări”.
- `user/src/bin/desktop.rs`: notificările.
- `.github/workflows/`: manifestul și semnătura. Cheia privată stă ca secret CI și nu intră niciodată în repo.
- `docs/plans/P6-TUF-25.md`, README-uri.

## Test
- **Pe calculatorul de lucru:** vectori de test pentru verificarea ECDSA P-256 din FIPS 186 / Wycheproof, pe care îi avem deja pentru TLS. Se verifică și cu o semnătură făcută de `openssl` pe un `SHA256SUMS` de probă.
- **QEMU**, cu serverul GitHub imitat care există deja în teste (`address` din `update.conf`):
  1. Release semnat de „securitate” cu politica `automat`: descărcat, instalat la repornire, încercarea confirmată.
  2. Release „mare” cu politica `intreaba`: descărcat. Nimic instalat fără clic; după clicul simulat, instalat.
  3. Semnătură stricată, sumă stricată, cheie străină: refuz cu mesaj, fișierele de pe stick neatinse (sume SHA-256 înainte și după).
  4. Versiune mai mică: refuzată. Cu `--versiune`: acceptată.
  5. Cu `auto/teste.txt` pe stick: nicio verificare, nicio descărcare.
  6. Descărcare întreruptă (serverul taie legătura): stickul pornește la fel; la reluare, se termină.
- Pe placa reală doar după ce Adrian spune „da”, cu o versiune de probă care nu schimbă nimic altceva (regula D-013: o singură schimbare pe Release).

## Riscuri
- **Cheia de semnare** e cea mai importantă bucată.
  - Dacă se pierde, actualizările se opresc până la o actualizare manuală, cu stickul scris de pe calculator.
  - Dacă e furată, cineva poate semna orice.
  - Propunere: cheia doar ca secret CI și o copie offline la Adrian. **Adrian decide.**
- **Stickul plin sau stricat în timpul descărcării:** fișierele de pornire nu sunt atinse înainte de verificare, deci stickul pornește oricum.
- **Rețeaua lentă sau scumpă:** „doar-cablu” și fereastra de oră.
- **Ceasul greșit:** nu se folosesc date în verificarea semnăturii, doar numărul versiunii.

## Întrebări pentru Adrian (înainte de cod)
1. Reparațiile de securitate să se instaleze singure (implicit), sau să ceară și ele „da”?
2. Cine ține cheia de semnare: doar CI-ul, sau și o copie la tine pe stick sau pe hârtie?

## Decizii (Adrian, 5 dec 11:49)

- Actualizările de securitate se instalează singure, dar **niciodată** în timpul unui test pe placă sau al unei antrenări
  (`laborator-ocupat` ≠ LIBER, `auto\teste.txt` pe stick sau o `lucrare` în curs). Versiunile mari cer „da” de la Adrian.
- Cheia de semnare: secret GitHub în CI (`CHEIE_SEMNARE_ACTUALIZARI`) + o copie **pe hârtie** la Adrian (nu pe stick).
  Unealta: `tools/cheie-actualizari.py nou`, rulat de Adrian pe TUF (decizia 12:26): PEM-ul direct în secret cu `gh secret set`, cele 64 de caractere doar pe ecran, o dată; cheia publică în
  `boot/initrd/etc/cheie-actualizari.pub`); `din-hartie` o reface.
- Pasul 1 făcut (`wip/tuf-actualizari`): `ACTUALIZARE.toml` + `SHA256SUMS.sig` verificate de `actualizeaza`; fără
  coborâre tăcută; `minim` respectat; CI scrie manifestul și semnează când are secretul. Până există cheia reală,
  OS-ul fără cheie verifică doar sumele (cu avertisment).

- Pasul 2 făcut: `actualizeaza --automat`, rulat de un fir de sistem la 5 minute după pornire și apoi o dată pe zi
  (după o eroare: 1 h, dublat până la 24 h). Nu rulează niciodată cât placa e ocupată (`update_refused`: regulile lui
  `swap_refused` plus o `lucrare` în curs). Instalează singur doar o reparație **semnată** cu `fel = "securitate"`; restul e
  doar anunțat în `<stick>/actualizare-disponibila.txt`. Fără cheie, nimic singur. Nu repornește singur.
  - Abateri de la plan: politica stă în setările obișnuite (`config/settings.toml`: `actualizari_securitate =
    "automat"|"intreaba"`, `actualizari_mari = "intreaba"|"oprit"`), nu într-un fișier separat. Descărcarea dinainte în
    `boot/nou/` a versiunilor mari nu e făcută: se descarcă la clic (cum e acum).
- Pasul 3 făcut: în Setări, panoul „Actualizări”, cu rândurile:
  - Versiune nouă, cu butonul „Sari”, care scrie `actualizare-sarita.txt`, iar verificarea zilnică nu o mai anunță;
  - Reparații de securitate: singure sau întreabă;
  - Versiuni mari și mici: anunțate sau oprit;
  - Instalează acum.
  Pe desktop, anunțul „Versiune nouă os-N (fel): clic = Setări > Actualizări” apare după anunțul de cădere și după cel de repornire.
  „Mai târziu” înseamnă să nu faci nimic: anunțul rămâne.
- **De pus în `.github/workflows/ci.yml` de centru sau de sesiunea OS** (tokenul laboratorului nu are dreptul `workflow`):
  pasul „Fișierele pentru Release (P6-07)” primește mediul de mai jos; fără el `release-files.sh` lucrează ca înainte
  (fără manifest și fără semnătură).

```yaml
        env:
          VERSIUNE_OS: ${{ github.run_number }}
          MESAJ_COMMIT: ${{ github.event.head_commit.message }}
          CHEIE_SEMNARE_ACTUALIZARI: ${{ secrets.CHEIE_SEMNARE_ACTUALIZARI }}
```

## Surse
- Ideile (nu codul) din documentația publică a actualizărilor A/B (Android, ChromeOS) și din The Update Framework (TUF, theupdateframework.io): semnături separate de server, fără coborâre, chei rotite.
- FIPS 186-4 (ECDSA). Codul e al nostru (`crypto/`).
