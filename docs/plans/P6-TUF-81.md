# P6-TUF-81 — Stick-ul e calculatorul tău + modul musafir (coada #80 a Laboratorului TUF = U9) — PLAN

## Scop
Bagi stick-ul în **orice** calculator și ai mediul tău: setările, seiful, documentele, proiectele, modelele Kronos.
Nimic nu trebuie să fie pe discul calculatorului. Plus un **mod musafir**, în care sistemul nu scrie nimic nicăieri:
nici pe discul calculatorului, nici pe stick. Tot ce se face în modul musafir dispare la oprire.

## Ce există deja (punctul de plecare)
- **`/usb`** e stick-ul. Se scrie pe el mereu.
- **`/disk`** e discul calculatorului. Se scrie pe el doar dacă are o partiție marcată `cyber.rw` (P6-100). Pe un calculator străin e doar pentru citire.
- **Setările** sunt citite întâi din `/usb/config`, apoi din `/disk/config` (`settings::PATHS`).
- **Seiful** e căutat întâi în `/usb/seif.cus`, apoi în `/disk/seif.cus` (`seif::PLACES`).
- **Copiile, rapoartele, autotestele și „revenirea”** stau deja pe `/usb`.
- **Kronos** caută modelele în `/disk/kronos` (pe discul propriu), apoi în `/usb/kronos`.
- **Totuși, ~40 de fișiere** (20 în nucleu, 20 în programe) au căi `/disk/...` scrise direct pentru datele utilizatorului: `documente`, `scris`, `poze`, `cod`, `agenda`, `date`, `pdf`, `capturi`, `git`, `hub` etc. Pe un calculator străin, programele acestea nu pot salva nimic.
- **Toate scrierile trec prin 4 funcții** din `kernel/src/fs/mod.rs`: `write`, `create`, `remove`, `rename`, plus `flush`. Acolo se poate opri tot dintr-un singur loc.

## Pași
### A. „Acasă”: un singur loc pentru datele tale
1. **Funcția `acasa()`**, în nucleu și în `user/src`, dă rădăcina datelor după această regulă:
   - `/usb`, dacă există un stick în care se poate scrie;
   - altfel `/disk`, dacă discul are `cyber.rw`;
   - altfel memoria (`/acasa`), cu un avertisment: „nimic nu se păstrează după oprire”. Alegerea e scrisă în `/etc/acasa.txt` (citit de programe prin `user/src/acasa.rs`).

   Alegerea se face o dată, la pornire, și poate fi văzută cu `acasa` în terminal.
2. **Ordinea se poate schimba** cu setarea `acasa = "stick" | "disc" | "auto"`.
   - Implicit e `auto`, cu ordinea de mai sus.
   - `disc` e pentru calculatorul tău, unde discul e mai rapid.
3. **Pe stick, dosarele rămân cum sunt azi**, direct la rădăcina `/usb`: `config/`, `documente/`, `proiecte/` (nou, pentru `cod/`), `kronos/`, `poze/` etc. Nu se mută nimic din ce există deja.

### B. Programele trec pe `acasa()` (în etape mici, fiecare cu testul lui)
4. Etapa 1 (cele mai folosite):
   - `documente`, `scris`, `notițe`, `agenda`, `poze`, `capturi`;
   - `profil`, `prezentare`, `foto`, `mod_drepturi` (cele care au `/disk/...` scris direct).
5. Etapa 2: `cod` / `git` / `hub`, `pdf`, `date`, `arhive`, `copii`. Copiile au deja `copii::root()`; acesta devine `acasa()`.
6. **Căile vechi `/disk/...` merg în continuare** pe calculatorul tău (cu `cyber.rw`). Nu se mută niciun fișier fără să întrebe.
   - Comanda `acasa muta <dosar>` copiază un dosar de pe disc pe stick, cu verificare.
   - Pe disc **nu șterge** nimic.
7. **Lista neagră de la #39 se aplică la orice copiere între disc și stick:** `firmware/`, `claude.cheie*`, `github.token`, `cyber.rw`, `*.cheie`.
   - Funcția de la `copii` se mută într-un singur loc, folosit de amândouă.
   - Testul ei se păstrează.

### C. Seiful și modelele Kronos pe stick
8. **Seiful:** e deja pe stick. Adaug doar ce lipsește: „Despre” și `acasa` spun unde e seiful folosit.
9. **Modelele Kronos:** FAT32 nu ține fișiere de peste 4 GiB.
   - Modelele mari se pun pe stick în bucăți, `nume.000`, `nume.001` …, cu `fs::bucati`, care există deja de la P6-146.
   - Kronos le citește ca pe un singur fișier.
   - Comanda `kronos pe-stick <model>` copiază de pe discul propriu pe stick și verifică suma de control.
   - Ordinea în care se caută modelele rămâne aceeași: întâi discul propriu (mai rapid), apoi stick-ul.

### D. Modul musafir
10. **Cum se pornește:**
    - o intrare separată în meniul Limine, „Cyber Universe — musafir”, cu `cyber.musafir` pe linia de comandă;
    - sau comanda `musafir` dată înainte de autentificare.

    Modul nu se poate opri fără o repornire.
11. **Nucleul blochează orice scriere pe un disc montat** (în memorie, `/`, `/tmp`, `/acasa`, merge):
    - `fs::write`, `create`, `remove`, `rename` și `flush` dau `FsError::ReadOnly`;
    - `/usb` și `/disk` se montează doar pentru citire;
    - pe FAT nu se scrie nici bitul de „disc murdar”.

    Programele lucrează doar în memorie: `acasa()` dă `/acasa`, cu dosarele goale.
