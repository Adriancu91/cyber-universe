# shell — linia de comandă

- **Ce face:** după pornire apare promptul `cyber> `. Se scrie o comandă de la tastatură (Backspace șterge), Enter o rulează.
  Tot ce afișează merge pe ecran și pe portul serial.
- **Comenzi:** `help`, `ls [director]`, `cat <fișier>...`, `run <program> [argumente]` (din `/bin` dacă nu dai calea;
  shell-ul așteaptă programul și arată codul de ieșire dacă nu e 0), `mem`, `uptime`, `reboot` (prin controlerul tastaturii).
- **Stadiu:** în Faza 2 shell-ul rulează în nucleu (firul 0). Mutarea lui ca program separat se face doar dacă aduce un plus.
- **Depinde de:** `drivers::keyboard::wait_key`, `fs`, `proc`, `mem`, `time`.
- **Cum se testează:** scenariul `shell` — QEMU tastează `help`, `ls /bin`, `mem`, `run cat /etc/motd`, o comandă greșită
  (cu Backspace), `run lipsa`, `uptime`; se verifică răspunsurile. Comanda `test-gata` există doar în build-ul de test
  (închide shell-ul ca testul să se termine). `reboot` nu se testează automat.
- **Surse:** design propriu.
- **Terminal (P4-13):** același shell rulează și pentru fereastra `terminal` (`term.rs`): un fir de shell pe fereastră,
  care citește tastele trimise de fereastră și scrie acolo (inclusiv ce scriu programele pornite cu `run`); `exit` îl închide.
- **La pornire (P4-13):** nucleul normal pornește întâi desktopul (`/bin/desktop`); când desktopul se închide (Esc),
  rulează shell-ul în consola text, ca înainte.

- **`hw` (P3-11):** raport hardware pe o pagină, pentru o singură poză pe un calculator real: procesorul, memoria, de cât
  timp merge, dispozitivele PCI cu driverul care le folosește (`[-]` = fără driver), USB, `/disk` și `/usb`, rețeaua.
  Testat în scenariul `shell`.
- **`log [cuvânt] [n]` (P6-01d):** ultimele n rânduri (implicit 30) din jurnalul nucleului, ținut în memorie (64 KiB), doar cele
  care conțin cuvântul (ex. `log rtl`, `log usb 50`). Pentru calculatoare fără port serial. Testat în scenariul `shell`.
- **`raport` — „cutia neagră” (P6-22, comanda C-22):** scrie pe stick `/usb/raport/AAAALLZZ-<nr>.txt` (primul număr liber):
  data, motivul, versiunea (nucleu, Cyber-GPU, `VERSIUNE` de pe stick), ieșirea lui `hw`, `lspci`, `net`, jurnalele `net`
  (cu rândurile de registre ale plăcilor de rețea), `usb`, `pci`, `gpu`, erorile și avertismentele, apoi tot jurnalul păstrat.
  **Automat:** înainte de prompt, dacă în jurnal a apărut un rând ERR nou și stick-ul e montat cu scriere, se scrie singur un raport
  (cel mult 3 pe pornire). La panică **nu** se scrie (nucleul oprit poate ține încuietorile discului; scrierea ar putea strica stick-ul).
  **Fără chei:** conținutul fișierelor `claude.key`/`github.token` (din `/usb`, `/disk`, `/etc`) și orice cuvânt care arată a cheie
  (`sk-ant-`, `ghp_`, `github_pat_`, `Bearer`, `Authorization:`, `x-api-key:`) devine `[ascuns]`. Captura comenzilor: `emit` scrie
  în raport în loc de ecran cât timp `raport` rulează o comandă pe același fir.
- **Rândurile unei rulări lungi #513 (P6-510, `randuri.rs`):** întâi în `/disk/raport/ciclu-auto-<data>-randuri-513.txt` (discul propriu cu
  `cyber.rw`), apoi copia pe stick; semnele de după (memoria eliberată, testul întors) în `…-randuri-513-semne.txt`. Ce n-a ajuns întreg pe
  stick (fără `.copiat` lângă el) se copiază la lista următoare sau înainte de `trimite`. Test: `auto-randuri`.
