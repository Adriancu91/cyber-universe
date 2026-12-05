# P6-TUF-28 — Seif pentru parole și chei (coada #26 a Laboratorului TUF) — DOAR PLAN

Codul pornește doar după „da”-ul lui Adrian.

## Ce există deja
- **Fișierele secrete** de pe stick (`github.token`, `claude.key`, `claude.cheie`, `remote.cheie`) sunt **invizibile pentru programele** care nu le cer anume (P6-23), iar cheile canalului live le citește doar nucleul (P6-113).
- Problema: **pe stick ele sunt text simplu.** Oricine ia stickul și îl pune în alt calculator le citește.
- Criptografia avem deja în `crypto/`: ChaCha20-Poly1305 (AEAD), HKDF, HMAC, SHA-256, X25519.

## Scop
Un **seif**: un singur fișier criptat pe stick, deschis cu o parolă pe care o știe doar Adrian.
- Cheile și token-urile stau doar acolo.
- Programele le primesc tot prin `SYS_SECRET`, ca azi, fără să afle parola și fără să vadă restul seifului.
- Un stick pierdut nu mai dă nimic.

## Pași
1. **Formatul** `seif.cus` (pe stick):
   - antet: versiune, sare de 16 octeți, parametrii funcției de derivare;
   - corp: ChaCha20-Poly1305 al unei liste `nume → valoare`, cu nonce nou la fiecare scriere.
   - Orice bit schimbat e prins de Poly1305: seiful refuză să se deschidă, cu mesaj clar.
2. **Derivarea cheii din parolă:** **Argon2id** (RFC 9106), care e lent și cere multă memorie, ca ghicirea parolei să fie scumpă.
   - Parametri propuși: 64 MiB, 3 treceri, adică ~1 s pe TUF.
   - Cod nou în `crypto/`: Argon2id și BLAKE2b (RFC 7693), de care are nevoie. Ambele se testează cu vectorii din RFC-uri.
3. **Deschiderea:** la pornire, dacă `seif.cus` există, desktopul arată o fereastră de parolă (o singură dată).
   - Cheia derivată rămâne **doar în memoria nucleului**: niciodată în programe, niciodată pe disc.
   - `seif inchide` și setarea „închide după N minute fără activitate” o șterg din memorie (suprascrisă cu zero).
4. **Folosirea:** `SYS_SECRET` caută întâi în seif, apoi în fișierele vechi (perioada de trecere). Regulile de acces de azi rămân neschimbate.
5. **Mutarea:** `seif importa` mută fișierele text de azi în seif, apoi le suprascrie cu zero și le șterge, după ce citirea din seif e verificată.
   - `seif lista` arată doar numele, niciodată valorile.
   - `seif schimba-parola` re-criptează seiful.
6. **Pornirile fără om** (testele automate de pe placă, `auto/teste.txt`, agentul) nu au cine să scrie parola. Variante, **Adrian alege**:
   - (a) un **token separat, cu drepturi minime** (doar „Contents” al hub-ului, care expiră des), lăsat în clar, pentru rapoartele automate; tot restul doar în seif;
   - (b) seiful deschis și de un al doilea fișier-cheie, pe care Adrian îl pune pe stick doar pentru sesiunile automate și îl scoate după;
   - (c) fără rapoarte automate cât seiful e închis.
   - Propunere: (a).

## Fișiere
- `crypto/src/blake2b.rs`, `crypto/src/argon2.rs` (noi, cu vectorii RFC);
- `kernel/src/seif.rs` (nou): deschidere, închidere, căutare;
- `kernel/src/proc/rights.rs`: `SYS_SECRET` citește din seif;
- `user/src/bin/seif.rs` (nou): `creeaza`, `importa`, `lista`, `schimba-parola`, `inchide`;
- `user/src/bin/desktop.rs`: fereastra de parolă;
- `docs/specs/SEIF.md`: formatul.

