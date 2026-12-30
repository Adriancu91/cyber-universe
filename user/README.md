# user — programele utilizator

- **Ce face:** programele care rulează în modul utilizator (ring 3), separate de nucleu.
  `src/lib.rs` e biblioteca lor mică: apeluri de sistem (`exit`, `write`, `yield_now`, `sleep_ms`), `print!`/`println!`,
  punctul de intrare (`entry!(main)`) și tratarea panicii. Fiecare fișier din `src/bin/` e un program.
- **Cum se construiește:** `tools/build.sh` le compilează (executabile ELF statice la `0x400000`, vezi `user.ld`)
  și le pune în ISO la `/boot/bin/`, încărcate de Limine ca module.
  **Ținta (P6-29, D-014):** `x86_64-cyber-user.json` = `x86_64-unknown-none` cu SSE/SSE2 în procesor (ABI-ul x86-64 obișnuit),
  construită cu `-Zbuild-std=core,alloc` (`.cargo/config.toml`). Înainte, virgula mobilă a programelor era emulată în software
  (soft-float, zeci de cicluri pe operație); rezultatele sunt aceleași (IEEE 754), doar mult mai repede. `_start` (din `entry!`)
  aliniază stiva la 16 octeți, cum cere SSE. Nucleul rămâne soft-float.
- **Programe:** `hello` — scrie „hello din ELF” și iese cu 0; `cat <fișier>...` — afișează fișiere (cod 1 dacă unul lipsește).
- `demo` — deschide o fereastră 320×200 cu un dreptunghi roșu, marchează clicurile, iese la tasta `q` (scenariul `appwindow`).
- `desktop` — desktopul „Cyber Universe”: fundal cu numele, bară jos cu butonul Start (P6-568: meniu pe categorii, cu semne, din `src/programe.rs`, lista comună cu `lansator`,
  clic = pornește programul) și ceasul (din ceasul calculatorului, actualizat la fiecare minut). Esc îl închide.
  P6-696 (C-215 (B)): după Cauta, câte o etichetă pentru fiecare fereastră deschisă (lista din nucleu, `cyber_user::taskbar`, apelul 59);
  clic pe etichetă = fereastra ei vine în față; anunțurile barei stau după etichete.
  Din shell: comanda `desktop`. Test: scenariul `desktop`.
- `mod_salut` — programul modulului de test `salut` (`modules/salut`); programele `mod_*` nu intră în `/bin`, ci în pachetele de module.
- `monitor` — monitorul sistemului: memorie, procesor, programele care merg (actualizat la o secundă); clic pe un program + `o`
  sau butonul roșu „Opreste” îl oprește. P6-TUF-09: grafice pe ultimele 60 s pentru procesor și memorie (idee luată din Task
  Manager / System Monitor, cod scris de noi). Test: scenariul `monitor` (captura `tests/screens/monitor.png`).
- `files` — managerul de fișiere: navigare, deschidere (directoare, programe), copiere/lipire de fișiere și de dosare întregi,
  ștergere = mutare în **coșul de gunoi** al discului (`<disc>/.cos`, P6-TUF-04; butonul „Cos” / `b` îl deschide, acolo
  „Repune” / `i` pune la loc, `s` de două ori șterge definitiv, `g` de două ori golește; biblioteca: `src/cos.rs`; idee luată
  din comportamentul coșului din Windows / Ubuntu, cod scris de noi), dosar nou (`n`), redenumire (`r`, scrii numele, Enter; Esc renunță), butonul
  „Stick” (`u`) = `/usb`; mărimea fișierelor în dreapta. Fără argument pornește în `/usb` dacă e un stick, altfel în `/`.
  Pe stick, după fiecare schimbare scrie imediat tot pe stick („scris pe stick”), ca să-l poți scoate. Scrie doar pe discuri
  marcate `cyber.rw` (niciodată pe discurile calculatorului); fișierele secrete (token, chei) nu se văd și nu se copiază.
  Butoane sus și taste (Enter, Backspace, j/k, c, v, s, n, r, u, b, i, g, l, z, q). P6-TUF-10: bara de adresă (`l` sau clic pe
  cale), sortare (`z`: nume / mărime / tip), previzualizare în dreapta (primele rânduri ale unui text), deschidere după tip
  (un fișier binar nu mai merge în editor). Test: scenariul `files2`. Primul argument = directorul de pornire.
  Test pentru amândouă: scenariul `sysapps` (clicuri și taste simulate, captura `tests/screens/sysapps.png`);
  pe stick: scenariul `files-usb` (P6-61, captura `tests/screens/files-usb.png`).
- `jurnale [rapoarte]` — vizualizatorul de jurnale (P6-TUF-05): jurnalul sistemului (ca `log` din shell, cu ora ceasului)
  și rapoartele din `/usb/raport` și `/disk/raport` (rapoarte de test, jurnalele plăcii). Filtre: nivel (`l`), modul (`m`),
  căutare (`/`); erorile roșii, avertismentele portocalii. Idee luată din comportamentul Event Viewer (Windows) și Logs
  (Ubuntu), cod scris de noi. Test: scenariul `jurnale` (captura `tests/screens/jurnale.png`).
- P6-TUF-07: `desktop` arată pe bară, pe galben, „Repornire necesară” când pe stick e altă versiune decât cea pornită
  (după `actualizeaza`); `despre` are rândurile „versiunea pornită” și „repornire necesară”. Test: scenariul `repornire`.
- P6-TUF-22: `ceas` — ceas mare, calendar cu sărbătorile legale (Paștele ortodox calculat) și alarme (`config/alarme.txt`)
  care sună cât fereastra e deschisă; `n` = ora din rețea doar citită (SNTP). `ceas acum|calendar|paste|alarme|alarma|sterge|retea`.
  Test: scenariul `ceas`.
- P6-TUF-23 (v1): `pdf <fisier>` — cititor PDF doar pentru citire: textul paginilor la locul lui (fonturile standard
  înlocuite cu literele noastre), n/p = pagina, +/-/0 = mărire, g = mergi la pagină. `pdf info|text <fisier> [pagina] [--in f.txt]`.
  Citește tabele xref clasice și comprimate, fluxuri de obiecte, Flate/ASCIIHex/ASCII85/RunLength, fonturi Type0 cu ToUnicode;
  repară tabela stricată prin căutare; refuză fișierele cu parolă. Inspirație: specificația publică PDF 1.7 (ISO 32000-1),
  fără cod străin. Test: scenariul `pdf` (+ `tools/after-pdf.sh` compară cuvintele cu `pdftotext`).
- P6-TUF-24 (pasul 1): `sunet` — placa de sunet: `sunet` (ce placă, ce ieșiri), `sunet porneste` (pe hardware real e oprită
  până la această comandă), `sunet ton <Hz> <ms> [amplitudine%]`, `sunet volum <0..100>`, `sunet opreste`. Test: scenariul `sunet`.
- P6-TUF-24 (pașii 2–3): `player <fisier>` — player de sunet: WAV PCM 8/16/24/32 biți și virgulă mobilă, FLAC (decodor de la
  zero din RFC 9639: predictori fix și LPC, stereo decorelat, biți pierduți, CRC verificat), Ogg Vorbis (decodor de la zero din
  specificația Xiph: cărți de coduri, podea 1, resturi 0–2, cuplare, IMDCT prin FFT; podeaua 0 veche refuzată), mono sau stereo, orice
  frecvență (convertită la 48 kHz). Spațiu = cântă / pauză, ← → = 5 s, +/- = volum, n/p = fișierul din dosar (merge singur
  mai departe la sfârșit), Esc. `player info|canta <fisier>`, `player pcm <fisier> <iesire.raw>` (eșantioanele decodate). Test: scenariul `player` (+ `tools/after-player.sh` ascultă
  WAV-ul scris de QEMU: frecvențe, durate, amplitudini, stânga / dreapta; FLAC: bit cu bit ca `flac -d`; Vorbis: ±1 față de `oggdec`).