- **`trimite` (P6-61, comanda C-84):** rapoartele noi din `/usb/raport` pleacă în hub (`rezultate/os-automat/<data>/`) cu
  `/bin/gh-trimite --rapoarte`; se face singur și după `raport` și după `gpu lant`. Doar dacă există `/usb/github.token` și rețea;
  altfel mesaj clar și rapoartele rămân pe stick. Lista celor trimise: `/usb/raport/trimise.txt`. Test: `ghpush`.
- **`hub [comenzi|stare|decizii] [proiect]` (P6-61):** pornește `/bin/gh-ia --hub` — citește Cyber Hub, nu scrie nimic.
- **`hub stari | acum | note`, `hub nota <text>` (P6-475, C-198 4.6):** `stari` = starea fiecărui proiect pe un ecran
  (rândul „Actualizat” + primele rânduri din „Acum”), `acum` = `ACUM.md`, `decizii` arată acum „În vigoare acum” +
  deciziile noi, `note` = ultimele note scrise din OS; `nota` pornește `/bin/gh-trimite --nota` = un fișier nou în hub,
  `integrare/cyber-universe/note-os/AAAA-LL-ZZ_HHMMSS.md` (ceasul plăcii, UTC), niciodată peste altă notă.
- **`hub ruleaza [--arata]` (P6-64, comanda C-87):** `hubcmd.rs` — ia din hub `integrare/cyber-universe/os-comenzi.md`
  (`/bin/gh-ia --hub-ia`), alege rândurile `- [ ] K-<nr>: <comandă>` încă nerulate (`/usb/hub/facute.txt`, notat înainte de
  rulare), cel mult 20, rulează doar lista albă (a modului automat + `test tot` + `trimite`; `DA`, `hub`, `gpu lant`, `--gpu`,
  `--scrie`, `reboot` refuzate), scrie `/usb/raport/hub-<data>.txt` și face `trimite`. `/usb/hub/la-pornire` = la fiecare
  pornire, pe un fir al sistemului. Test: `ghpush` (+ verificarea listei în `auto`).
- **`hub asculta [--la N]` / `hub opreste` (P6-73, comanda C-104):** `hubcmd.rs` — aceeași rulare în buclă, la fiecare N minute
  (1–60, implicit 2), până la Esc; `/usb/hub/asculta` (gol sau cu numărul de minute) = pornită la pornire pe un fir al sistemului,
  oprită cu `hub opreste`. Fiecare comandă (și cele refuzate) primește răspunsul ei în hub, `integrare/cyber-universe/raspunsuri/K-<nr>.txt`
  (`gh-trimite --raspuns`, doar acel dosar), copie pe stick în `/usb/hub/raspunsuri/`. Test: `ghpush` (3 runde la 1 s, K-5 apoi K-6).