## Test
- **Pe calculatorul de lucru:** vectorii RFC 7693 (BLAKE2b) și RFC 9106 (Argon2id); ChaCha20-Poly1305 are deja vectorii RFC 8439.
- **QEMU:**
  1. `seif creeaza` cu o parolă de test (din fișierele de probă ale testului, nu o parolă reală), apoi `importa` un token de probă: fișierul text dispare, programul care îl cere primește aceeași valoare;
  2. parolă greșită: refuz; apoi una corectă: deschis;
  3. un octet schimbat în `seif.cus`: refuz clar, nimic citit;
  4. un program care nu cere secretul nu vede nimic; `seif lista` nu arată valori;
  5. după `seif inchide`, `SYS_SECRET` nu mai dă nimic, iar memoria nucleului pentru cheie e zero (verificat de testul din nucleu);
  6. `schimba-parola`: vechea nu mai merge, noua da;
  7. captura ferestrei de parolă.

## Riscuri
- **Parola uitată** înseamnă seif pierdut. Token-urile și cheile se pot face din nou pe GitHub sau la Anthropic, deci nu e o pierdere de date, doar de timp. Mesajul o spune clar la creare.
- **Tastatura la pornire:** aranjamentul tastaturii trebuie să fie cel corect înainte de fereastra de parolă (setarea există, P4-12). Parola se poate și arăta cu o tastă.
- **Memoria:** cheia în nucleu poate fi citită de cineva cu acces fizic la RAM, dar asta e în afara scopului. Se șterge la închidere și la oprire.
- **Pornirile fără om:** vezi pasul 6.

## Întrebări pentru Adrian
1. Pentru testele automate fără tine: varianta (a), (b) sau (c) din pasul 6? Propunerea e (a).

## Decizii (Adrian, 5 dec 11:49)

- Varianta (a): un token separat, cu drepturi minime (doar rapoartele în hub), ținut în afara seifului.

## Stare
- **Pasul 1 (5 dec), în `crypto/`:** BLAKE2b și Argon2id, verificate cu vectorii RFC 7693 / 9106 și cu trei seturi de parametri față de libargon2.
- **Pasul 2 (5 dec):** nucleul seifului și programul `seif`.
  - `kernel/src/seif.rs` și `SYS_SEIF` 51. Formatul e în `docs/specs/SEIF.md`.
  - Un secret care stă doar în seif se deschide și se citește prin calea lui, ca înainte, după ce programul l-a cerut.
  - Comenzile: `seif stare | creeaza | deschide | inchide | importa | lista | schimba-parola`.
  - Testul QEMU `seif`:
    - creare și import: fișierul text dispare, valoarea vine din seif, iar `seif.cus` nu are tokenul în clar;
    - `cat` fără cerere nu vede secretul;
    - lista arată doar numele;
    - după închidere memoria e ștearsă;
    - parola greșită și un octet schimbat sunt refuzate;
    - după schimbarea parolei, parola veche nu mai merge și cea nouă merge.
- **Pasul 3 (5 dec):** fereastra de parolă și închiderea singură.
  - `seif fereastra`: literele apar ca `*`; Tab sau butonul „Arată” le arată. Enter deschide, Esc („Mai târziu”) închide fereastra. O parolă greșită golește câmpul și cere din nou.
  - Desktopul o pornește singur, o dată, când există un seif închis.
  - `seif inchide-dupa <minute>` (0 = niciodată) se salvează în setări (`seif_inchide_dupa`) și se aplică la fiecare deschidere. Nucleul închide seiful nefolosit la prima întrebare după limită. Desktopul întreabă la 30 s, deci cheia se șterge din memorie la cel mult 30 s după limită.
  - Testul QEMU `seif` verifică în plus:
    - setarea și limita;
    - închiderea singură;
    - fereastra: parola greșită e refuzată și fereastra rămâne, parola bună deschide seiful (scrisă cu Tab, ca să se vadă);
    - fereastra nu apare când seiful e deschis;
    - desktopul pornește fereastra, iar Esc o închide fără să deschidă seiful;
    - captura `tests/screens/seif.png`.
- **Rămâne:** nucleul să citească și el secretele din seif. Azi le citește doar din fișiere; tokenul pentru pornirile fără om rămâne oricum în afara seifului.

## Surse
- RFC 9106 (Argon2), RFC 7693 (BLAKE2), RFC 8439 (ChaCha20-Poly1305).
- Idei din documentația publică a seifurilor de parole (KeePassXC: KDBX cu Argon2; `pass`). Codul e al nostru.
