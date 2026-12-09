# Decizii tehnice

> O decizie nu se șterge și nu se modifică. Dacă se schimbă, se adaugă una nouă: „Înlocuiește D-00X”.

### D-001 — Nucleu propriu, de la zero (2026-10-20)
Cyber Universe are nucleu propriu, nu Linux. Decizia lui Adrian: control total, sistem minim.
Consecință acceptată: driverele pentru hardware real vin încet; dezvoltarea începe în QEMU.

### D-002 — Limbaj: Rust (2026-10-20)
Rust `no_std` pentru nucleu și module. Motiv: siguranța memoriei elimină o clasă mare de erori
(cele mai frecvente în nuclee scrise în C), iar Claude Code îl scrie bine. Assembly doar unde e obligatoriu.

### D-003 — Arhitectură: x86_64, pornire UEFI (2026-10-20)
Ținta: ThinkPad L15 Gen 2 (Intel i7-1185G7) și PC-uri x86_64 din ultimii ~12 ani. Fără BIOS vechi (legacy) la început.

### D-004 — Bootloader: Limine (2026-10-20)
Bootloader existent, open source (licență BSD), care pornește nucleul direct în 64 de biți și oferă
harta memoriei și framebuffer. Nu scriem bootloader propriu acum; poate deveni o fază ulterioară.
Versiunea exactă se fixează la P0-04 și se notează aici ca D-004a.

### D-004a — Versiunea Limine fixată (2026-10-20)
Limine **v12.9.4**, arhiva `limine-binary.tar.gz` din GitHub Releases,
SHA-256 `847334bc4bc142de996fbd132806b89ed73ac9ab34dbc1e90cfebf1fcc68c2b1` (verificată de `tools/build.sh`).
Crate Rust `limine = "=0.5.0"`. Confirmă D-009.

### D-005 — Licență: MIT (2026-10-20) — **înlocuită de D-015**
Codul propriu e MIT. Nu se copiază cod GPL în proiect (vezi `CLEAN_ROOM.md`).

### D-006 — Mediu de dezvoltare: WSL2 Ubuntu pe Windows 11 (2026-10-20)
Build-ul și testele rulează în Ubuntu sub WSL2 pe ThinkPad, plus GitHub Actions (Ubuntu).
Motiv: aceleași scripturi `.sh` funcționează local, în cloud și în CI.

### D-007 — Emulator: QEMU + OVMF (2026-10-20)
Testarea se face în QEMU cu firmware UEFI OVMF. Teste fără ecran prin portul serial.

### D-008 — Lucru automat în cloud, înainte de laptop (2026-10-20)
Verificat: sesiunile Claude din cloud (Ubuntu 24.04) pot instala QEMU, OVMF, xorriso și Rust nightly
și au pornit cu succes un prototip de nucleu. Fazele 0–2 se lucrează automat în cloud.
Laptopul (WSL2, D-006) rămâne pentru rulare cu ecran și pentru hardware real (Faza 3).

### D-009 — Versiuni propuse după studiu (2026-10-20)
Limine **v12.9.4** (arhiva binară din GitHub Releases) și crate-ul Rust `limine` **0.5.0** (depozitul oficial
`limine-bootloader/limine-rs`), testate împreună în prototip. Se confirmă definitiv în D-004a la P0-04, cu suma SHA-256.

### D-010 — Tratarea întreruperilor cu `extern "x86-interrupt"` (2026-10-20)
Handler-ele de excepții folosesc convenția `x86-interrupt` din Rust nightly (`#![feature(abi_x86_interrupt)]`),
nu stub-uri scrise în assembly. Motiv: mai puțin cod `unsafe`, compilatorul salvează registrele corect.
GDT, TSS și IDT sunt scrise de noi (fără crate-ul `x86_64`), după Intel SDM. Dacă vreodată convenția dispare
din nightly, înlocuirea e un set de stub-uri în assembly (o sarcină nouă).

### D-011 — Criptografia pentru HTTPS e scrisă de noi (2026-10-20)
Adrian a răspuns „da” (2026-10-20, 22:35 ora României) la întrebarea din B-002: criptografia pentru TLS 1.3
(SHA-256, HMAC/HKDF, X25519, ChaCha20-Poly1305, verificarea semnăturilor din certificate) se scrie în proiect,
după standardele publice (RFC, FIPS), fără biblioteci externe. Condiții: fiecare funcție trece vectorii de test
oficiali (NIST, RFC) într-un scenariu QEMU; codul nu e auditat de specialiști — nu se folosește pentru date sensibile
până la o verificare separată. Codul stă în crate-ul propriu `crypto/` (no_std, fără dependențe), folosit de nucleu și de programe.
În acord cu decizia din Cyber Hub (2026-10-20 19:40: „de la zero, fără alte licențe”).