- **`sinc acum` / `sinc <minute>` — sincronizarea `/usb/sincron` ↔ `~/CyberSync` pe TUF (P6-TUF-35):** `sinc.rs` — OS-ul începe mereu; cereri `POST /os/sinc/{lista,trimite,ia,gata}` criptate ChaCha20-Poly1305 cu `hub/sinc.cheie` (altă cheie decât ale panoului), doar spre adrese din rețeaua de acasă, nicio rundă cât placa e ocupată. Comparația pe trei căi o face `tools/panou/sinc.py`; ștergerile doar după clic în panou; ce se înlocuiește merge în `/usb/.cos/sinc/`. Test: scenariul `sinc` (`tools/before-sinc.sh`, `tools/after-sinc.sh`). Idee: Unison/Syncthing (bază + trei căi); cod al nostru.
- **`arata <aplicatie>` — o aplicație pornită, fotografiată și închisă, pentru fila Aplicații a panoului (P6-TUF-43):** `arata.rs` — doar aplicațiile din `APPS` (doar arată lucruri); `/bin/captura ecran` face PNG-ul în `<root>/capturi/panou-<aplicatie>.png`; pe canalul de comenzi al panoului, `panou.rs` îl trimite cu `POST /os/captura` (semnat cu `panou.cheie`, numele inclus). Test: scenariul `aplicatii` (`tools/before-aplicatii.sh`, `tools/after-aplicatii.sh`). Idee: capturile de la distanță ale panourilor de dispozitive; cod al nostru. Nicio captură cât rulează `/bin/seif`, nici dacă pornește între timp: captura se șterge (P6-557).
- **`panou <secunde>` — starea trimisă spre panoul live de pe TUF (P6-TUF-01 pasul 3, C-179):** `panou.rs` — un fir de sistem trimite la fiecare `<secunde>` un `POST /os/stare` semnat (HMAC-SHA-256 cu `hub/panou.cheie`, altă cheie decât `live.cheie`) spre adresa din `hub/panou.conf`; doar citiri; 410 de 3 ori îl oprește. Test: scenariul `panou` (`tools/before-panou.sh`). Idee: balizele de stare ale fermelor de test hardware; cod al nostru. Forma: `docs/LIVE.md`, „Panoul live”.
- **`live <minute>` — canalul viu (P6-108, P6-109, comanda C-159 pasul 1):** `live.rs` — poarta (semnătura HMAC-SHA-256 cu
  `/usb/hub/live.cheie`, numărul exact următor, o singură dată, placa doar cu `permite-live-placa`, ecoul exact) și bucla: deschide
  `live/<sesiune>/` pe ramura `os/live` a hub-ului, întreabă dosarul la 2,5 s cu ETag (`gh-ia --live-dosar`), ia `c-NNNN.json` în
  ordine (`gh-ia --live-ia`), notează în `/usb/hub/live/<sesiune>/jurnal.txt` ÎNAINTE de rulare, rulează cu ieșirea prinsă, trimite
  `r-NNNN.json` (`gh-trimite --live`, fără rescriere). Sfârșit: `gata`, <minute> fără comenzi, Esc. Și ca rând `live <minute>` în
  `auto/teste.txt` (ceasul de siguranță e împins cât lucrează). Forma fișierelor: `docs/LIVE.md`. Test: `ghpush` (9 comenzi: 5 refuzuri, 4 rulate).
- **`ciclu-test os-<N>` din hub (P6-75, comanda C-105) — DEZACTIVAT implicit:** `ciclu.rs` — actualizare la exact acel Release
  (`actualizeaza --versiune`), repornire (încercare + confirmare, `revenire.rs`), `gpu recupereaza` + `gpu lant` fără DA, raport +
  răspuns în hub; fazele în `/usb/hub/ciclu.txt` (`actualizare` → `test` → `test-pornit`); eșecul ciclului = versiunea veche înapoi
  (`revenire::return_to_old`). Rulează doar cu ambele chei: `/usb/hub/permite-test-placa` + un rând de decizie cu `ciclu-test activat`
  în `DECIZII.md` din hub; altfel REFUZAT. Test: `ghpush` (refuzuri, oprire curată la actualizare, toate deciziile de după repornire) +
  `update` (`--versiune`).
  **P6-96 (C-143, cheile puse de Adrian pe 18 nov):** `ciclu-test os-<N> [--i9 c125|c133|c135|os302]` (implicit `c135`); testul =
  `gpu recupereaza` → dacă pregătirea I6 nu trece după ea: „CICLU OPRIT: trebuie pornire rece (Adrian)”, fără altă încercare → altfel
  lanțul cu I9-ul ales și, dacă `/usb/kronos/kronos_513_q8_0.kgr` există, `kronos --gpu --n 16 Buna ziua` în același lanț (cheile țin
  locul lui DA pentru acel program). Același test din lista automată: `test-placa [--i9 …]` în `auto/teste.txt` (`auto.rs`), doar cu
  ambele chei; raportul `raport/ciclu-auto-<data>.txt` + gpu-jurnalul urcă în hub (`trimite`), apoi lista se termină → repornire →
  Windows. Test: `ghpush` (forma, rândul real din DECIZII.md, recuperarea), `auto` (`test-placa` refuzat fără chei).
  **P6-139 (C-158 p.5):** până la 4 teste pe placă într-o pornire (`ciclu::board_slot`): primul cu `gpu recupereaza`, următoarele
  cu resetul din interior (`FLR_ARMED`) la începutul lanțului; placa blocată = restul refuzat. Test: `auto-placa` (`test-placa-sim`,
  doar în build-ul `test-auto`: aceeași numărătoare, lanț prefăcut).