- P6-TUF-24 (pasul 4): `video <fisier.avi>` — player de filme AVI cu Motion JPEG (cadrele prin `jpeg.rs`; cadrele fără tabele
  Huffman primesc tabelele standard T.81 anexa K) și sunet PCM; sunetul dă ceasul, cadrele întârziate se sar. Spațiu, ← →, Esc.
  `video info <fisier>`, `video cadru <fisier> <N> <iesire.png>`. Test: scenariul `video` (+ `tools/after-video.sh`: cadrele față
  de PIL, sunetul din WAV-ul QEMU).
- P6-TUF-21: `terminal` cu tab-uri (Ctrl+T / W / J / K, câte un shell pe tab) și istoric comun păstrat pe disc
  (`config/istoric-terminal.txt`): Sus / Jos, Ctrl+R caută, Ctrl+U / D derulează. Test: scenariile `terminal2` și `terminal`.
- P6-TUF-20: `editor` mai bun — tab-uri (până la 5 fișiere, Ctrl+O / N / T / W), numere de rând, Ctrl+F caută,
  Ctrl+H înlocuiește (Ctrl+A = toate), Ctrl+G rândul, culori pentru Rust și Markdown, fișiere până la 1 MiB.
  Test: scenariile `editor2` și `editor`.
- P6-TUF-94 (PLAN 4.2): `editor` pentru cod — culori și pentru Python, Ctrl+B arborele proiectului, Ctrl+E căutarea în
  toate fișierele proiectului, Ctrl+D diferențele față de fișierul salvat (scrise de la zero, după ideea lui Myers). Test: `editor-cod`.
- P6-TUF-99 (rândul 10, 5.6): `email dosare | cauta <text> | dosar <nume> ...`, în fereastră Ctrl+D / Ctrl+F; numele
  dosarelor în UTF-7 modificat (RFC 3501). Test: scenariul `email-dosare`.
- P6-TUF-100 (rândul 10, 5.6): după trimitere, copia scrisorii în dosarul `\Sent` al contului (IMAP `APPEND`, marcată citită);
  `trimise = <dosar> | nu` în cont; la Gmail / Outlook n-o facem (o face serverul). Test: scenariul `email-dosare`.
- P6-TUF-101 (rândul 10, 5.6): scrisorile noi — `email noi` (după UIDNEXT / `SEARCH UID n:*`, starea în `email/noi.stare`),
  vestea în `email/veste.txt`, arătată de `desktop` pe bară (clic = `/bin/email`); `email veghe [minute]` pornit de desktop
  la pornire când există contul (`verifica = N` în cont, altfel iese). Lista INBOX ia vestea. Test: scenariul `email-noi`.
- P6-TUF-102 (rândul 10, 5.6): `email sterge <nr>` (în dosarul `\Trash`) și `email muta <nr> <dosar>` — `SELECT` + `UID MOVE`
  (RFC 6851), UID-ul luat din listă și verificat; în fereastră Delete / Ctrl+M. Nimic nu se șterge de tot. Test: `email-mutare`.
- P6-TUF-103 (rândul 10, 5.6): semnul „necitită” — lista cere `FLAGS` (`Summary.seen`); necititele au punct și scris îngroșat
  în fereastră, `*` în `email lista`; deschiderea (`citeste`, Enter) = `SELECT` + `BODY.PEEK[]` + `UID STORE +FLAGS.SILENT (\Seen)`,
  UID-ul verificat; Ctrl+U / `email citita|necitita <nr>` schimbă semnul. Test: scenariul `email-necitite`.
- P6-TUF-104 (rândul 10, 5.6): răspunsul către toți (Ctrl+A: Reply-To / From + To + Cc, fără adresa mea și fără dubluri) și
  redirecționarea (Ctrl+G, `email redirectioneaza <nr> <catre> [fisier-text]`: `Fwd:`, antetele vechi, atașamentele duse mai
  departe); `mail::address_list` (virgulele din ghilimele nu despart), numele cu diacritice în `To` ca encoded-word (RFC 2047).
  Test: scenariul `email-redirectionare`.
- P6-TUF-105 (rândul 10, 5.6): mai multe conturi — `email-<nume>.conf` (+ `.parola`) lângă `email.conf`; `email conturi`,
  `email contul <nume> <comanda...>` (și cu `dosar`), Ctrl+K în fereastră; „ultima privire” pe cont (`noi-<nume>.stare`),
  veghea pe toate conturile cu `verifica`, vestea spune contul și pleacă abia după ce toate conturile ei au fost văzute.
  P6-528: parolele `email-<nume>.parola` sunt secrete ca `email.parola`; `veste.txt` ține numărul fiecărui cont (rândul 4, `-:1 birou:2`).
  Test: scenariul `email-conturi`.
- P6-TUF-106 (rândul 10, 5.6): agenda de adrese — `email/adrese.txt` (pe stick sau disc, una pe rând, ultimul căruia i-ai
  scris primul, cel mult 500), umplută de fiecare trimitere (fără adresa mea); `email adrese [text]`, `email adrese adauga
  <adresa>`. În fereastră, la „Catre” se deschide lista potrivirilor (cuvânt din nume sau început de adresă, fără diacritice);
  Jos / Sus alege, Tab / Enter ia, Esc ascunde. Test: scenariul `email-agenda`.
- P6-TUF-107 (rândul 10, 5.6): ciornele redeschise — Ctrl+O în listă (`email/ciorne/ciorna-NNN.txt`, cea mai nouă sus),
  Enter = scrierea mai departe; după trimitere fișierul trece în `ciorne/trimise`, la o nouă păstrare cel vechi în `ciorne/vechi`
  (nimic șters); ciorna unui răspuns ține `Raspuns la:` (In-Reply-To). `email ciorne` le arată. Test: scenariul `email-ciorne`.
- P6-TUF-108 (rândul 10, 5.6): semnătura — `semnatura = <text>` (`\n` = rând nou) sau `semnatura = /cale.txt` (≤ 4 KiB,
  ≤ 12 rânduri) în cont. Fereastra o pune sub `-- ` (RFC 3676 4.3) în scrisoarea nouă, în răspuns (deasupra citatului) și
  în redirecționare; `email trimite` și `email redirectioneaza` o adaugă la sfârșit, afară de un text care are deja `-- `.
  O semnătură care nu se poate citi: fereastra o spune și scrie fără ea, terminalul refuză. Test: scenariul `email-semnatura`.
- P6-TUF-109 (rândul 10, 5.6): steaua pe scrisorile importante — semnul IMAP `\Flagged` (RFC 3501 2.3.2), ținut de server,
  deci se vede și pe telefon. Fereastra: o stea galbenă sub dată în listă, Ctrl+I o pune / o ia (pe scrisoarea deschisă sau
  cea aleasă); terminalul: `email stea <nr>`, `email fara-stea <nr>`, iar `email lista` scrie `[stea]` la capătul rândului.
  Test: scenariul `email-stea`.