### D-012 — Faza 6: OS-ul ca loc de lucru cu Claude înăuntru (2026-10-21)
Decizia lui Adrian din Cyber Hub (`DECIZII.md`, 2026-10-21 22:25; comanda C-3): Faza 6 nu mai e „auto-găzduire”, ci loc de
lucru pe laptopul de test: driver Realtek RTL8168, rădăcinile reale de încredere, aplicația „Claude” (API, unelte în OS cu
confirmare pentru scriere/rulare), auto-actualizare din GitHub Releases, trimitere pe GitHub. Compilarea în OS nu e obiectiv.
Faza 5 se închide fără P5-07/P5-08 (mutate după suită). Cheile (API Claude, token GitHub) stau doar pe stick, niciodată în repo.
Înlocuiește descrierea veche a Fazei 6 din ROADMAP (auto-găzduire).

### D-013 — Drivere testate pe hardware: o singură schimbare pe Release (2026-10-22) — **înlocuită de D-017**
Regula lui Adrian (Cyber Hub, `DECIZII.md`, 2026-10-22 16:55, comanda C-8 punctul 7), după regresia de la testul 5:
la un driver testat pe hardware real se face **o singură schimbare de comportament pe Release**, verificată pe laptop înainte
de următoarea; orice registru de configurare (PCI, ale plăcii) se scrie doar citire → un singur bit → scriere, cu valoarea
dinainte și de după în jurnal; la fiecare Release, `log rtl` (și echivalentul la alte drivere) arată registrele cheie, ca o poză
să ajungă pentru comparația cu versiunea anterioară. O ipoteză e „confirmată” doar după testul pe hardware, nu după cod sau QEMU.
Aplicare (P6-10d): pornirea implicită rămâne cea verificată; schimbările noi intră ca variante alese explicit din shell
(`rtl porneste ...`), încercate pe laptop una câte una; abia una confirmată devine implicită în Release-ul următor.

### D-014 — Programele folosesc virgula mobilă a procesorului (SSE2), nu emulată (2026-10-28)
Comanda C-29 (Kronos în OS lent pe workstation): ținta `x86_64-unknown-none` e **soft-float** — fiecare operație cu numere
reale din programe (atenția, LayerNorm, GELU, softmax) era emulată în software. Programele (`user/`) se construiesc de acum
pentru ținta noastră `user/x86_64-cyber-user.json` (aceeași, plus SSE/SSE2 și ABI-ul x86-64 obișnuit), cu
`-Zbuild-std=core,alloc` (rust-src era deja în toolchain). Nucleul **rămâne** soft-float (nu atinge registrele vectoriale;
le salvează pe ale firelor din K6-01). `_start` aliniază stiva la 16 octeți. Rezultatele operațiilor de bază sunt aceleași
(IEEE 754); compilatorul nu reordonează sume fără „fast-math”. Completează D-001 (Rust `no_std`), nu o înlocuiește.

### D-015 — Licență proprietară pentru codul nou; înlocuiește D-005 (2026-10-28)
Comanda C-32 (Adrian, 28 oct 14:30): de la commit-ul de după `0bf1303`, codul propriu e **proprietar** — „Copyright (c) 2026 Adrian.
Toate drepturile rezervate. Nicio utilizare, copiere, modificare sau distribuire fără acordul scris al autorului.” (`LICENSE`).
Versiunile publicate până la `0bf1303` inclusiv rămân MIT (nu se poate retrage); nota istorică e în `LICENSE`.
Componentele străine își păstrează licențele (Limine, OVMF, crate-ul generat din antetele NVIDIA — MIT, cu notificarea NVIDIA).
Regula clean-room rămâne: nimic GPL copiat; nimic MIT străin fără notificarea lui păstrată.
**Firmware-ul NVIDIA nu îl distribuim niciodată** (nici în repo, nici în arhivele de stick); Adrian îl descarcă singur. Argumentul de
redistribuire din `cyber-gpu/docs/RESEARCH_I4_I8.md` §5.1 presupunea un OS cu licență OSI, deci nu mai e valabil pentru noi.
În `Cargo.toml`: `license-file = "../LICENSE"` în loc de `license = "MIT"`. De verificat cu un avocat înainte de investitori (DECIZII.md din hub).

### D-016 — Consola remote: criptare cu protocol propriu mic, nu TLS complet (2026-11-05)
Pentru F2 (C-68, P6-54) remote-ul se criptează cu un protocol propriu, după modelul PSK + (EC)DHE din TLS 1.3 (RFC 8446 §2.2):
X25519 la fiecare conexiune, cheile recordurilor din HKDF-SHA256 peste cheia comună de pe stick, recorduri ChaCha20-Poly1305
(RFC 8439). Motiv: clientul trebuie să meargă pe Windows doar cu Python standard (Adrian nu instalează biblioteci), iar un
server TLS complet ar cere certificate pe stick și mult cod nou; piesele folosite sunt deja verificate pe vectorii oficiali
(P5-10 … P5-12). Cheia comună ține locul certificatului: cine are fișierul `remote.cheie` poate intra, cine nu, nu poate nici citi.
Protocolul vechi necriptat (`CYBER-REMOTE 1`) dispare. Dacă mai târziu se cere TLS adevărat (de ex. pentru un client străin),
se adaugă ca decizie nouă.