- **`lucrare <nume>` (P6-140, C-158 p.8, unealta 8):** `lucrare.rs` — lucrări lungi din `/usb/lucrari/<nume>.txt` (pornire la o
  oră sau după N minute, raport în hub la N minute, oprire la comandă / la oră / după o durată, pași doar din lista albă a
  modului automat); starea `<nume>.stare` scrisă după fiecare pas, reluată la pornire de la pasul următor (un pas tăiat de 2 ori
  la rând oprește lucrarea). `lucrare stare [nume]`, `lucrare opreste <nume>`; rând în `auto/teste.txt`. Detalii: `docs/LUCRARI.md`.
  Test: `lucrare` (lista automată), `lucrare-reluare` (după o pană de curent prefăcută), `lucrare::self_test`.
  P6-420: un pas `antrenare kronos-sim|kronos-date --dosar … --punct-la N` (doar build-ul de simulare) se reia după o pană de la
  ultimul punct de control (`--reia` pus de lucrare; amprenta punctului în `.stare`, `punct=`). Test: `lucrare-antrenare`.
  P6-421: `lucrare stare` arată, pentru fiecare pas de antrenare cu puncte, unde a ajuns punctul de control (pasul, faza,
  ultima pierdere, mărimea) citind doar antetul (`punct_control::head`); la fel `antrenare punct <cale>`. Agentul de bord
  le vede prin `stare` / `ruleaza`. Test: `lucrare-antrenare`, `agent`, `punct_control::self_test` (în `ghpush`).
- **`test tot` (P6-61, F9):** `testtot.rs` — autotestul pe calculatorul real (procesor, ceas, temporizator, stick, rețea, placa
  video doar prin ID-urile PCI); `PASS`/`FAIL`/`LIPSA`, raport `raport/test-tot-*.txt`, apoi `trimite`. Test: scenariul `testtot`.
- **`test-unelte` (P6-TUF-69, coada #68 TUF):** `unelte_hw.rs` — pornește 37 de unelte (cele care cer un fișier primesc o mostră
  din `/probe`), așteaptă fereastra, o fotografiază în memorie, o închide; apoi hardware-ul doar citit. Rânduri `unelte: <nume>: OK|PICA`.
  `--capturi` = PNG-uri în `auto/unelte-<data>/`. Pe lista albă a modului automat. Test: scenariul `test-unelte`.
- **`ora [server [port]]` (P6-61):** SNTP (`net/sntp.rs`, RFC 4330): ora din rețea în UTC și ora României (regula UE pentru
  ora de vară), diferența față de ceasul CMOS (doar citit). Test: scenariul `ora` (`tools/ora-test-server.py`).
  Test: scenariul `raport` (build `test-raport`: în QEMU raportul merge pe `/disk`): raportul automat (eroarea de test de la pornire)
  și cel manual, `tools/after-raport.sh` le citește cu `mtools` (fsck curat, secțiunile, niciun token); filtrul are și un test la pornire.