- P6-TUF-110 (rândul 10, 5.6): filtrul listei — toate / doar necitite / doar cu stea. Îl face serverul (`SEARCH UNSEEN`,
  `SEARCH FLAGGED`, RFC 3501 6.4.4; alături de `TEXT` când e și o căutare), deci cuprinde tot dosarul, nu doar ultimele 50.
  Fereastra: Ctrl+T trece la următorul filtru (ținut apăsat, o singură dată), linia de sus spune „Arata: doar ...”, Esc
  întoarce la toată lista; terminalul: `email necitite [n]`, `email cu-stea [n]`. Test: scenariul `email-filtru`.
- P6-TUF-111 (rândul 10, 5.6): mai multe scrisori deodată. În listă Spațiu alege scrisoarea (rândul verde, bara din stânga)
  și trece la următoarea, Ctrl+A le alege pe toate (încă o dată: niciuna), Esc renunță. Del, Ctrl+M, Ctrl+U (citite dacă
  vreuna e necitită, altfel necitite) și Ctrl+I lucrează pe toate, într-o singură legătură, după UID (`act_on_many`); o
  scrisoare dispărută între timp (mutată de pe telefon) e numărată în mesaj. Test: scenariile `email-alese` și `email-alese-refuz` (serverul refuză: ce s-a făcut se spune, restul rămâne ales).
- P6-TUF-112 (rândul 10, 5.6): atașamentul ales dintr-o listă, nu scris de mână. În câmpul „Atasamente” apare sub el
  lista dosarului (stickul sau discul la început, apoi dosarul ultimului fișier luat): numele dosarului sus, „..”, dosarele,
  fișierele cu mărimea; Jos / Sus alege, Enter / Tab ia fișierul (cu „, ” după el) sau deschide dosarul, literele scrise
  strâng lista, Esc o ascunde, un clic ia rândul. O cale scrisă întreagă nu e schimbată (Tab merge mai departe).
  Fișierele luate deja nu mai apar, parola contului niciodată; un nume cu virgulă stă între ghilimele (`path_items`).
  Test: scenariile `email-fisiere` și `email-fisiere-capcane` (P6-540).
- P6-TUF-113 (rândul 10, 5.6): atașamentul deschis direct din scrisoare. Tastele 1–9 deschid atașamentul cu acel număr în
  programul lui, ales după extensie ca în Fișiere (`opener::app_for`): poze, PDF, tabele, text în editor. Copia rămâne în
  `<stick sau disc>/email/deschise`; aceiași octeți deja acolo sunt folosiți din nou, alți octeți primesc „-2”, „-3”.
  Un fișier binar fără program e doar păstrat, și se spune unde. Un program (ELF, orice nume ar avea) sau un pachet `.cum` nu se
  deschide și nu se păstrează de aici; tasta ținută apăsată deschide o dată; un nume lung se taie înaintea extensiei
  (`mail::clean_name`). Test: scenariile `email-deschide` și `email-deschide-capcane` (P6-541).
- P6-TUF-114 (rândul 10, 5.6): un clic pe rândul atașamentului (scris cu culoarea butoanelor) îl deschide ca tasta
  lui, și după al nouălea; un clic pe antetul „Atasamente” nu face nimic. Test: scenariul `email-deschide` (clicurile).
- P6-TUF-115 (rândul 10, 5.6): agrafa în listă pentru scrisorile cu atașamente (`Summary.attached`: antetul
  `Content-Type` cerut odată cu celelalte antete); terminalul scrie `[atasamente]`. Regula e în `mail::type_has_files`
  (P6-547): `multipart/mixed`, scrisoarea care e chiar un fișier (PDF-ul unui scaner) și textul cu nume.
  Test: scenariile `email` și `email-agrafa`.
- P6-585 (C-209, 5.6 „citit și trimis un mesaj”): `email proba [secunde]` — proba întreagă a unui cont, pentru un rând de
  listă pe workstation: IMAP și autentificarea, cea mai nouă scrisoare citită cu `BODY.PEEK` (nimic schimbat pe server), o
  scrisoare cu un cod întâmplător trimisă contului propriu, apoi căutată în INBOX la câteva secunde până vine înapoi și citită.
  Ce scrie poate ajunge într-un raport public: doar numere, servere și codul, niciodată o adresă, un expeditor sau un subiect.
  Nu șterge nimic; agenda și dosarul „Trimise” nu se ating. Test: scenariul `email-proba` (+ `tools/after-email-proba.sh`).
- P6-TUF-98 (rândul 10, 5.6): fereastra lui `email` (`src/email_win.rs`): lista, scrisoarea, răspunsul și scrierea cu
  atașamente; `.eml` se deschide din Fișiere. Test: scenariul `email-fereastra` (+ `tools/after-email-fereastra.sh`).
- P6-TUF-97 (rândul 10, 5.6): `email` — citirea căsuței poștale (IMAP) și trimiterea (SMTP), cu atașamente, doar prin
  TLS 1.3 verificat; `src/mail.rs` (de la zero după RFC 9051 / 5321 / 5322 / 2045–2047 / 2231: MIME, codările, seturile
  de caractere românești, fără recursie); contul în `/usb/email.conf`, parola în `/usb/email.parola`. Test: scenariul
  `email` (serverul de probă `tools/email-test-server.py` + `tools/after-email.sh`).
- P6-TUF-96 (rândul 7, 5.3): `diapozitive` — prezentări PowerPoint (`.pptx`) pe tot ecranul, citite și desenate de
  `src/pptx.rs` (scris de la zero după ECMA-376: aspectele și masterul, textul cu stiluri și liste, formele, grupurile,
  pozele, tabelele, culorile temei); `info`, `text [n]`, `poza <n> <iesire.png>`. Test: scenariul `diapozitive`
  (+ `tools/after-diapozitive.sh`: culorile pozelor scrise în OS, citite din Linux).
- P6-TUF-19: `notite` — notițe cu text și liste de bifat, salvate singure în `notite/nota-NNN.md` (Markdown `- [ ]`):
  fereastra (Ctrl+N / Ctrl+T / Ctrl+S / Ctrl+D = mută în `notite/sterse`) sau `notite lista|arata|noua|adauga|sarcina|bifeaza`.
  Test: scenariul `notite`.
- P6-TUF-18: `captura` — poza ecranului sau a ferestrei de sus, în PNG (`png_fa.rs`, apelul nou `SYS_SCREEN_CAPTURE`):
  fereastra (e / f / întârziere 3 s) sau `captura ecran|fereastra [fisier] [--dupa N]`; fără cursor și fără fereastra
  capturii. Test: scenariul `captura` (+ `tools/after-captura.sh`).
- P6-TUF-17: `calculator` — obișnuit + științific + conversii de unități (`mate.rs`, de la zero): `calculator 2^10`,
  `calculator 5 km in mi` din terminal sau fereastra cu butoane (Enter = calculează, `ans` = ultimul rezultat,
  deg/rad). Test: scenariul `calculator`.
- P6-TUF-16: `arhive` — ZIP / TAR / TAR.GZ: `arhive lista|scoate|fa ...` sau fereastra (`arhive <arhiva>`, Enter = scoate
  tot); nu scrie în afara dosarului nou și nici peste ce există. `heap_mare!` = heap mic + `mem_map` pentru blocuri mari.
  Test: scenariul `arhive` (+ `tools/after-arhive.sh`).
- P6-TUF-15: `imagini` — vizualizator PNG / JPEG / BMP (`jpeg.rs`, `bmp.rs` noi, de la zero): n / p = următoarea / anterioara din
  dosar, + / - / 0 / 1 = mărire, r = rotire, săgeți = mutare. Test: scenariul `imagini`.