### D-017 — Probele pe placă în pachet, candidatul de pe TUF și CI-ul în trepte; înlocuiește D-013 (2026-12-09)
Deciziile lui Adrian SG-2 și SG-3 (hub, `DECIZII.md`, 8 dec 2026 11:44, după ședința C-190), comanda C-191 nr. 5, P6-414.
Regula întreagă stă în hub (`REGULI.md` §6 și „În vigoare acum” din `DECIZII.md`); aici e urma ei în repo.
1. **Rămâne din D-013:** tot ce schimbă drumul implicit al unui driver testat pe hardware real = **un singur lucru nou pe
   Release și pe probă**, verificat pe placă înainte de următorul; un registru de configurare (PCI, al plăcii) se scrie doar
   citire → un singur bit → scriere, cu valoarea dinainte și de după în jurnal; la fiecare versiune, poza registrelor cheie
   (`log rtl` și echivalentele); o ipoteză e „confirmată” doar după proba pe hardware, nu după cod sau QEMU. Schimbările noi
   intră ca variante alese explicit (opțiuni oprite implicit); abia una confirmată devine implicită în Release-ul următor.
2. **Nou (SG-2), pachetul de probă pentru măsurători:** într-o pornire, martorul + cel mult 2 variante cât defectul E10 nu e
   reparat, apoi martorul + cel mult 4 (limita o ridică centrul după prima reîncercare E10 reușită pe placă, P6-413). Doar
   opțiuni oprite implicit, fiecare cu predicția scrisă înainte, cu condițiile H3: aceiași biți în SIMULARE, SHA-256
   verificat, niciun registru și nicio comandă nouă.
3. **Nou (SG-3), versiunea pentru probă:** probele pe placă folosesc candidatul rapid de pe TUF (`cand-NNNx`, din commit-ul
   cu `[candidat]`, `tools/candidat.sh`). Release-ul oficial `os-NNN` îl face CI-ul pe GitHub **pe noapte** (doar dacă în
   `main` e cod nou față de ultimul `os-NNN`) **sau la cerere**, nu după fiecare push. Un record sau un implicit nou se
   declară doar pe un Release oficial.
4. **CI în trepte (P6-414, `.github/workflows/ci.yml`):** *verificare* la fiecare push și pull request (toate scenariile, fără
   `tests/istoric.txt`, fără Release); *oficială* pe noapte / la cerere (aceleași scenarii + Release); *istoric* săptămânal
   (doar `tests/istoric.txt`). Un scenariu intră în istoric doar cu cele 4 condiții scrise în capul fișierului (nu e în lanțul
   martor și nu e implicit sub el; nu e în `tests/set-placa.txt`; nu e o probă deschisă; e înlocuit sau parcat), cu motivul pe
   rând. `tools/test.sh` fără `--treapta` rulează în continuare totul (bancul TUF, sesiunile).

### D-018 — Verdictul sesiunii OS pe „`std` pentru OS” (P6-TUF-89, C191-8) (2026-12-09)
Propunerea din hub: `idei/2026-12-06-laborator-tuf-std-pentru-os.md` (planul laboratorului: `docs/plans/P6-TUF-89.md` pe
`wip/tuf-kgb`, `8baf7a0`). Verdictul e doar cel tehnic, al nucleului; **lucrul începe doar cu „da”-ul lui Adrian** (e muncă
nouă de 1–2 săptămâni a laboratorului).
1. **Direcția: DA.** O copie fixă a lui `std` (MIT / Apache-2.0, cu notificările păstrate, ca în `office/vendor/`) pe un
   nightly fixat la o dată, plus stratul nostru `sys/cyber` și ținta `x86_64-cyber`. Condiții: totul pe `wip/tuf-*`; în
   `main` intră pas cu pas, doar cu scenariul QEMU al pasului verde (hello → fișiere → fire → `kgb-proba`), unit de sesiunea
   OS; programele `no_std` de azi rămân neschimbate; niciun cod GPL; `std` nu intră în nucleu și nu atinge placa.
2. **`SYS_FUTEX`: DA, dar al doilea.** Întâi blocările pe „cedează rândul” (`SYS_YIELD`), care merg azi. Apelul nou
   (numărul 57: `futex(adresa, op, valoare, ms)`; op 0 = așteaptă cât timp `*adresa == valoare`, cel mult `ms`; op 1 =
   trezește cel mult `valoare` fire) îl scrie **sesiunea OS** (nucleul e al ei), ca sarcină separată, cu scenariul lui QEMU,
   când laboratorul ajunge la pasul „fire”. Clasa de permisiuni: `P_STDIO`.
3. **Stiva firului principal: ca preferința centrului.** Nucleul rămâne la 64 KiB; `sys/cyber` își face singur la pornire o
   stivă mai mare cu `SYS_MEM_MAP` (implicit 2 MiB + o pagină de pază nemapată) și trece pe ea înainte de `main`. Firele noi
   își iau stiva tot așa (`SYS_THREAD_SPAWN` primește deja vârful stivei de la program). Fără schimbare globală în nucleu.