- **`cat` și fișierele secrete (P6-23):** `cat /usb/claude.key` (sau `github.token`) nu afișează nimic: „fisier secret”.
- **Reluarea după pană și rotirea (P6-459, C-198 pasul 3.2):** `reluare.rs`. În lista automată: `reia N` (1–5) = la o
  pornire care găsește lista tăiată, dacă rândul tăiat e o antrenare #513 cu puncte (`--pasi-513 N … --punct-513 M`) și
  punctul de pe discul propriu e neterminat, lista continuă de la acel rând, în același raport (`== RELUARE k din N`);
  altfel INTRERUPT, ca înainte. `ramai` = după listă OS-ul rămâne pornit, fără repornire. `antrenare roteste
  [--pastreaza K]` = modelele vechi `model_513_pas_<N>.kgr` de lângă punct (rămân cele mai noi K după pas și, mereu, modelul
  ultimei rulări terminate, P6-556); șterge doar cu cheia
  lui Adrian `hub/permite-rotire`, altfel doar arată. Depinde de `auto.rs`, `punct_control.rs` (antetul punctului).
  Test: `auto` (verificările fără disc), `auto-reluare` (pana simulată), `auto-ramai` (rămâne pornit + rotirea cu cheia).
  Idee: reluarea joburilor din cozile de calcul de la ultimul punct; codul nostru.
- **Modul automat (P6-41, comanda C-53):** `auto.rs`. La pornire, înainte de desktop, dacă există `/usb/auto/teste.txt`, rulează
  comenzile din lista albă (doar citire, inclusiv `gpu tur` din P6-42; tot ce conține `--scrie`, `gpu i6`, `gpu lant`, `reboot` = refuzat), scrie `auto/raport-<AAAALLZZ-HHMM>.txt`
  pe loc (inclusiv ce scriu programele pornite cu `run`, prin `program_output` din apelul de sistem `write`), redenumește lista în
  `teste-facut-<data>.txt` și repornește. Ceasul de siguranță (`ceas N` minute, implicit 10) repornește dacă lista nu termină;
  marcajul `auto/in-lucru.txt` împiedică reluarea unei liste întrerupte. Scenarii: `auto`, `auto-ceas`, `auto-intrerupt`
  (disc de test `/disk/auto`, feature `test-auto`). Pregătirea pe workstation: `docs/BUCLA_AUTOMATA.md`.
- **`compara <f1> <f2>` (P6-52 pas 1, C-68 F9):** rândurile care diferă între două rapoarte sau jurnale (`-` doar în primul,
  `+` doar în al doilea, cu numărul rândului), apoi „N la fel, X doar în primul, Y doar în al doilea”. Caută următorul rând comun
  până la 64 de rânduri înainte (memorie puțină, fără tabel complet); cel mult 200 de rânduri afișate; fișierele secrete refuzate.
  E pe lista albă a buclei automate (doar citește). Testat la pornire (`test: compara OK`, scenariul `boot`).
- **Unelte de profil/jurnal (P6-52 pas 3, C-68 F9):** `log --sumar` (rânduri pe nivel și pe modul, cele cu avertismente/erori
  primele), `log --avertismente [n]` (doar WARN/ERR), `timp <comanda>` (durata în ms + memoria liberă/heap înainte și după;
  în jurnal `timp: <comanda> = N ms`). Pe lista albă a buclei automate și a remote-ului doar dacă și comanda măsurată e permisă
  (`timp reboot`, `timp gpu i6 --scrie`, `timp timp ...`, `timp exit` refuzate). Testat în scenariile `remote` și `auto`.
- **`remote porneste [port] | opreste | stare` (P6-49, F2):** consola text prin rețea (`net/remote.rs`, ghid în `docs/REMOTE.md`).
  Shell-ul unei sesiuni remote e un terminal „restricționat” (`term::open_restricted`): înainte de fiecare comandă se verifică
  `remote_allowed` (lista modului automat + `help`, `exit`, `remote stare|opreste`); refuzurile și comenzile merg în jurnal.
  Testat în scenariul `remote`.