- P6-TUF-32: `cauta` — căutare instantă în fișiere: rezultatele se schimbă la fiecare literă tastată.
  - **Nume:** un index de nume al stickului și al discului, păstrat în `/tmp` pe sesiune.
  - **Conținut** (Tab): un index de cuvinte al fișierelor text, cu rândul găsit afișat.
  - Diacriticele și literele mari nu contează. Enter deschide fișierul cu programul potrivit (`opener.rs`, folosit și de Fișiere), Dreapta deschide dosarul.
  - `cauta nume …`, `cauta continut …`, `cauta index`. În lansator, Tab trimite textul tastat la căutare.
  - Test: scenariul `cauta`.
- P6-TUF-31: `putere` — profilul de putere (economic / echilibrat / performanță), **doar alegerea și afișarea**:
  - se salvează în setări (`putere`), păstrând celelalte rânduri;
  - apare în bara desktopului și în Setări → Sistem;
  - nimic nu se schimbă încă pe calculator (efectul așteaptă paza termică a centrului).

  `putere info`, `putere <profil>`. Test: scenariul `putere`.
- P6-TUF-30: `confidentialitate` — pagina de confidențialitate, **doar afișare**, cu cinci pagini:
  - **Programe:** ce are voie fiecare program pornit (promisiuni, căi vizibile, secrete; „poate tot” când nu și-a pus limite);
  - **Secrete:** fișierele secrete prezente (doar numele) și cine le folosește acum;
  - **Module:** fără limite proprii până la P6-TUF-27;
  - **Urme:** /tmp, pagini web, coș, istoricul terminalului, conversații Kronos, rapoarte; `f` le deschide în Fișiere;
  - **Refuzuri:** ultimele refuzuri din jurnal.

  `confidentialitate text` scrie totul ca text. Apelul `sysinfo` 7. Test: scenariul `confidentialitate` (cu `hello limitat`).
- P6-TUF-29: `discuri` — discurile văzute de OS, **doar citire**: SSD NVMe, discuri SATA, stickuri; partițiile (fâșie +
  rânduri: tabelă, tip, format, mărime, unde e montată, `cyber.rw`), cât e de plină fiecare partiție montată și sănătatea
  spusă de disc (NVMe: jurnalul de sănătate; SATA: SMART), cu verdict bun / atenție / rău. `discuri lista`,
  `discuri sanatate <n>`. Apelul nou `SYS_DISKS` (50). Test: scenariul `discuri` (NVMe + SATA + stick; sumele discurilor
  la fel înainte și după).
- P6-TUF-14: `harta` — harta spațiului pe disc (volumul plin cât, fâșie colorată, dosarele cele mai mari primele; Enter =
  intră, Backspace = sus, f = în Fișiere). Apelul nou `fs_space`. Test: scenariul `harta`.
- P6-TUF-13: `settings` — 6 panouri (Ceas și limbă, Rețea, Sistem, Fișiere, Jurnale, Programe) și căutare sus (scrii, Enter =
  la panoul primului rezultat; Esc golește, apoi închide). Test: scenariul `setari`.
- P6-TUF-12: `lansator` — căutare și pornire de programe (după nume, titlu, la ce folosesc); butonul „Cauta” de pe
  bara desktopului sau o literă scrisă pe desktop îl deschid. Test: scenariul `lansator`.
- P6-TUF-11: un program căzut (excepție sau panică) lasă `raport/cadere-<program>.txt` și un anunț roșu pe bara
  desktopului (clic = ascunde); `caderi` în shell; `hello cade` / `hello panica` = căderi de probă. Test: scenariul `cadere`.
- P6-TUF-08: `despre` are butonul „Versiunea anterioara” (`v` de două ori) = `porneste vechi` (versiunea de acum și cea din
  `boot/vechi/` își schimbă locul; refuzat cât placa poate fi ocupată). Test: scenariul `revenire-aleasa`.
- `despre` — „Despre sistem” (P6-TUF-06): versiunea OS-ului și hardware-ul exact (calculator, procesor, memorie, ecran,
  placă video, rețea, discuri, de cât merge, temperatura), fără numere de serie sau adrese. `s` salvează textul în
  `raport/despre-sistem.txt`. Idee luată din ferestrele „Despre” din Windows / Ubuntu, cod scris de noi. Test: scenariul
  `despre` (captura `tests/screens/despre.png`).
- `editor [fișier]` — editor de text: scriere, săgeți, Home, End, Backspace, Delete; Ctrl+S salvează, Ctrl+Q iese
  (de două ori dacă sunt modificări nesalvate); fișiere UTF-8 până la 64 KiB. Managerul de fișiere deschide aici
  fișierele care nu sunt programe.
- `settings` — setări: fusul orar al ceasului (desktopul îl folosește) și aranjamentul tastaturii (se aplică după P4-12),
  salvate în `/disk/config/settings.toml` (`src/settings.rs` le citește). Test: scenariul `editor`.
- `terminal` — shell-ul nucleului într-o fereastră (aceleași comenzi ca în consolă); programele pornite cu `run`
  scriu tot acolo; `exit` sau închiderea ferestrei îl termină. Test: scenariul `terminal`.
- `network` (P5-05) — aplicația „Rețea”: placa (MAC), adresa, masca, ruta, DNS-ul, cât mai ține adresa DHCP, pachetele;
  o căsuță pentru ping (adresă sau nume, Enter = 4 ping-uri). Test: scenariul `appnet` (captura `tests/screens/appnet.png`).
- `agent ping | cheltuieli | <întrebare>` (P6-202, comanda C-166 pasul 1) — **agentul de bord**: Claude prin API
  (clientul P6-04, `src/claude_api.rs`, peste TLS-ul nostru), pe creditul API lunar. Cheia doar în `claude.cheie`
  (fișier secret: îl vede doar programul care îl cere, P6-23; ascuns și în rapoarte), setările în `agent.setari`
  (rânduri `nume = valoare`: `model` — implicit `claude-opus-5-5`, `max_tokens`, `plafon_zi` în $ — implicit 40,
  `pret_intrare` / `pret_iesire` în $ pe milion de simboluri — implicit prudent 15 / 75, `cheie`), căutate în `/usb`,
  apoi `/disk`, apoi `/etc`; dosarul agentului e `<acolo>/agent/`. Fiecare răspuns e socotit din `usage` (intrare +
  cache × prețul de intrare, ieșire × prețul de ieșire) și scris în `agent/cheltuieli.txt`; la plafonul zilei agentul
  refuză cererea fără s-o trimită și scrie rândul `PLAFON` în registru. Din shell (consolă și remote): `agent ...`.
  **Uneltele (P6-203, pasul 2), doar citire, hotărâte de OS:** `fisiere`, `citeste` (în `/usb`, `/disk`, `/tmp` și
  dosarul agentului; cheile nu se văd), `citeste_jurnal`, `stare`, `ruleaza` (doar lista albă din `src/agent_tools.rs`:
  `ls`, `mem`, `uptime`, `lspci`, `lsusb`, `discuri`, `net`, `cpu`, `hw`, `log …`, `usb timp`, `lucrare stare [nume]`,
  `antrenare punct <cale>` (P6-421: antetul unui punct de control, doar sub `/disk`, `/usb`, `/tmp`, fără `..`),
  `porneste`, `hub stare|comenzi|decizii`). Fiecare întrebare e păstrată în `agent/sesiuni/<data-ora>.txt`.
  Test: scenariul `agent` (imitația API-ului `tools/claude-test-server.py`).
