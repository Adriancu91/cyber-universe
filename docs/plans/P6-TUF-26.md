# P6-TUF-26 — Magazin de aplicații (coada #24 a Laboratorului TUF) — DOAR PLAN

Codul pornește doar după „da”-ul lui Adrian.

## Ce există deja
- **Managerul de module** (`kernel/src/modmgr/`, `docs/specs/MODULE.md`, apelul `SYS_MODULE`, programul `modules`):
  - pachete `.cum` (tar ustar + `module.toml`), instalate în `/disk/modules/<nume>/`;
  - dependențe, pornire și oprire.
- **Clientul HTTPS** (`user/src/https.rs`, TLS 1.3 al nostru) și SHA-256 (`crypto/`).
- **Lansatorul cu căutare** (P6-TUF-10) găsește aplicațiile instalate.

Ce lipsește: o față prietenoasă. Adrian nu ar trebui să știe ce e un `.cum`, cum se descarcă sau cum se instalează.

## Scop
O aplicație **„Magazin”** în care Adrian:
- vede aplicațiile disponibile pe categorii;
- caută după nume sau cuvânt;
- citește ce face fiecare și **ce drepturi cere** (#25);
- apasă „Instalează”, „Actualizează” sau „Șterge”.

Totul e verificat: doar pachete semnate de proiect, cu suma corectă.

## Pași
1. **Catalogul:** un fișier `catalog.toml` publicat ca Release într-un depozit al proiectului (propunere: `Adriancu91/cyber-magazin`), semnat ca actualizările (P6-TUF-25, `catalog.sig`). Pentru fiecare aplicație:
   - `nume`, `versiune`, `categorie` (Birou, Internet, Sunet și video, Unelte, Jocuri, Dezvoltare);
   - `descriere` (2 rânduri în română), `marime`;
   - `sha256` și `url` ale pachetului `.cum`;
   - `drepturi` (lista din #25), `depinde`, `capturi` (opțional, PNG mic).
2. **Programul `magazin`:** fereastra are trei părți:
   - stânga: categoriile;
   - mijloc: lista cu căsuța de căutare (aceeași potrivire ca lansatorul);
   - dreapta: pagina aplicației (descriere, mărime, drepturi cerute, versiunea instalată și cea nouă).
   - O filă **„Actualizări”** arată aplicațiile cu versiune nouă, cu „Actualizează tot”.
3. **Instalarea:** descărcare cu bară de progres, apoi verificări:
   - suma SHA-256 din catalog;
   - semnătura catalogului;
   - `module.toml` din pachet (numele și versiunea să fie cele din catalog);
   - dependențele: instalate întâi, cu acordul arătat o singură dată.
   - Apoi `SYS_MODULE install`.
   - Drepturile cerute se arată înainte de instalare și se aprobă o dată (#25). Fără #25, magazinul arată drepturile doar informativ.
4. **Ștergerea:** prin managerul de module. Datele aplicației merg în coș (P6-TUF-02), nu se șterg definitiv.
5. **Fără rețea:** „Instalează din fișier” pentru un `.cum` de pe stick.
   - Un pachet **nesemnat** cere „da” explicit, cu avertisment roșu.
   - Implicit e refuzat; „da” e o setare pe care o schimbă doar Adrian.
6. **Pentru agent:** `magazin lista`, `magazin cauta <cuvant>`, `magazin instaleaza <nume>`. Instalarea de către agent cere aceeași aprobare ca orice schimbare a sistemului: în modul automat (`auto/teste.txt`) e refuzată.

## Fișiere
- `user/src/bin/magazin.rs` (nou), `user/src/catalog.rs` (nou: citirea catalogului și verificarea);
- `kernel/src/modmgr/`: versiuni și actualizare pe loc (`upgrade`), păstrarea datelor la actualizare;
- `docs/specs/MODULE.md`: cheile `categorie` și `drepturi`;
- `tools/mkcatalog.py`: construiește catalogul din `modules/`;
- intrare în lansator.

## Test
- **QEMU**, cu un server de catalog imitat pe calculatorul gazdă (ca serverul GitHub imitat din testele de actualizare):
  1. lista și categoriile, căutarea;
  2. instalare cu dependență, apoi aplicația pornește din lansator;
  3. actualizare: datele aplicației rămân;
  4. ștergere: datele ajung în coș;
  5. sumă greșită, semnătură greșită, pachet cu alt nume decât în catalog: refuz, nimic scris în `/disk/modules`;
  6. pachet nesemnat din fișier: refuzat implicit, acceptat după „da”;
  7. o captură a ferestrei.

## Riscuri
- **Aplicații rău intenționate:** magazinul e sigur doar cu permisiunile (#25) și semnătura. Ordinea recomandată: #25 înainte de deschiderea magazinului către aplicații din afara proiectului.
- **Catalogul mare:** citire pe bucăți și cache în `config/catalog.toml`, reîmprospătat la 24 de ore sau la cerere.
- **Spațiul pe disc:** verificat înainte de descărcare, cu ce ocupă fiecare aplicație (P6-TUF-12, harta spațiului).

## Întrebări pentru Adrian
1. Catalogul stă într-un depozit separat (`cyber-magazin`, propunere) sau în hub?
2. Pachetele nesemnate să poată fi instalate deloc (cu „da”), sau niciodată?

## Decizii (Adrian, 5 dec 11:49)

- Catalogul stă într-un repo separat, `cyber-magazin`, făcut mai târziu de sesiunea OS sau de Adrian.
- Pachete nesemnate: **niciodată** (nici cu „da”). Semnătura folosește aceeași cheie P-256 ca actualizările (P6-TUF-25).

## Stare
- **Pasul 1, gata (5 dec):** catalogul semnat și programul `magazin`, deocamdată prin comenzi:
  - comenzile: `magazin [lista]`, `cauta <cuvinte>`, `instaleaza <nume>`, `actualizari`, `sterge <nume>`;
  - catalogul se ia doar cu semnătura bună, cu cheia actualizărilor. Fără cheie, magazinul e închis;
  - pachetul e verificat cu suma din catalog, iar `module.toml` trebuie să aibă același nume și aceeași versiune ca în catalog;
  - dependențele se instalează întâi, iar descărcarea se șterge după instalare;
  - nimic nu se instalează cât `auto/teste.txt` e pe stick.
  Fișiere: `user/src/catalog.rs`, `user/src/bin/magazin.rs`, `tools/mkcatalog.py`, `tools/magazin-test-server.py`.
  Adresa catalogului e în `/etc/magazin.conf` (`catalog`, `address`, `cheie`). Implicit e `cyber-magazin/releases/latest/download/`.
  Test QEMU: `magazin`.
- **Pasul 2, gata (5 dec):** fereastra (`magazin` fără argumente), cu trei părți:
  - stânga: categoriile și „Actualizări (n)”;
  - mijloc: căutarea și lista, cu „instalat” sau „versiune nouă”;
  - dreapta: pagina aplicației (versiunea, mărimea, descrierea, drepturile cerute, de ce are nevoie).
  Butonul „Instalează” sau „Șterge” cere întâi „Sigur?”. Magazinul e și în lansator.
  Test QEMU: `magazin`, cu captura `tests/screens/magazin.png`, care instalează din fereastră după „Sigur?”.
- **Pasul 3, gata (5 dec):** actualizarea pe loc.
  - Nucleul are `modmgr::upgrade`, apelul `SYS_MODULE` 5, `cyber_user::modules::upgrade`.
  - Fișierele noi se scriu întâi în `<nume>.nou`. Abia apoi dosarul `date/` al aplicației trece în cel nou și dosarele se schimbă între ele, deci o greșeală la scriere lasă modulul vechi neatins. Pachetul nu-și poate aduce propriul `date/`.
  - În magazin: `magazin actualizeaza <nume>|tot` și butonul „Actualizează” (cu „Sigur?”). Tasta Delete șterge.
  - Testul `magazin`: salut 1.0 → 1.1, cu `date/scor.txt` păstrat și fără dosare intermediare rămase.
- **Pașii 5 și 6, gata (5 dec):**
  - `magazin fisier <cale.cum>` instalează un pachet de pe stick doar dacă exact octeții lui (suma SHA-256), numele și versiunea sunt în catalogul semnat. Orice alt pachet e refuzat.
  - Catalogul verificat se păstrează în `/disk/config/magazin-catalog.toml` / `.sig`. Fără rețea, se folosește copia păstrată, verificată din nou.
  - Un catalog cu număr mai mic decât cel păstrat e refuzat, ca să nu poată fi servit din nou un catalog vechi, cu probleme deja reparate.
  - Testul `magazin` acoperă toate acestea.
- **Rămâne pasul 4** (la ștergere, datele aplicației merg în coș). Coșul (`user/src/cos.rs`, P6-TUF-04) e pe ramura `wip/tuf-cos` / `wip/tuf-files2`, nu pe aceasta. Îl leg după ce sesiunea OS unește ramurile. Până atunci, ștergerea trece prin managerul de module, ca înainte.

## Surse
Idei din documentația publică a magazinelor de aplicații de pe desktop (GNOME Software, F-Droid: catalog semnat separat de pachete). Formatul și codul sunt ale noastre.