- **`antrenare proba [dosar]` (P6-121, C-161 punctul 3, `antrenare.rs`):** pasul de aur al lui Kronos (S132, hub
  `integrare/kronos/pas_de_aur_mic/`) refăcut în OS cu oracolul Cyber-GPU al unui pas de antrenare (`gpu_compute::train::golden_run`,
  doar procesorul, placa neatinsă): SHA-256 al rețetei verificat, 10 pași `sgd` și 10 `adamw_513`, comparați cu PyTorch cu pragurile
  scrise (`train::TOL_*`) → `antrenare proba: ACELEASI NUMERE / DIFERITE / NU A RULAT`. Depinde de `gpu-compute` (cyber-gpu) și de
  datele de pe disc (`/disk/antrenare/pas_de_aur_mic`, apoi `/usb/…`). Inspirația: testul T151 al Cyber-GPU (cod propriu). Testat în
  scenariul `antrenare` (+ `self_test` în `ghpush`).
- **`antrenare reteta <reteta.json> [--ferestre <ferestre.bin>]` / `--proba` (P6-378, C-183 A0, `antrenare_reteta.rs`):** rețeta
  pachetului de pornire Kronos (`comanda_windows`) → setările buclei lungi (`gpu_compute::run_recipe`, aceiași biți ca Kronos) +
  verificarea listei de ferestre (KFE1). Doar procesor, doar citire. `--proba` = testul T433 al Cyber-GPU pe fixtura din
  `date_reteta/` (scrisă de codul Kronos). Depinde de `gpu-compute` (cyber-gpu `9b09997`). Testat în scenariul `antrenare-reteta`.
- **`antrenare mini … --placa-sim [--fara-oracol]` (P6-158, C-161 punctul 5, `antrenare_sim.rs`, doar build-ul `test-gpu-sim`):**
  pasul lui `antrenare mini` (P6-157) făcut de lista plăcii (`nvidia_ga104::train_step::Plan::step`, 13 programe, 75 de
  lansări, o trimitere pe pas) pe placa simulată (`gpu_sim::cmdproc`), cu starea AdamW a rulării urcată în arenă; oracolul
  `gpu_compute::train` merge alături pe aceleași loturi → `ACELEASI NUMERE / DIFERA` (toleranța 1e-3). Depinde de `nvidia-ga104`,
  `gpu-sim`, `gpu-compute` (cyber-gpu). Inspirația: testul T165 al Cyber-GPU (cod propriu). Testat în scenariul `antrenare-mini-placa`.
- **`antrenare adunare-sim [--n 2|4|8] [--vocabular V]` (P6-363, C-170 U3 b, `antrenare_adunare.rs` + `SimBoard::accum_run`, doar build-ul `test-gpu-sim`):**
  adunarea loturilor în lista plăcii (`nvidia_ga104::grad_accum::Accum`, cyber-gpu `33ec45c`): un pas AdamW pe n micro-loturi
  (pierderea ÷ n, gradientele adunate cu `vadd`, tăierea 1,0, un singur pas), pe pasul de aur F32 rezident, pe placa simulată.
  Două verificări ca T414 al Cyber-GPU: A3 (n = 2 cu același lot de două ori = pasul obișnuit, bit cu bit) și A4 (n loturi diferite
  față de oracolul pe procesor, toleranța 1e-3). Pașii de producție (`--pas-q8…`) nu o folosesc încă. Testat în scenariul
  `antrenare-adunare-sim`.
- **`servicii` — ce pornește cu OS-ul (P6-TUF-40):** `kernel/src/servicii.rs` — lista (desktop, actualizari, consola, hub, seif; testele automate și revenirea doar arătate), `servicii opreste|porneste <nume>` scrie `pornire_<nume>` în setări; aceeași listă în Setări > Pornire (🟡: a doua apăsare salvează). Test: scenariul `servicii`.

- **`copii`** — copiile de rezervă (P6-TUF-41), vezi `copii.rs`.