- `kronos-calcul [n]` (P6-19, comanda C-16) — calculul lui Kronos pe procesor, cu operațiile bibliotecii `gpu-compute` din
  proiectul Cyber-GPU (backend CPU, fixat pe `41e44ba`): un bloc de tip Kronos (embedding, layernorm, QKV, atenție cauzală,
  MLP cu GELU, logit-uri, cross-entropy; greutăți bf16) calculat o dată cu referința bibliotecii pe un fir și o dată pe `n` fire
  (implicit: toate nucleele pornite) — **toleranță 0** (biblioteca promite rezultate identice bit cu bit); apoi un matmul 128³:
  referința, `kernels::matmul_blocked` pe 1 și n fire (toleranță 0) și nucleul nostru vectorial (AVX2+FMA / AVX2 / SSE2, în
  assembler: ținta `x86_64-unknown-none` nu permite `target_feature` cu SSE) pe 1 și n fire — cu FMA toleranța e
  `|dif| <= 1e-5·(1+|ref|)`, fără FMA 0. Afișează timpii pe 1 și pe n fire; cod 0 dacă totul e în toleranță.
  Timpii din QEMU nu spun nimic despre hardware (AVX e emulat încet). Test: scenariile `kronos-calcul` (`-smp 4 -cpu max`)
  și `kronos-calcul-1` (un nucleu, SSE2).