12. **Ce mai e oprit:**
    - trimiterea în hub (`gh-trimite`);
    - rapoartele automate;
    - lista automată (`auto/`);
    - istoricul (`hw::istoric`);
    - revenirea (`revenire`);
    - scrierea versiunii la pornire (`versiune::record_at_boot`).

    Seiful nu se deschide.
13. **Pe ecran:** o bandă permanentă „MOD MUSAFIR — nimic nu se salvează”, plus un rând în „Despre”.
14. **Test:**
    - un scenariu QEMU pornește în modul musafir și încearcă scrieri pe `/disk` și `/usb` (toate refuzate, și prin fișiere, și direct prin driver) și în `/acasa` (merge);
    - apoi oprește mașina și compară sumele SHA-256 ale imaginilor de disc înainte și după, care trebuie să fie identice;
    - acesta e testul principal: „nu scrie nimic nicăieri”, verificat pe octet.

### E. Unde văd toate astea
15. **Setări → Sistem:** „Datele tale stau pe: stick (`/usb`)”, cu spațiul liber, plus butonul „Mută un dosar pe stick” (cere „Sigur?”).
16. Pagină de ajutor `stick-acasa.txt`; MANUAL.

## Stadiu (5 dec)
- **Făcut:** pasul 1 (`acasa()` în nucleu și în programe, `/etc/acasa.txt`, comanda `acasa`, setarea `acasa = "disc"`),
  pașii 10–14 fără intrarea Limine (comanda `musafir`, `cyber.musafir` pe linia de comandă, bariera în `fs` și în
  driverele NVMe / SATA / USB, seiful refuzat, `gh-trimite` și trimiterea rapoartelor oprite, pornirea fără ce scrie),
  testul `musafir` (sumele SHA-256 ale discului și stick-ului identice înainte și după), pagina `stick-acasa.txt`.
- **Rămâne:** intrarea „musafir” în meniul Limine (🟡: meniul are `timeout: 0`; o intrare a doua cere un meniu vizibil —
  întrebare pentru centru), banda permanentă pe ecran (13), etapele B (programele pe `acasa()`), C (Kronos pe stick),
  E (Setări → Sistem) și răspunsurile la întrebări.

## Fișiere
- Nou:
  - `kernel/src/acasa.rs`
  - `user/src/acasa.rs`
  - `kernel/src/shell/acasa.rs` (comenzile `acasa`, `acasa muta`)
  - `boot/initrd/ajutor/stick-acasa.txt`
- Schimbat:
  - `kernel/src/fs/mod.rs` (barierele modului musafir)
  - `fs/fat32.rs` (montare fără scriere)
  - `main.rs` (ordinea la pornire și `cyber.musafir`)
  - `shell/copii.rs` (lista neagră comună)
  - programele de la pașii 4–5
  - `limine.conf` (intrarea musafir)
  - `settings.rs` (Sistem)

## Test
- `stick-acasa`: în QEMU, stick-ul USB e scris și discul nu are `cyber.rw`. Verifică:
  - `acasa()` = `/usb`;
  - notițele și agenda salvează pe stick;
  - `acasa muta documente` copiază, iar lista neagră e respectată.
- `acasa-disc`: setarea `acasa = "disc"` cu `cyber.rw` dă `/disk`.
- `acasa-fara`: fără stick și fără `cyber.rw` dă `/acasa` (memorie), cu avertisment.
- `musafir`: scrierile refuzate, iar imaginile de disc au aceleași sume înainte și după (pasul 14).
- `kronos-stick`: un model mic, copiat pe stick în bucăți de test (de câțiva MiB), se încarcă și răspunde la fel.
- Trec și testele vechi: `copii`, `raport`, `test-pc`, `setari-mutare`, `profil`.

## Riscuri
- **Multe programe de schimbat (~40 de locuri).** De aceea se lucrează pe etape, fiecare cu testul ei, iar căile vechi rămân valabile pe calculatorul tău.
- **Stick-ul e mai lent decât discul.** Kronos citește în continuare întâi de pe discul propriu. `acasa = "disc"` rămâne o opțiune.
- **Stick-ul scos în timpul lucrului.** Scrierile dau eroare cu un mesaj clar. Nicio scriere nu se mută pe ascuns pe disc.
- **Modul musafir și FAT32:** montarea nu trebuie să scrie nici bitul de „disc murdar”. Verific pe octet cu testul de la pasul 14.
- **Lista neagră:** o copiere manuală (`acasa muta`) nu are voie să o ocolească. Testul o verifică explicit.

## Surse (doar idei)
- **„Portable apps”:** programul și datele în același dosar.
- **Modul „live” al distribuțiilor:** sistemul pornește fără să atingă discul.
- **Modul „guest” al browserelor:** nimic nu rămâne după închidere.

Fără cod copiat.

## Întrebări pentru centru (în `raport.md`)
1. **Modul musafir e pentru tine pe un calculator străin, sau pentru altă persoană pe stick-ul tău?**
   - Eu propun a doua variantă, care e cea mai sigură: musafirul **nu vede** documentele și seiful de pe stick.
   - Varianta 1 ar însemna că vezi datele tale, dar doar pentru citire.
2. **În modul musafir, rețeaua e voie?** Eu propun: navigatorul da, iar trimiterea în hub, rapoartele și sincronizarea nu.
3. **Ordinea implicită pentru „acasă” pe calculatorul tău** (cu `cyber.rw`): stick întâi (aceleași date oriunde) sau disc întâi (mai rapid)? Eu propun stick întâi, cu setarea pentru disc.