- **`instaleaza-os [scrie]` (P6-552, C-203, `instaleaza.rs`):** pune OS-ul de pe stick pe partiția de date a discului propriu, lângă ce e acolo:
  fișierele întâi ca `.nou`, recitite (SHA-256), apoi la locul lor, pornitorul (`EFI/BOOT/BOOTX64.EFI`) ultimul. Fără `scrie` doar arată.
  Cu `scrie` cere `hub/permite-disc` pe stick (o singură folosire). Merg și pe disc `github.token` și, din `hub/`, cheile, permisiunile, comutatoarele și jurnalele de numere (unite; P6-555); seiful, celelalte chei, listele și `permite-disc` rămân pe stick. Merge și în listă și în coada din hub.
  Depinde de `fs`, `pornire`, `versiune`. Test: scenariul `instaleaza-os` + `tools/after-instaleaza-os.sh` (pornește discul instalat).
  `instaleaza-os firmware` (P6-565): doar cele 4 fișiere ale plăcii video și licența lor, de pe stick în `firmware/` pe disc, cu mărimea și suma SHA-256 fixate la
  Cyber-GPU verificate înainte și după; nu cere `permite-disc`.
- **`antrenare model-pe-stick [<pas>...]` (P6-537, C-201, `antrenare_pe_stick.rs`):** modelele `model_513_pas_<N>.kgr` de pe discul
  propriu pe stick, în `/usb/kgr-din-os/`, recitite și comparate (SHA-256); nu scrie peste alt fișier. Merge și în listă. Depinde de `fs`
  și de ceasul listei (`auto.rs`). Test: scenariul `antrenare-model-pe-stick`.
- **`antrenare model-513 [<punct.ck>] [--referinta]` (P6-432 a, C-197, `antrenare_model513.rs`):** modelul ultimului punct
  de control #513 (`/disk/antrenare/punct-513/punct.ck`, altfel cel din SIMULARE) scris lângă el ca KGR1 F32
  (`model_513_pas_<N>.kgr`, prin `.part` + redenumire, recitit), cu tokenizerul #513 luat din `kronos_513_q8_0.kgr`
  (`/usb/kronos`, apoi `/disk/kronos`). Examenul pe procesor: `run kronos --model <fișier> --examen <text>` (nucleul e
  fără registre vectoriale, deci calculul stă în program). `--referinta` (doar modele mici): KREF din oracolul F32 al
  Cyber-GPU, pentru `run kronos --verifica`. Depinde de `gpu-compute` (`kgr1`, `train`) și `punct_control`. Testat în
  scenariul `antrenare-model-513`. Același rând rulat din nou și oprit la același pas cu alte greutăți scrie
  `model_513_pas_<N>-2.kgr`, nu peste primul (P6-556). La o rulare din pachetul Kronos modelul primește toate cheile lui `start_f32.kgr`
  (`kronos.*`, P6-554), iar `antrenare copiaza-pachet <nume>` alege pachetul din `/usb/antrenare/pachete/` (scenariile
  `kronos-gpu-antrenare-513-start`, `antrenare-copiaza-pachet`).
- **Oprirea de urgență prin hub (P6-463, C-200):** `urgenta.rs` — un fir al nucleului, pornit la fiecare pornire (înaintea
  listei automate), citește `live/urgenta.md` din hub la ~2 min (`- <nr> · nou · opreste|opreste-acum|reporneste ·
  <motiv>`, scris doar de centru) și răspunde pe același rând (`preluat` / `gata` / `refuzat`, prin
  `gh-trimite --urgenta`). Toate trei se termină cu repornire, niciodată cu stingere. Depinde de `/bin/gh-ia`,
  `/bin/gh-trimite`, tokenul de pe stick, `auto.rs` (oprirea listei), `gpu_i14.rs` (oprirea #513 la locul bugetului).
  Test: scenariul QEMU `urgenta`. Comanda `urgenta [stare]` arată dacă e activă și jurnalul. Plan: `docs/plans/P6-463.md`.