- `kronos` (P6-27, comanda C-25) — modelul Kronos adevărat în OS: motorul nostru KGR1 (`src/kgr.rs`, scris după specificația
  din hub `integrare/kronos/format_greutati.md`, fără codul Kronos) citește un fișier `.kgr` (F32 sau Q8_0) întreg în memorie,
  verifică SHA-256 (față de `--suma <hex>` sau `<model>.kgr.sha256`; suma greșită = refuz, cod 3), apoi face pasul înainte
  strat cu strat (LayerNorm, QKV, atenție cauzală cu memoria cheilor/valorilor, MLP cu GELU exact, logit-uri pe `emb_token`)
  pe toate nucleele, cu vectori AVX2+FMA (în assembler) sau scalar. `exp`/`sqrt`/`erf`/GELU vin din `gpu-compute`.
  `kronos --simboluri 1,2,3 [--n 32] [--model <cale>] [--fire n] [--fara-vector]` continuă textul (greedy) și arată
  simbolurile pe secundă; modelul implicit: vezi „Modelele cunoscute” mai jos. `kronos --verifica <model> <ref>` compară
  cu un fișier de referință (logit-uri în toleranța `1e-4·(1+|ref|)`, continuarea greedy identică).
  Memoria cheilor/valorilor stă într-o zonă `mem_map` separată de heap (modelul #459 cere 36 MiB).
  **Textul direct (P6-27b):** `kronos [--n 32] Ana are mere.` codează textul cu tokenizerul din fișier (`src/bpe.rs`, cheia
  `tokenizer.bpe`: octeți + îmbinări BPE + simboluri speciale, pre-tokenizarea în 6 variante cu clasele de litere din Python,
  grupele fixe de cifre ale regulilor `ws`), continuă greedy, scrie textul pe măsură ce vine (ține octeții unei litere
  neterminate) și se oprește la `<|endoftext|>`. Shell-ul taie la spații, deci cuvintele se lipesc la loc cu un spațiu.
  `kronos --codeaza <text>` arată doar simbolurile și decodarea înapoi.
  **Pe placă (`--gpu`, P6-99):** după ce placa a generat textul, nucleul îi cere programului logit-urile fiecărei poziții (apelurile
  43/45) și le judecă la fel de strict ca înainte; motorul rapid (toate nucleele, AVX2) înlocuiește motorul de referință al
  nucleului (1 nucleu, ~3,85 s pe poziție la #513). `--verificare-nucleu` = verificarea veche; `--gpu-sim --strica-verificarea N`
  (doar test) strică intenționat poziția N, ca refuzul să se vadă.
  **Asistent (P6-61, C-84):** `kronos --intreaba <întrebare> [--istoric <cale>]` — ultimele schimburi din istoric (implicit
  `<dosar>/conversatie.txt`) + `Intrebare: …\nRaspuns:`, răspuns până la primul rând nou, schimbul adăugat în istoric.
  `kronos --conversatie` (P6-65, C-87): același lucru pentru mai multe întrebări tastate (`Tu: `, apelul 44 `read_line`), modelul
  încărcat o singură dată; `\` la capăt = rândul continuă; rând gol sau `gata` = sfârșit. Refuzat în bucla automată și din hub. Clasele de caractere (`src/unicode.rs`) sunt generate
  de `tools/gen-unicode.py` (Python 3.13, Unicode 15.1); JSON-ul mare se citește fără arbore (`src/jscan.rs`), fiindcă heap-ul
  programelor e first-fit și 100.000 de alocări mici ar dura zeci de secunde în QEMU.
  `kronos --vectori <vectori.json> f32|q8_0` = vectorii oficiali Kronos (hub `integrare/kronos/vectori/`, copiați în
  `tests/kronos/`): suma SHA-256, codarea și decodarea celor 3 texte, argmax pe fiecare poziție, logit-urile ultimei poziții
  (abatere absolută ≤ 1e-4 la F32, ≤ 1e-3 la Q8_0, toleranța declarată de Kronos), 5 simboluri greedy cu și fără memoria
  cheilor/valorilor și textul lor. Inspirație: descrierea tokenizerului din specificația Kronos; niciun cod străin.
  Test: scenariile `kronos-kgr` (2 nuclee, AVX2) și `kronos-kgr-1` (1 nucleu, scalar), pe modelul minuscul cu greutăți
  aleatoare din `tests/kronos/` (`tools/kgr-mini.py`) și pe vectorii oficiali (`mic_f32.kgr`, `mic_q8_0.kgr`, `vectori.json`);
  `tools/build.sh` le pune pe discul de test la `/kronos` doar în build-urile `test-kronos-*`.
  **Modelele cunoscute (P6-38, C-46; P6-60, C-82):** `kronos` știe de **#513** (`kronos_513_q8_0.kgr`, modelul Kronos pentru OS din
  6 nov), de **#477** (`kronos_477_q8_0.kgr`, rezerva) și de **#459** (`kronos_459_q8_0.kgr`, rezerva): SHA-256 și cele 3 texte de control cu primele 5 simboluri greedy, din hub
  `integrare/kronos/MODEL.md`. Modelul implicit din `/usb/kronos/` (sau `--dosar <cale>`): întâi #513, apoi #477, apoi #459, apoi primul `*.kgr`.
  Fără `--suma` și fără `<model>.kgr.sha256`, un fișier cu numele unui model cunoscut e verificat cu suma lui din tabel.
  `kronos --control` rulează cele 3 texte pe modelul recunoscut după sumă → „CONTROL: TRECE (#513 …)” sau „NU TRECE” (cod 1);
  pe un model necunoscut: cod 1. Test: tot în `kronos-kgr*` (`--control` pe `mic_q8_0.kgr`, care e și el în tabel; copii ale modelului
  minuscul numite ca modelele mari în `/kronos-513`, `/kronos-477`, `/kronos-459` → alese în ordinea cerută și refuzate de suma din tabel, cod 3).
  **Viteza (P6-29, comanda C-29):** firele lucrează într-un **bazin pornit o dată** (înainte: fire noi la fiecare produs,
  49 de produse pe simbol); lucrul se dă printr-un contor de generație, firele așteaptă cu `pause` (și `yield` din când în
  când, niciodată somn de 10 ms); fiecare rând al rezultatului e calculat de un singur fir, deci rezultatul e același bit cu bit
  pe orice număr de fire. Atenția se împarte pe (poziție, cap) în același bazin. `kronos --profil <text>` arată, după
  generare, unde s-a dus timpul simbolurilor noi (cicluri TSC): produsele qkv / proiecție / fc / ieșire pe straturi, capul de
  ieșire, atenția, restul, așteptarea firelor, afișarea pe ecran, argmax — în ms, ms/simbol, procente și GB/s de greutăți.
  **P6-43 (C-59):** `par` așteaptă **doar firele care au o parte de lucru** (generația și numărul de părți într-un singur cuvânt
  atomic), fiecare fir semnalează „gata” pe linia lui de cache (fără contor comun), iar când firele programului nu sunt mai multe
  decât procesoarele, cele care așteaptă nu mai cedează procesorul la ~4000 de pauze (abia la ~65 000, câteva ms). `--profil` are rândul
  „bariere: N pe simbol, … us în medie”, `kronos-calcul --cauta` rândul „bariera goala pe N fire”, `kronos --test-fire N` verifică
  bazinul (200 de lucrări cu 1..N părți, fiecare element scris o dată).
  `kronos --repetitie <p>` (opțional, implicit oprit): logit-ul fiecărui simbol deja apărut se împarte la `p` (dacă e pozitiv)
  sau se înmulțește (dacă e negativ) înainte de alegere; fără opțiune, alegerea e greedy simplă, ca înainte.
  **P6-45 (C-59, ideile lui Adrian):** `--profil` desparte așteptarea pe barieră în „trezire” (lucrarea publicată → ultimul fir pornit),
  „așteptat cel mai lent” (prima parte gata → ultima) și „adunare” (ultima parte gata → firul principal o vede), din ora TSC a fiecărui fir.
  `--bucati N` (sau `bucati = N` în reglaj): fiecare împărțire e tăiată în N bucăți pe fir, iar firul care termină ia următoarea bucată
  dintr-un contor comun (nimeni nu stă după cel lent); fiecare element tot de un singur fir, cu același cod → aceleași simboluri.
  Test: `kronos --test-fire 6 --bucati 8`, `--verifica … --fire 4 --bucati 8`, `--control --fire 3 --bucati 4` (scenariul `kronos-kgr`).
  **P6-45 pașii 4–5 (ideile 3 și 5):** `--bloc` (sau `planificare = bloc` în reglaj): un simbol generat = **un singur bloc**
  (`kgr::run_block`): toate calculele lui (pe strat: qkv → atenție → proiecție → fc → ieșire MLP, apoi capul) sunt date firelor deodată;
  fiecare fir ia bucăți din contorul comun al etapei, iar firul care termină ultima bucată face partea scurtă de după (adunare + LayerNorm)
  și deschide etapa următoare — fără firul principal care adună și republică (o singură împărțire pe simbol în loc de ~49).
  Fiecare valoare tot cu aceeași funcție → aceleași simboluri. `kronos-calcul --cauta` măsoară blocul cu 1/2/4/8 bucăți, pe firele alese
  și cu **un procesor liber** (toate minus unul), și îl scrie în reglaj doar dacă e cu peste 1 % mai rapid.
  Test: `kronos --test-fire 6 --bloc`, `--verifica … --fire 4 --bloc`, F32 `--fire 3 --bloc --bucati 8`, `--control --fire 3 --bloc`,
  `--profil --bloc` (scenariul `kronos-kgr`); `kronos-reglaj` cere rândul „un bloc pe simbol”.
  **P6-47 (C-67, qkv și proiecția mai lente decât fc/MLP):** în bloc, qkv, proiecția, fc și ieșirea MLP au deja aceeași formă de cod
  (aceeași funcție `output`, bucăți din contorul etapei); diferența apare doar la rularea reală, nu în `--cauta` (acolo tot modelul =
  2088 µs/simbol, în rularea reală produsele = 4,85 ms). Ca să vedem de ce, `--profil` arată acum pentru fiecare etapă a blocului,
  văzută de TOATE firele: timpul pe etapă al firului 0, lucrul împărțit la fire (cât ar dura cu toate firele ocupate), câte fire
  au lucrat, cât de târziu a început ultimul fir după deschiderea etapei și cedările procesorului în așteptări; plus câte procesoare
  sunt și după câte pauze cedează un fir care așteaptă. Pe 4 nov: 32 729 cedări în 315 ms (~520 pe simbol) — bănuiala: firele care
  cedează procesorul ajung târziu la etapele următoare. De încercat: `--fara-cedari` (firele nu cedează niciodata; refuzat dacă sunt
  mai multe fire decât procesoare). Fără blocul de simbol, „atentia” e acum despărțită de „produs qkv” (timpul firului 0 pe capetele lui).
  Test: `--profil --bloc` (rândurile „etapa …”), `--fara-cedari` refuzat cu 3 fire pe 2 procesoare, `--control --fire 2 --bloc --fara-cedari`.
- `kronos-calcul --cauta [--emb E] [--iesire <dir>]` (P6-28, comanda C-27, `src/cauta.rs`) — primul pas spre „OS-ul care se
  reglează singur”: încearcă variante ale produsului din motorul KGR1 (vectori AVX2+FMA sau scalar; 1, 2, 4, … fire și toate
  nucleele; ordinea buclelor t-j sau j-t) pe o matrice Q8_0 [4E, E], pe 1 rând (generare) și pe 16 rânduri (citirea textului).
  **Fiecare variantă e verificată față de un calcul de control în float64** (toleranța `1e-5·(1+Σ|w·x|)`); una greșită e
  aruncată oricât de rapidă ar fi. Timpul se măsoară cu numărătorul de cicluri al procesorului (TSC), calibrat pe ceasul de
  10 ms. Cea mai bună variantă (scor = 16 × un rând + 16 rânduri) se scrie în `<dir>/reglaj-<procesor>.txt` (implicit
  `/usb/kronos`, stick-ul trebuie să aibă `cyber.rw`); `kronos` îl citește la pornire (`--reglaj <cale>` pentru alt fișier;
  `--fire`/`--fara-vector` au întâietate). Singura scriere e acel fișier. Idee: „autotuning” (tinygrad BEAM, ATLAS), cod scris
  de noi. AVX-512 nu e încă printre variante (QEMU nu-l are, deci n-ar avea test). Test: scenariul `kronos-reglaj`
  (`--test-stricat` adaugă o variantă stricată intenționat, care trebuie respinsă; `after-kronos-reglaj.sh` citește fișierul
  de pe imagine).
  **Pe dimensiunile modelului (P6-29, C-29):** dacă e un `.kgr` pe stick (`--model <cale>`, implicit primul din `<dir>`), se
  citesc doar primii 4 MiB (cheile: straturi, E, vocabular, F32/Q8_0) și fiecare variantă corectă se mai măsoară pe toate
  produsele unui simbol generat de acel model (qkv, proiecție, fc, ieșire pe fiecare strat + capul), cu greutăți aleatoare de
  aceleași mărimi (în memorie cât modelul); capul se verifică și el față de control. Alegerea se face atunci pe model.
  Numărul de fire încercat: 1, 2, 4, …, jumătate din procesoare (un fir pe nucleu fizic, cu Hyper-Threading) și toate.
- `fetch <nume> [port] [cale]` (P5-05) — descarcă o pagină web prin HTTP (TCP) și o scrie (fără antet); cod 0 dacă serverul a răspuns 200.
  `fetch https://<nume>[:port][/cale] [adresă]` (P5-16) — la fel prin HTTPS (TLS 1.3, biblioteca `tls/`): certificatul
  serverului se verifică față de certificatele din `/etc/certs/` (DER), ora din ceasul RTC (luată ca UTC), cheile din
  apelul de sistem `random`. `adresă` = unde se conectează în loc să caute numele (numele tot trebuie să fie în certificat).
  `/etc/certs/` are rădăcinile reale (lista Mozilla, P6-02); se citește doar fișierul emitentului căutat (`src/https.rs`).
  Testul `https` adaugă rădăcina de test; `https-real` (doar cu internet, în CI) descarcă example.com și api.github.com.
- `web <adresă>` (P6-53, C-68 F6a) — **browserul text**: descarcă o pagină prin HTTPS (sau HTTP simplu; un nume fără
  `https://` primește `https://`) și o arată ca text: titlul, titlurile (`#`, `##`), paragrafele, listele (`*`, `1.`),
  tabelele simple (celule despărțite prin ` | `), citatele (`> `), textul preformatat, imaginile (doar textul `alt`) și
  **legăturile numerotate `[N]`**, listate cu adresa completă la sfârșitul paginii. Scripturile, stilurile și restul
  `<head>` nu se arată; paginile făcute de JavaScript nu se văd (treapta a: pagini simple și documentație).
  **CSS de bază** (F6b, P6-61): ce ascunde pagina nu se arată — atributul `hidden`, `style="display:none"` /
  `visibility:hidden` și regulile din `<style>` cu selectori simpli (`p`, `.clasa`, `#id`, `p.clasa`, liste cu virgulă);
  regulile din `@media` și selectorii compuși sunt ignorați (mai bine arată prea mult decât să ascundă din greșeală).
  Câmpurile de formular din părțile ascunse se trimit totuși, ca în browserele obișnuite. Test: scenariul `web` (pagina `/stil`).
  **Imagini** (F6b, P6-61): `web --imagini` listează imaginile ultimei pagini; `web --imagine N` o descarcă pe a N-a și o
  arată într-o fereastră (micșorată dacă e mai mare de 640x480; Esc sau q închide). Deocamdată doar **PNG** (toate
  tipurile de culoare, 1–16 biți, cele 5 filtre, transparența peste alb; nu cele întrețesute); JPEG/GIF/WebP sunt
  recunoscute și refuzate cinstit. Decodorul (`src/png.rs`: DEFLATE după RFC 1950/1951 + PNG după specificația W3C)
  e scris de noi, fără cod din zlib/libpng; verificat față de Pillow pe 28 de fișiere și cu 21 000 de fișiere stricate
  (fără cădere). Test: scenariul `web` (PNG 48x32 făcut de server cu zlib, suma pixelilor, captura `tests/screens/web-imagine.png`).
  `web <N>` deschide legătura N a ultimei pagini, `web --pagina P` arată pagina de ecran P fără să descarce din nou,
  `web --legaturi` toate legăturile. Opțiuni: `--linii L` (rânduri pe pagină de ecran, 40), `--latime W` (78),
  `--adresa A` (doar teste). Urmează redirecționările (cel mult 5). Ultima pagină se păstrează în `/tmp/web/`
  (`pagina.txt`, `legaturi.txt`, se pot citi și cu `cat`). Analizorul HTML (`src/html.rs`) e scris de noi, tolerant
  (marcajul stricat devine text sau e ignorat); sursa ideilor: doar specificația publică WHATWG HTML (nume de etichete
  și de entități). Nu e pe lista albă a modului automat (descarcă din rețea, ca `fetch`). Test: scenariul `web`
  (`tools/web-test-server.py`: pagini HTTPS + HTTP, redirecționare, text simplu, pagină lipsă).
- `claude <întrebare>` (P6-04) — întreabă Claude prin API (`POST /v1/messages`, JSON prin biblioteca `json/`, HTTPS) și
  scrie răspunsul. Cheia: un rând în `/usb/claude.key` — **nu se afișează și nu intră niciodată în repo**. `/etc/claude.conf`
  (opțional, rânduri `nume = valoare`): `model` (implicit `claude-sonnet-5-5`), `max_tokens` (1024), `host`, `port`,
  `address`, `key` (alt fișier cu cheia). Erori pe înțeles: fără cheie, cheie greșită (401), prea multe cereri (429),
  supraîncărcat (529). Test: scenariul `claude-cli`, față de o imitație a API-ului (`tools/claude-test-server.py`,
  verifică antetele și JSON-ul cererii; răspunde „chunked” și cu `\u` în text), fără nicio cheie reală.
- `claude-app` (P6-05) — fereastra „Claude” din meniul Start: conversația sus (Tu / Claude), caseta de scris jos,
  Enter trimite **toată** conversația (același client și aceeași configurare ca `claude`, din `src/claude_api.rs`),
  „Claude se gândește...” cât așteaptă; săgețile sus/jos derulează, Esc închide. Erorile (fără cheie, 401, fără rețea)
  apar în conversație cu roșu și nu se trimit. Test: scenariul `claude-app` (captura `tests/screens/claude-app.png`).
  Nu salvează încă conversația (pasul opțional din plan).
  **Uneltele lui Claude (P6-06, `src/claude_tools.rs`):** Claude poate cere `read_file` (cel mult 32 KiB), `list_dir`,
  `write_file` și `run_command` (în shell-ul aplicației, așteaptă cel mult 10 s, ieșirea tăiată la 8 KiB). Citirea și listarea
  se fac direct; **scrierea și rularea apar într-o casetă cu exact ce se va face, cu „Da (D)” / „Nu (N)”** — fără „Da” nu
  se face nimic. Căile sunt limitate la `/disk`, `/usb`, `/tmp` (fără `..`); o scriere în altă parte e refuzată fără să
  întrebe. Fiecare unealtă apare în conversație („Unealta: …”). Test: scenariul `claude-tools` (imitația API-ului cere pe
  rând fiecare unealtă; „Nu” la prima scriere, „Da” la a doua și la comandă; discul e verificat după, cu `mtype`/`fsck.fat`).
- `udp <adresă> <port> <text>` (P5-05) — trimite textul într-o datagramă UDP și scrie răspunsul (așteaptă 3 s).
- **Rețea (`src/net.rs`):** `resolve(nume)`, `TcpStream::connect/write_all/read`, `UdpSocket::bind/send_to/recv_from`,
  `info()`, `ping()`, `parse_ip()`; fără heap. Socket-urile se închid când obiectul dispare (și când programul iese).
- **Ferestre (`src/gfx.rs`):** `Window::open(titlu, l, î)`, `Canvas` (imaginea în memoria programului, `fill`),
  `present`/`present_all`, `draw` (o imagine mică oriunde în fereastră), `fill`, `Canvas::text` (același font ca
  nucleul), `Window::open_desktop`, `wait_event_for(ms)`, `wait_event()` → `Event::Key(c)` sau `Event::Click { x, y, buttons }`, `close()`.
- **HTTPS (`src/https.rs`):** `open(program, gazdă, port, adresă, buffer)` → (`Tcp`, `Tls`) cu certificatul verificat
  față de `/etc/certs` (`EtcCerts`), `now()` (ora pentru certificate).
- **Heap (`src/heap.rs`, P6-04/P6-05):** `cyber_user::heap!(MĂRIME);` dă programului un alocator peste o zonă statică, ca
  să poată folosi `alloc` (Vec, String, JSON). Blocuri cu antet de 16 octeți. Blocurile mici (până la 1 KiB) eliberate
  stau în liste pe mărimi și se refolosesc imediat. Celelalte se caută din locul unde s-a oprit căutarea trecută,
  unind vecinii liberi pe drum. Când zona pare plină, listele se dau înapoi și totul se unește. Merge deci și pentru
  aplicații care rulează mult (chatul), iar o pagină Wikipedia (sute de mii de blocuri) nu mai durează minute.
  `heap_mare!` (`Mixed`) dă blocurilor de 1 MiB sau mai mult regiuni proprii (`mem_map`). Când zona lui e plină, cere
  zone noi de 16 MiB, până la 32 de zone.
  Verificat pe gazdă: 200 000 de alocări, eliberări și realocări la întâmplare, de 6 ori. Conținutul rămâne neatins
  și totul e liber la final. 1 milion de blocuri mici durează ~50 ms. `Mixed` pornește de la 1 MiB, crește și
  trece prin 300 000 de operații.
  De la K6-04 heap-ul are o încuietoare: firele unui program pot aloca în același timp (verificat în `/bin/fire`).
- **Fire (`cyber_user::thread`, K6-04):** `spawn(f, arg, stivă)` / `spawn_with_stack(f, arg)` (stivă de 256 KiB din `mem_map`)
  pornesc `f(arg)` pe un fir nou al programului (aceeași memorie, pe toate nucleele); `join(id)` dă valoarea întoarsă de `f`;
  `exit(cod)` oprește doar firul. `cyber_user::exit` dintr-un fir oprește tot programul. Stivele din `mem_map` se pot elibera
  după `join` (`mem_unmap` dă `-23` cât timp alte fire rulează).
- **Biblioteca** are și `text::Line` (text fără heap), `mem_info`, `programs`, `kill`, `create`, `remove`, `spawn`, `spawn_with` (program + un argument), `wait`, `settings` (citirea setărilor), `list`, `time`, `screen_size`, și `open`, `read`, `close`, `stat`, `args()` (argumentele programului) și `error_text`.
- **Cum se testează:** scenariul `log` (`hello din ELF`, `test: ELF OK`).
- **Depinde de:** apelurile de sistem ale nucleului (`kernel/src/syscall/README.md`).
- `actualizeaza [--forteaza]` (P6-08) — actualizează sistemul de pe stick: întreabă GitHub de ultimul Release (`os-<număr>`,
  P6-07; API `releases/latest`, apoi fiecare fișier cu `Accept: application/octet-stream`, urmând redirecționarea către
  stocarea GitHub — tokenul se trimite doar API-ului), verifică fiecare fișier cu `SHA256SUMS`, îl scrie ca `<nume>.nou`
  și îl citește înapoi; abia când toate sunt bune: vechiul devine `.vechi`, noul îi ia numele, vechiul se șterge, apoi
  golirea memoriei stick-ului (apelul `sync`). Dacă ceva pică înainte, stick-ul rămâne neatins; o actualizare oprită la
  mijloc e reparată la pornirea următoare a comenzii (`.vechi` → numele lui). Dacă `VERSIUNE` de pe stick e aceeași:
  „nimic de făcut” (`--forteaza` rescrie oricum). Tokenul GitHub: un rând în `/usb/github.token` (depozitul e privat;
  drept de citire ajunge) — nu se afișează. Stick-ul trebuie marcat pentru scriere (`cyber.rw` în rădăcină).
  `/etc/update.conf` (opțional): `repo`, `host`, `port`, `address`, `token`, `dir`. Din Setări: butonul „Actualizeaza”
  deschide un terminal care rulează comanda (`terminal <comandă>` scrie comanda în shell la pornire).
  Test: scenariul `update`, față de o imitație a GitHub (`tools/update-test-server.py`: API + stocare, ca la un depozit
  privat), fără token, cu o sumă greșită, cu o actualizare întreruptă de reparat, apoi actualizarea și „la zi”;
  `tools/after-update.sh` compară discul cu fișierele versiunii.
- `gh-trimite <fișier> <proprietar/depozit> <cale> [mesaj]` (P6-09) — pune un fișier într-un depozit GitHub prin API-ul
  „contents”: `GET` întâi (dacă există: `sha`-ul lui; dacă e deja identic, nu trimite nimic), apoi `PUT` cu conținutul în
  base64 (`cyber_json::base64`), mesajul commit-ului (implicit „Din Cyber Universe: <cale>”) și `sha`-ul. Cel mult 1 MiB.
  Tokenul: același `/usb/github.token` (pentru trimitere trebuie „Contents: Read and write” pe depozitul ales); nu se
  afișează. `/etc/github.conf` (opțional): `host`, `port`, `address`, `token`. Claude îl poate folosi din chat prin unealta
  `github_push` (cu confirmarea lui Adrian pe ecran, ca la scriere și rulare). Clientul HTTPS comun cu `actualizeaza`:
  `src/http_client.rs`. Test: scenariul `ghpush` față de `tools/ghpush-test-server.py` (fără token, token greșit, fișier
  nou cu diacritice, „deja la fel”, fișier existent cu `sha`, nume cu spațiu, 300 KB, cale cu `..`); unealta: `claude-tools`.
  `gh-trimite --rapoarte [dosar]` (P6-61, C-84): rapoartele din `/usb/raport` care nu sunt în `trimise.txt` → hub
  (`hub =` în `/etc/github.conf`, implicit `Adriancu91/Cyber-hub`), la `rezultate/os-automat/<data>/<nume>`; fără token cod 2.
  Nucleul îl pornește după `raport`, `gpu lant` și la comanda `trimite`. Test: tot în `ghpush`.
  P6-86 (C-117): din `raport/uhl/<calculator>/<sesiune>/` (comanda `analiza`) pleacă DOAR `inventory.redacted.json` și `report.txt`
  (la `rezultate/os-automat/<data>/uhl/<calculator>/<sesiune>/`); `inventory.json`, cu seriile, nu pleacă niciodată. Test: `ghpush`.
- `gh-ia --hub [comenzi [proiect] | stare [proiect] | decizii]` (P6-61, C-84) — citește Cyber Hub și arată pe ecran comenzile
  proiectului (ultimele 8, cu rândurile `stare`), `stare/<proiect>.md` sau ultimele 40 de rânduri din `DECIZII.md`. Comanda shell `hub`. Test: `ghpush`.
- `gh-ia --hub-ia <cale> <fișier>` (P6-64, C-87) — un fișier din hub pe disc; nucleul îl folosește la `hub ruleaza`
  (`integrare/cyber-universe/os-comenzi.md`, lista albă în `kernel/src/shell/hubcmd.rs`). Test: `ghpush`.
- F8 (P6-61): `gh-trimite --ramura os/<nume> …` (commit pe o ramură `os/…`, făcută din `main` cu API-ul „git refs” dacă
  lipsește; `main` refuzat) și `gh-ia --lista <depozit> [dosar] [--ramura r]`. Test: `ghpush` (serverul de imitație are ramuri).
- `git` (P6-TUF-62, coada #60 a laboratorului, pașii 1–3, doar local): `status`, `diff`, `adauga`, `commit`, `log`, `show`,
  `ramuri`, `init` pe depozite Git obișnuite (`.git`), cu `-C <dosar>` sau singurul depozit din `/usb/proiecte/`.
  Codul e în `src/git.rs` (obiecte libere și din pachete cu delte OFS / REF, `packed-refs`, indexul v2 / v3,
  `.gitignore`), `src/sha1.rs` și `png::zlib_counted`; autorul din setări (`git_autor`). Teste: scenariul `git`
  (+ `tools/after-git.sh`: `git fsck --strict` și `git status` pe TUF) și `tools/git-nativ.sh` (nativ, față de `git`).
