Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/TASKS.md` (copia întreagă: toate cele 497 de sarcini, cu notele lor).

# Coada de sarcini — Cyber Universe OS

Reguli:
- `[ ]` de făcut · `[~]` în lucru · `[x]` gata · `BLOCAT` = vezi `BLOCKERS.md` · „așteaptă” = depinde de altcineva.
- **Următoarea sarcină = primul rând liber din „Coada”**, de sus în jos (C-191: coada unică a proiectului).
  Un rând care așteaptă pe altcineva (Adrian, placa, alt proiect) nu e de lucru; treci la următorul.
- Când iei un rând din Coadă: îi dai un ID nou `P6-NNN` (următorul liber: **P6-772**), scrii planul în
  `docs/plans/P6-NNN.md` (format: `docs/plans/README.md`) și treci ID-ul pe rând. Gata → `[x]` + o propoziție.
- O comandă nouă din hub (C-NNN, `stare: nou`) intră aici ca rând nou, cu ID și plan, pe locul cerut de ea.
- Sarcinile terminate rămân aici cel mult 2 săptămâni; apoi se mută în arhivă (`docs/arhiva/<data>/`), cu un rând de trimitere.

---

## Coada (C-191, ordinea din `sedinta/2026-12-08/PLAN.md` §7.1)
- [x] **P6-772** (PREDAREA `e25-revizie-os` trecerea 97, RO97-1) cât lista automată e deschisă înaintea primului rând și după ultimul (agentul veghe, raportul, verdictul), puntea refuză acum `reporneste` / `opreste-calculatorul` / `actualizeaza` („placa lucreaza”) și `stare` spune „se deschide sau se inchide”; diff-ul revizorului neschimbat; QEMU `auto-punte-deschisa` (nou; PICĂ fără reparație) + `auto-punte`, `punte-reporneste`, `auto-urgenta`, `auto-ramai` TREC. Plan: `docs/plans/P6-772.md`.
- [x] **P6-771** (CI roșu pe `main`, rularea 53321236576, `teste-19`) `email-deschide` pica din cauza unei curse, nu a OS-ului: editorul (alt proces) scrie uneori `editor: deschis …` înaintea rândului e-mailului, iar lista în ordine a testului aluneca; textul editorului scos din lista scenariului (deschiderea rămâne dovedită de rândul e-mailului și de testul din OS); QEMU `email-deschide` (×3), `email-deschide-capcane` TREC. Plan: `docs/plans/P6-771.md`.
- [x] **P6-770** (C-221 (C), nota laboratorului 1 ian 07:05: „OS-ul nu s-a mai legat de releu din 24 dec”) cauza: lista automată de pe stick (toate nopțile de antrenare) ținea firul pornirii până la capătul ei și repornea, iar puntea Claude pornea abia după ea, deci niciodată în timpul unei liste; acum puntea pornește înaintea listei, a lucrării reluate și a sesiunii live (aceleași condiții: cheia + adresa, nu în modul musafir, neoprită în Setări), cu gărzile ei de „placa lucrează” (doar citire, `coada-opreste`, `opreste-urgent`); QEMU `auto-punte` (nou: `stare` în timpul listei = „lista automata: ruleaza”, `scrie` refuzat), `punte`, `auto-agent-scurt` TREC. Plan: `docs/plans/P6-770.md`.
- [x] **P6-769** (PREDAREA Navigator 99, hub `a0607d1b7`) `cyber_js` (colectorul încearcă în trecere grupurile documentelor închise, `groups`, `realms_in_use`, `Host::dead_groups`) + `cyber_pagina` (puntea `dead_groups` / `closed_groups`, 41 de fișiere ale preludiului, un test nou) la octet, 49 de fișiere; `js` 86 + `pagina` 261 de teste verzi, test262 48 954 / 48 974, construirea pentru nucleu merge, QEMU `web` TRECE (86). Plan: `docs/plans/P6-769.md`.
- [x] **P6-768** (PREDAREA `e25-revizie-os` trecerea 95, RO95-1) `timeout-minutes` al jobului `build-and-test` 250 → 290: ceasul scenariului pornește abia după pregătire și construirea nucleului (~17 min, mai mult pe o mașină lentă), deci la 250 jobul tot putea tăia `teste-1` / `teste-2` înaintea mesajului scenariului; diff-ul revizorului neschimbat; proba revizorului 6 / 6 → 0 / 6. Plan: `docs/plans/P6-768.md`.
- [x] **P6-767** (CI pe `main`: rularea 53275083042 pe `7a1f0ec` oprită, `teste-1` tăiată la 147 min de limita jobului în mijlocul lui `kronos-gpu-antrenare-513-adunare-8`, ~120 min în rulările verzi de azi) `timeout-minutes` al jobului `build-and-test` 150 → 250, ca limita scenariului (240 min) să vină prima, cu mesajul testului; nimic altceva schimbat. Plan: `docs/plans/P6-767.md`.
- [x] **P6-766** (PREDAREA Navigator 98, hub `888a5b33b`) `cyber_js` (unealta `put` a preludiului, 37 de unelte, un test nou) + preludiul `cyber_pagina` (19 fișiere `src/js/*.js`) la octet; `js` 86 + `pagina` 260 de teste verzi, test262 48 954 / 48 974, construirea pentru nucleu merge, QEMU `web` TRECE (86). Plan: `docs/plans/P6-766.md`.
- [x] **P6-765** (PREDAREA `e25-revizie-os` trecerea 92, RO92-1, mărunt) o redenumire `.part` → nume tăiată de curent pe stick (model de 0 octeți sau sumă de 0 octeți, `.part` pe veci) se reface la începutul lui `copy` (`heal`, diff-ul revizorului neschimbat); QEMU `antrenare-model-pe-stick-taiat` (nou: stick-ul pregătit cu două tăieri; PICĂ fără reparație) + 5 scenarii vechi TREC. Plan: `docs/plans/P6-765.md`.
- [x] **P6-764** (PREDAREA Navigator 97, hub `6eb1a9edf`) `cyber_js` la octet (sesiunea 100: `Vm::alloc` / `Vm::alloc_env` umplu locul gol fără aruncare și fără copie, locurile mediilor puse pe rând; un test nou); `js` 85 + `pagina` 260 de teste verzi, test262 48 954 / 48 974, construirea pentru nucleu merge, QEMU `web` TRECE (86).
- [x] **P6-763** (PREDAREA `e25-revizie-os` trecerea 91, RO91-1, mărunt) suma `<nume>.sha256` se scrie întâi în `.sha256.part` și primește numele doar scrisă întreagă; la greșeală (sau la un rest de tăiere) `.part`-ul e șters, deci nu mai rămâne pe veci un `.sha256` gol; lângă o sumă străină greșită rândul spune `(ATENTIE: nu e suma acestei copii)`; diff-ul revizorului neschimbat; QEMU `antrenare-model-pe-stick-suma` (cu un `.part` rămas, șters) + 4 scenarii vechi TREC. Plan: `docs/plans/P6-763.md`.
- [x] **P6-762** (lista revizorului `e25-revizie-os` trecerea 79, RO79-3 / `e25-revizie-motor` R79-2, mărunt) `antrenare model-pe-stick` scrie lângă fiecare copie recitită suma `<nume>.sha256` (forma `sha256sum -c`; niciodată peste un fișier existent); la rularea următoare un model vechi e citit doar de pe disc, iar copia de pe stick nu mai e recitită când suma se potrivește; mărime diferită = refuz fără nicio citire; QEMU `antrenare-model-pe-stick-suma` (nou) + 4 scenarii vechi TREC. Plan: `docs/plans/P6-762.md`.
- [x] **P6-761** (lista revizorului `e25-revizie-os` trecerea 83, RO83-1, mărunt) testul `kronos-fereastra`, partea P6-711: două copii ale modelului mic (`yy_q8_0.kgr`, `zz_q8_0.kgr`), ca lista să aibă 3 rânduri și „clicul pe alt rând” să nu cadă pe modelul în folosință; `assert!` nou (ultimul rând ≥ 2 sub cel ales) + rândul `randul ales 1 -> ultimul 3 (RO83-1)`; QEMU `kronos-fereastra` TRECE (76). Doar testul. Plan: `docs/plans/P6-761.md`.
- [x] **P6-760** (PREDAREA `e25-revizie-os` trecerea 90, RO90-1) privirea înainte RO73-3 vede și `timp antrenare verifica-pachet` mai jos în listă: `punct-nou` e REFUZAT înainte de acord (înainte: acordul scris, apoi rândul `timp` refuzat, acordul rămânea pe disc); diff-ul revizorului neschimbat; QEMU `auto-lista-timp-verifica-jos` (nou; PICĂ fără reparație) + 4 liste vechi TREC. Plan: `docs/plans/P6-760.md`.
- [x] **P6-759** (PREDAREA Navigator 96, hub `4c61580ae`) `cyber_js` la octet (sesiunea 99: `Op::PushEnv` pune locurile mediului luat din nou pe rând, fără copiere; un test nou); `js` 84 + `pagina` 260 de teste verzi, test262 48 954 / 48 974, construirea pentru nucleu merge, QEMU `web` TRECE. Plan: `docs/plans/P6-759.md`.
- [x] **P6-758** (PREDAREA `e25-revizie-os` trecerea 55, RO55-2) o probă `--faza-bucati` nu mai ia faza pe simboluri din `punct-proba.ck` al unei probe de altă formă sau cu alți pași și același S (24 de straturi, apoi 16, ambele `--trecere-proba 600`): capul semnăturii (`ckpt_513_shape`, un singur loc) se compară cu forma rândului (`row_shape_513`), altfel pornește pe bucăți de la pasul 1 (înainte: REFUZAT, fără ieșire); testul de pornire `ckpt_513_start_self_test` (aceeași probă da, 24 de straturi / alți pași nu, modelul mic mărit da); QEMU `boot` TRECE. Plan: `docs/plans/P6-758.md`.
- [x] **P6-757** (PREDAREA `e25-revizie-os` trecerea 89, RO89-1) `timp` în fața lui `antrenare verifica-pachet / punct-nou / punct-deoparte / copiaza-pachet` = REFUZAT (diff-ul revizorului); în plus, un astfel de rând refuzat contează ca NU (verificarea / copia pachetului → `LIST_REFUSED`, copia deoparte → `ASIDE_REFUSED`), deci fără acord și fără rândurile nopții; QEMU `auto-lista-timp-verifica`, `auto-lista-timp-deoparte` (noi) + 3 liste vechi TREC. Plan: `docs/plans/P6-757.md`.
- [x] **P6-756** (PREDAREA `e25-revizie-os` trecerea 55, RO55-1) `antrenare punct-nou` într-o listă cu `antrenare punct-deoparte` scrie acordul doar dacă copia punctului e pe disc întreagă (`aside_on_disk` = `kept_aside`), nu doar după semnul din memorie pe care o repornire îl uită; QEMU `auto-lista-punct-nou-disc` (nou; PICĂ fără reparație) + 4 liste vechi TREC. Plan: `docs/plans/P6-756.md`.
- [x] **P6-755** (`e25-revizie-os` trecerea 86, mărunt B) fereastra de chat: după hotărâri pe ieri și pe azi în aceeași discuție, fișierul de ieri nu mai primește un rând gol în plus (`DayFiles` ține minte toate fișierele discuției, nu doar ultimul); `kronos --test-zile`; QEMU `kronos-fereastra` TRECE (75), cu regula veche PICĂ. Plan: `docs/plans/P6-755.md`.
- [x] **P6-754** (PREDAREA `e25-revizie-os` trecerea 88, RO88-1) `antrenare verifica-pachet` dintr-o listă e refuzat înainte de acord dacă rețeta lui (`--reteta`, implicit 1) nu se potrivește cu rândurile nopții (rețeta 0 + `--faza-bucati`, sau rețeta 1 + `--ferestre-pachet` fără `--faza-bucati`): rândurile pachetului NU A RULAT, `punct-nou` fără acord; QEMU `auto-lista-noaptea-1-reteta` (nou) + 5 liste vechi TREC. Plan: `docs/plans/P6-754.md`.
- [x] **P6-751** (PREDAREA `e25-revizie-os` trecerea 87, RO87-1) `antrenare model-pe-stick ultimul` / `ultimul-513`: punctul oprit la capătul fazei pe bucăți nu mai trece drept rulare terminată (`last_model` întreabă `run_end`, ca `punct-nou`) → „nu e terminata (…; oprit: faza pe bucati incheiata)”, nimic pe stick, fără sfatul `antrenare model-513`; diff-ul revizorului neschimbat; QEMU `antrenare-model-pe-stick-ultimul-faza` (nou), `-ultimul`, `antrenare-model-pe-stick` TREC. Plan: `docs/plans/P6-751.md`.
- [x] **P6-750** (PREDAREA `e25-revizie-os` trecerea 84, RO84-5) fereastra de chat: Ctrl+L în mijlocul unei îndreptări nu mai deschide lista (alt model ar fi închis fereastra și ar fi pierdut textul), spune „întâi termină îndreptarea”; la închidere, un rând în raport cu câte răspunsuri au rămas nehotărâte; QEMU `kronos-fereastra` TRECE (73). Plan: `docs/plans/P6-750.md`.
- [x] **P6-749** (CI roșu pe `4553a97`, `teste-19`) `telecomanda-cec3`: proba spune `gata` și citește până închide OS-ul, în loc să închidă imediat (cadrele necitite dădeau o resetare, iar OS-ul scria uneori „clientul nu mai primeste” înainte să citească `gata`); nucleul neschimbat; QEMU `telecomanda-cec3` TRECE de 2 ori. Plan: `docs/plans/P6-749.md`.
- [x] **P6-748** (PREDAREA `e25-revizie-os` trecerea 86, RO86-1) verdictul unei comenzi USB după octeții mutați de controler (TRB Transfer Length), nu doar după restul spus de stick: etapa de date căzută sau scurtă cu CSW 0 = eroare; stick cu rest greșit dar date întregi = se citește, un rând în jurnal pe pornire (diff-ul revizorului neschimbat); QEMU `usb-disk` (9 cazuri), `fat-mare`, `antrenare-model-pe-stick` TREC. Plan: `docs/plans/P6-748.md`.
- [x] **P6-753** (PREDAREA Navigator 95, hub `5b5771839`) `cyber_js` la octet (sesiunea 98: corpurile săgeților citite leneș — `LazyBody::arrow`, `ArrowCtx`, `skip_arrow_body`; două teste noi); `js` 83 + `pagina` 260 de teste verzi, test262 48 954 / 48 974, construirea pentru nucleu merge, QEMU `web` TRECE. Plan: `docs/plans/P6-753.md`.
- [x] **P6-747** (PREDĂRILE Navigator 92–94, hub `e491c629d`) `cyber_js` la octet (sesiunile 95–97: `Closure` cu nume, iteratorii din altă lume direct, `{ ...d }` fără loc aruncat, `lastIndex` 0, lista de întoarceri păstrată, `split` care ține minte bucățile); `js` 81 + `pagina` 260 de teste verzi, test262 48 954 / 48 974, construirea pentru nucleu merge. Plan: `docs/plans/P6-747.md`.
- [x] **P6-745** (PREDAREA `cyber-gpu` C-221 D, P-1, doar citire) turul plăcii (`gpu tur`) scrie `pci.pachet` (placa: știe / setat / cererea de citire / RCB), `pci.pachet.port` și `pci.pachet.cauza` (`gpu_pci::payload::diagnose`, plafoanele Gen3 x16 13,62 / 14,61 GB/s) după `pci.legatura.cauza`; bibliotecile `cyber-gpu` la `9478559`; QEMU `gpu-tur` (trei modele: LargerPossible / Closed / NoPort, 0 scrieri), `gpu-scrie`, `analiza-gpu` TREC. Plan: `docs/plans/P6-745.md`.
- [x] **P6-746** (PREDAREA `e25-revizie-os` trecerea 85, RO85-1) `scsi_with` citește `dCSWDataResidue`: la `READ(10)` / `WRITE(10)`, CSW 0 cu rest ≠ 0 = eroare cu rând în jurnal (`csw_verdict`), la celelalte comenzi nu; QEMU `usb-disk` (6 cazuri ale verdictului), `fat-mare`, `antrenare-model-pe-stick` TREC. Plan: `docs/plans/P6-746.md`.
- [x] **P6-744** (PREDAREA `e25-revizie-os` trecerile 84–85, RO84-1 + RO84-3) fereastra de chat: „lasa” / „indreapta” scriu în fișierul îndreptat de lângă originalul răspunsului (și după miezul nopții), „scoate” scrie perechea cu `Răspuns:` gol (cererea (a) a bibliotecii); diff-urile revizorului neschimbate; QEMU `kronos-fereastra` (trei perechi) TRECE (71). Plan: `docs/plans/P6-744.md`.
- [x] **P6-743** (PREDAREA `e25-revizie-os` trecerea 85, RO84-2) după un NU al lui `antrenare punct-deoparte` (de ex. un `.nou` rămas), un rând care citește pachetul nu mai rulează cât timp e un `punct.ck` pe disc (diff-ul revizorului neschimbat); QEMU `auto-lista-noaptea-2-copie-nu` (nou; PICĂ fără reparație), `auto-lista-noaptea-1`, `-fara-loc` TREC. Plan: `docs/plans/P6-743.md`.
- [x] **P6-738** (C-216, predarea `e25-revizie-motor` RETETA-N2) lista nopții 2 îndreptată: varianta B (rețeta 0 + fără `acc`) e REFUZATĂ pe `cc24ac5`; lista bună = A-scurt (rețeta 1, `minute_bucati` > 0), hub `LISTA-NOAPTEA-2-CONTINUARE.txt` `cd0e7b02…`, proba 200 opțională, `model-pe-stick` cu `ore-max 2`.
- [x] **P6-752** (CI roșu pe `807e2da`, partea `stick`) `tools/verifica-rand.py` copiază și `antrenare_pe_stick::is_last` + `LAST_MODEL` (P6-737 le cerea din `allowed`; copia nu se mai compila). Pasul CI rulat aici: trece. Plan: `docs/plans/P6-752.md`.
- [x] **P6-739** `antrenare verifica-pachet … --reteta 0` primește rețeta 0 (fără bucăți, K 1 în rețetă și în antetul `ferestre.bin`) pentru rândul nopții fără `--faza-bucati`, cu `--adunare-fara-acc`; fără opțiune tot rețeta 1 (neschimbat); antet K 4 la rețeta 0 = refuz spus limpede. QEMU `verifica-pachet` (38), `auto-lista-noaptea-1`, `aduna-pachet` TREC. Pentru noaptea 3; nimic pe placă. Plan: `docs/plans/P6-739.md`.
- [x] **P6-740** (C-221 (B)) scrierea pe stick: cauza = 4 KiB pe WRITE(10) (~132.000 de comenzi × ~28 ms pentru 505 MiB); `usb scriere mare` (64 KiB pe comandă, oprită implicit) + `model-pe-stick` câte 4 MiB, cu viteza în rând; QEMU: 4 MiB = 1.048 → 88 de comenzi, aceiași octeți; `fat-mare`, `antrenare-model-pe-stick(-mare)`, `usb-disk`, `stick-complet` TREC. Plan: `docs/plans/P6-740.md`.
- [ ] **P6-741** (C-221 (B), restul) discul OS-ului: punctele de 1,4 GiB în ~56 s (~26 MB/s) pe `CYBERDATE` (SATA Kingston SV300, AHCI, deja 128 KiB pe comandă din P6-438): întâi cifra pe stație (`timp` + numărul de comenzi ATA pe punct), apoi cauza; scrierea în spate = PR-2 de la `cyber-gpu` (C-221 D, la comanda centrului).
- [x] **P6-742** (C-221 (B), restul) turele live și într-o pornire scurtă: `agent veghe` pornește de la primul rând al oricărei liste cu `ore-max` (lista din 1 ian 04:19 nu avea niciun `test-placa` / `lucrare` / `run kronos`); `model-pe-stick` scrie rânduri `pe parcurs` (început, la 64 MiB, viteza). QEMU: `auto-agent-scurt` (nou), `antrenare-model-pe-stick(-mare)`, `auto-agent`, `auto-lista-noaptea-1` TREC. Plan: `docs/plans/P6-742.md`.
- [x] **P6-736** (C-216, note 1 ian 04:05 / 04:16) partea OS-ului pentru a doua antrenare 16 × 768: din START (modelul nopții 1 ca `start_f32.kgr`), nu din punct (fără cod nou nu se poate); șablonul listei (A / B), `ore-max`, tabelul steagurilor; hub `integrare/cyber-universe/C-216/LISTA-NOAPTEA-2-CONTINUARE.md`. Plan: `docs/plans/P6-736.md`.
- [x] **P6-737** `antrenare model-pe-stick ultimul` (sau `ultimul-513`) copiază pe stick doar modelul ultimei rulări terminate, găsit după semnătura punctului (nu un model al aceluiași pas din altă rulare); și în lista automată; rândurile pe parcurs sunt de la P6-742; QEMU `antrenare-model-pe-stick-ultimul` (nou), `antrenare-model-pe-stick`, `auto-agent-scurt` TREC. Plan: `docs/plans/P6-737.md`.
- [x] **P6-735** (C-220 (A), Adrian 1 ian 02:04 / 02:08) fereastra de chat scrie singură fiecare răspuns în originalul zilei (`<dosarul istoricului>/discutii/AAAA-LL-ZZ_<model>_<suma8>-original.txt`, forma FORMA.md), iar lângă fiecare răspuns „lasa / indreapta / scoate” (clic sau Ctrl+D / E / X) fac fișierul „îndreptat” alături; doar adăugare; QEMU `kronos-fereastra` TRECE (71). Plan: `docs/plans/P6-735.md`.
- [x] **P6-734** (CI roșu pe `main`, rularea 53020147699, `teste-30`) `kronos-fereastra` lua „primul .kgr” din `/disk/kronos`, care pe mașina CI era `mini-f32.kgr` (fără tokenizer adevărat; ordinea lui `mcopy` = ordinea dosarului gazdei, ca la P6-387): Kronos nu pornea și lista de modele nu apărea. Discul de test al scenariului păstrează doar `mic_q8_0.kgr` acolo, iar lista pornită direct primește `--model`. Reprodus aici (PICA la fel), după reparație TRECE (66). Plan: `docs/plans/P6-734.md`.
- [x] **P6-733** (PREDAREA `cyber-gpu` V80-1) răspuns: faza pe bucăți NU poate rula cu loturi sintetice fără cod nou (`--faza-bucati` cere `--ferestre-pachet`; driverul ia loturile fazei doar din pachet), deci proba V80P nu se face acum; în hub `C-216/raspuns_OS_V80-1_loturi_sintetice.md`. Plan: `docs/plans/P6-733.md`.
- [x] **P6-732** (PREDAREA `e25-revizie-os` trecerea 81, RO81-1) testul `kronos-fereastra` ia auriul și culoarea textului din tema în vigoare (închisă / deschisă), nu mereu din cea închisă; cu tema deschisă ar fi așteptat 60 s și ar fi picat. QEMU `kronos-fereastra` TRECE (66). Plan: `docs/plans/P6-732.md`.
- [x] **P6-731** (roșu pe bancul TUF, `rosu-main.md` 31 dec) `kronos-fereastra` pica la „Esc pe lista a inchis fereastra”: testul apăsa Esc după 2,5 s fixe, înainte ca lista de modele să apară pe TUF încărcat; acum așteaptă lista pe ecran (bara aurie, cel mult 60 s). QEMU `kronos-fereastra` TRECE (66); sub încărcare partea listei TRECE. Plan: `docs/plans/P6-731.md`.
- [x] **P6-730** (PREDAREA `e25-revizie-os` trecerea 80, RO80-1) codorul telecomenzii caută textul derulat și lângă o fereastră trasă (după mutările date, pe bucățile pe care nu le ating; fără o sursă sub locul nou al unei mutări); fereastră trasă + terminal derulat: 16.153 → 1.771 o. pe cadru (1280 × 720), 33.938 → 2.317 (1920 × 1080); restul scenelor la octet ca înainte; `cargo test` 10 / 10, QEMU `telecomanda-cec3`, `telecomanda-intrari`, `windows` TREC. Plan: `docs/plans/P6-730.md`.
- [x] **P6-729** (PREDAREA Navigator 91, hub `f35be1ef3`) `cyber_js` la octet: clasele își rezervă dinainte tabelele de metode și câmpuri (`class_table_sizes`, `PropMap::reserve_total`); `js` 76 + `pagina` 260 de teste verzi, test262 48 954 / 48 974, construirea pentru nucleu merge. Plan: `docs/plans/P6-729.md`.
- [x] **P6-728** (PREDAREA telecomenzii T1-h, `T1h-mutare.diff` 336af558…) fereastra trasă vine la telecomandă ca o mutare: serverul de ferestre ține minte locurile ferestrelor din poza de pe ecran (`SHOWN`, sub lacătul consolei), iar `telecomanda_cadre` dă codorului mutările (aceeași fereastră, aceeași mărime, alt loc); un cadru al trasului ~900 de octeți în loc de ~9.600; QEMU `telecomanda-intrari` (14, pas nou), `telecomanda-cec3` (15), `windows` TREC; `proba_t1h.py --mutare` OK. Plan: `docs/plans/P6-728.md`.
- [x] **P6-727** (predările `e25-revizie-os` RO79-2 / RO79-3 și `e25-revizie-motor` R79-1) §4 din hub `LISTA-NOAPTEA-1-PACHET-NOU.md` îndreptat: o pană în rândul 1 înaintea primului punct nu se reia → din nou lista nopții 1, nu (c); `.nou`-ul rămas după o pană în copie oprește noaptea până la o ștergere cu „da”; doar documente, `.txt` neschimbat. Plan: `docs/plans/P6-727.md`.
- [x] **P6-726** (C-216 nota centrului 31 dec 13:44 (2)) lista nopții 1 pe pachetul nou ca fișier în hub (`LISTA-NOAPTEA-1-PACHET-NOU.txt`, `5a8c6d76…d201`, pe `cc24ac5`) + copia punctului 117.064 (comanda, locul, verificarea) + noaptea a doua (`LISTA-NOAPTEA-2-RELUARE.txt`, `f9f48844…bcbd`); `verifica-rand.py` 7 / 7 PRIMIT, QEMU `auto-lista-noaptea-1`, `auto-lista-pachet-bucati` TREC. Plan: `docs/plans/P6-726.md`.
- [x] **P6-725** (PREDAREA `e25-revizie-motor` s. 78, `P200-RAPORT.md`) exemplul listei nopții 1 din `LISTA-NOPTII.md` §8 cu `--pasi-513 196607` (R78-1; cu 170000 noaptea ar ieși fără răcire, fără nicio eroare) și `ore-max 12` (R78-2); cele două refuzuri din 31 dec explicate; nota R78-3 (paza „pași pe oră” nu vede rândurile listei) în document și la `watch_limits`; `verifica-rand.py` PRIMIT, QEMU `auto-lista-noaptea-1` TRECE. Plan: `docs/plans/P6-725.md`.
- [x] **P6-724** (PREDAREA telecomenzii T3-c, `T3c-meniu.diff`) meniul Start se desenează peste ferestre și primește clicurile și tastele (Esc închide meniul, nu fereastra), bara răspunde până la marginea de jos; `taskbar` operația 2 (doar desktopul); QEMU `desktop` (19), `windows`, `appwindow`, `lansator` TREC; `proba_t3c.py --meniu` OK. Plan: `docs/plans/P6-724.md`.
- [x] **P6-723** (PREDAREA telecomenzii T2-g, `T2g-rotita.diff`) rotița de la distanță: rândul `r` ajunge la `input::push_wheel` (părțile de treaptă adunate, restul uitat la schimbarea sensului), `SAL ` spune `rotita`; QEMU `telecomanda-intrari` (14), `telecomanda-cec3` (15), `kronos-fereastra` (66) TREC; `proba_t2g.py` OK (după un `tools/build.sh` simplu: `test.sh` lasă în `build/disk.img` discul unui scenariu). Plan: `docs/plans/P6-723.md`.
- [x] **P6-722** (PREDAREA telecomenzii T2-g, `T2g-asteptare.diff`) `ui::wait_event` nu mai pierde trezirea când lacătul ferestrelor e luat (îl așteaptă și se uită din nou); QEMU `telecomanda-intrari` (13), `telecomanda-cec3` (15), `kronos-fereastra` (66) TREC. Plan: `docs/plans/P6-722.md`.
- [x] **P6-721** (PREDAREA `e25-revizie-os` T78, RO78-1) un câmp lipsă din `argumente` nu mai e numit de două ori în `verifica-pachet` (diff-ul revizorului neschimbat); QEMU `verifica-pachet` (pas nou `fara-straturi`: un rând, `REFUZAT: 3 motive`), `aduna-pachet` TREC. Plan: `docs/plans/P6-721.md`.
- [x] **P6-720** (PREDAREA Navigator 90, hub `9446cfbbc`) `cyber_pagina` la octet (preludiul media / sunet / voce, `bridge.rs`, `filme.rs`, 5 pagini de test); construire nucleu + 260 de teste verzi. Plan: `docs/plans/P6-720.md`.
- [x] **P6-719** (C-216 nota 31 dec 09:54 (2)) `verifica-pachet` numește TOATE câmpurile lipsă din `reteta.json` deodată (+ rândul cu toate), nu doar primul; lista câmpurilor în hub `integrare/cyber-universe/C-216/CAMPURI-RETETA.md`. QEMU `verifica-pachet` (pas nou `fara-campuri`), `aduna-pachet`, `auto-lista-noaptea-1` TREC. Plan: `docs/plans/P6-719.md`.
> `verificat` la C-191: centrul, 8 dec 14:10 — coada pornește de la nr. 2.

> **Ordinea din C-203 (Adrian, 18 dec 22:35 „grăbim mutarea”):** (1) câte o cerere gata pentru fiecare noapte din cele 7; (2) 3.1 coada din hub;
> (3) actualizarea singură, semnată (3.5 din PLAN-OS; „3.4” în C-203); (4) OS-ul pe SSD-ul Kingston (3.6; „3.5” în C-203; DA 18 dec 22:39, la probă);
> (5) Kronos pornit din OS (3.7); (6) C-202; (7) pagina de telefon. E-mailul, uneltele de birou și Navigatorul: după mutare.

- [x] **P6-549** (C-203 punctul 2, PLAN-OS 3.1) coada din hub: o noapte întreagă (lista ei cu `ore-max`, `reia`, antrenarea, nota română) ca un singur rând, deci fără
  stick schimbat de centru. `ultimul-513` = modelul ultimei antrenări terminate. Raportul și oprirea paznicului la capătul oricărui rând; `ASTEAPTA` când placa nu mai
  are locuri; oprirea de urgență oprește și coada. **Pe placă: TRECE** (19 dec 11:45, `cand-766a`, Q-1 și Q-2 GATA). Plan: `docs/plans/P6-549.md`.
- [x] **P6-550** (C-203 punctul 3, PLAN-OS 3.5) actualizarea din OS, semnată, singură între rulări: rândul `actualizare` în coada din hub, partea OS. La citire,
  actualizarea veche nu putea merge pe workstation (fișiere peste 12 MiB, nucleul fără acces la placă, fără copia de întoarcere): reparate. CI-ul face acum
  manifestul cu ce s-a schimbat și semnează când există cheia. QEMU 5 / 5. **Pe placă așteaptă:** cheia (Adrian), BIOS-ul, lanțul cu două versiuni pe bancul
  laboratorului. Plan: `docs/plans/P6-550.md`.
- [x] **P6-551** (C-203 punctul 4, pasul 1; PLAN-OS 3.6) pornit de pe SSD, OS-ul își găsește versiunea, actualizarea, revenirea, setările și listele pe partiția de pe care a
  pornit; datele rămân la `/disk`; stick-ul, doar citire, la `/usb2`. Revenirea merge și fără loc pentru a treia copie. Unită **P6-TUF-117** (bancul actualizării): trece
  acum pe stick, SATA și NVMe, și pe partiția de 126 MiB. QEMU 15 / 15. Plan: `docs/plans/P6-551.md`.
- [x] **P6-552** (C-203 punctul 4, pasul 2) `instaleaza-os scrie`: OS-ul de pe stick pus pe partiția de date a SSD-ului, fără partiții schimbate și fără nimic șters, doar cu
  `hub/permite-disc`. În QEMU discul instalat pornește singur. **Pe workstation așteaptă:** proba (centrul), cheile pe disc sau doar pe stick (Adrian), BIOS-ul. Plan: `docs/plans/P6-552.md`.
- [x] **P6-553** (C-203 punctul 4, pasul 3) copiile de pe disc: când versiunea nouă nu pornește deloc, pornește singură cea din `boot/vechi/`. Primul program de pe disc e acum
  al nostru (`pornitor/`, 8 KiB, pornit de firmware înaintea lui Limine); la o eroare a lui Limine calculatorul repornește singur după 2 minute. O actualizare tăiată de o
  pană se întoarce și ea. Unită **P6-TUF-118** (bancul discului Kingston), cu trei cazuri în plus. **Rămâne cu mâna:** un nucleu care îngheață înainte să citească discul
  cere o apăsare pe buton. Plan: `docs/plans/P6-553.md`.
- [x] **P6-554** (C-203 punctul 5; PLAN-OS 3.7, partea OS) Kronos pornit din OS: modelul scris de OS are cheile `kronos.*` ale startului (se notează în Windows fără
  completare); mai multe pachete pe stick, alese după nume (`antrenare copiaza-pachet <nume>`); pachetul cerut lipsă sau punctul altei semințe = refuz, nu altă
  antrenare; cele cinci note în starea cozii. QEMU 7 / 7, nimic nou pentru placă. Proba cozii a trecut (19 dec, `cand-766a`). **Așteaptă:** o cerere scrisă de Kronos. Plan: `docs/plans/P6-554.md`.
- [x] **P6-555** (C-203 punctul 4, pasul 4; „da” Adrian 19 dec 11:07) cheile și pe SSD: `instaleaza-os scrie` duce pe disc `github.token` și, din `hub/`, permisiunile, cheile,
  comutatoarele și jurnalele de numere (unite). `permite-disc`, seiful și celelalte parole rămân pe stick. În QEMU discul pornește singur, cu ele. **Așteaptă:** proba cu Adrian de
  față; firmware-ul plăcii pe disc sau nu (Adrian). Plan: `docs/plans/P6-555.md`.
- [x] **P6-556** (C-203 punctul 5; „da” Adrian 20 dec 02:09, a doua probă cu aceleași rânduri) două rulări ale aceluiași rând oprite la același pas: al doilea model nu se mai
  scrie peste primul, primește `-2`; `ultimul-513` = cel nou; rotirea nu șterge modelul ultimei rulări. Cererea K-1 a lui Kronos citită în cod: rândurile sunt bune. QEMU 5 / 5,
  nimic nou pentru placă. **K-1 TRECE** (20 dec 14:45, `os-786`: română 1,3309, toate cinci notele). Plan: `docs/plans/P6-556.md`.
- [x] **P6-557** (CI roșu) `aplicatii` picat în CI 781: proba pornea un program care se închidea singur, deci trecea din noroc. La citire, un defect adevărat: fereastra de parolă
  a seifului, deschisă cât pornea aplicația, intra în captura trimisă panoului; acum captura se șterge și nu pleacă. QEMU 4 / 4, nimic nou pentru placă. Plan: `docs/plans/P6-557.md`.
- [x] **P6-558** (observația Cyber-GPU 20 dec 03:11) raportul unei liste din coadă, când e mai lung de 400 KiB, păstrează și sfârșitul (rezumatul și verdictul), cu un rând care spune
  câți octeți lipsesc din mijloc. QEMU `boot`, `ghpush`: 2 / 2; nimic nou pentru placă. Plan: `docs/plans/P6-558.md`.
- [x] **P6-559** (C-203 punctul 6; C-202 pasul a) puntea Claude ↔ OS: cele șase unelte, gărzile și protocolul MCP, în `punte/`, fără rețea și nelegate de nimic. Teste 26 / 26 (cu legătura din P6-560).
  Pasul e și în CI (partea `stick`, 20 dec 11:20). Plan: `docs/plans/P6-559.md`.
- [x] **P6-560** (C-202 pasul b) legătura OS → releu: `net/punte.rs`, dovezile cheii în ambele sensuri, uneltele peste fișierele adevărate, jurnalul, semnul pe bară; oprită implicit, doar din
  consolă (`punte porneste`). Gazdă 26 / 26, QEMU `punte` + 7 / 7. Plan: `docs/plans/P6-560.md`. **Așteaptă:** partea releului (laboratorul; nota e în hub), apoi proba pe TUF cu OS-ul în QEMU.
- [x] **P6-561** (C-202) ultimele 10 rânduri ale punții în `live/os-agent.md`, cât rulează `agent veghe`; jurnalul de pe disc are limită. QEMU `agent`, `punte`: 2 / 2. Plan: `docs/plans/P6-561.md`.
- [x] **P6-562** (C-202, cererea laboratorului din 20 dec 23:10) scenariul `punte-tine`: nucleul doar pornește puntea spre releul laboratorului (adresa, cheia de probă și durata puse pe discul de probă
  prin `PUNTE_RELEU` / `PUNTE_CHEIE` / `PUNTE_SECUNDE`) și o ține ~3 min; în CI, `tools/punte-test.py --tine`. QEMU `punte-tine` (CI și felul laboratorului), `punte`: 2 / 2; contraproba fără releu pică. Plan: `docs/plans/P6-562.md`.
- [x] **P6-563** (C-202, găsit de laborator la proba împreună, 28 / 28) puntea primește și un client cu versiunea 2025-11-25 care trimite `Mcp-Method`; înainte îl refuza. Antetele puse trebuie
  să spună ce spune corpul. Gazdă 27 / 27, QEMU `punte`, `punte-tine`: 2 / 2. **C-202 așteaptă:** „da”-ul centrului pentru releul de pe TUF, cheia pusă de Adrian. Plan: `docs/plans/P6-563.md`.
- [x] **P6-564** (C-198 pasul 1.9; „da” Adrian 21 dec 08:31) faza pe bucăți poate rula pe placă, doar prin rândul `--faza-bucati`. Găsit la recitire: cu `antrenare punct-nou` în listă,
  faza a doua ar fi fost refuzată (noapte fără model); reparat. Lanțul întreg verificat pe procesor la mărimea adevărată. QEMU 6 / 6 (cu P6-565). **Așteaptă:** proba scurtă de 400
  de pași, apoi 2 h (S171), apoi noaptea (S174). Plan: `docs/plans/P6-564.md`.
- [x] **P6-565** (C-203 punctul 4; „da” Adrian 21 dec 08:10) `instaleaza-os firmware`: cele 4 fișiere ale plăcii și licența, de pe stick pe SSD, cu suma verificată înainte și după.
  **Așteaptă:** rândul pus de centru în lista următoare. Plan: `docs/plans/P6-565.md`.
- [x] **P6-566** (Adrian, 21 dec 08:30, ca utilizator) „Kronos (conversație)” se închidea fără mesaj când modelul lipsește; acum fereastra rămâne și spune de ce. QEMU `kronos-fereastra`,
  `kronos-rezumat`: 2 / 2. Plan: `docs/plans/P6-566.md`.
- [x] **P6-567** („da” centrul 21 dec 08:02) semnul secret din adresa releului: `telecomanda.releu` = `<nume>[:port]/<semn>`, OS-ul cere `/os/<semn>`; fără semn, ca înainte. QEMU `telecomanda-releu`,
  `punte`: 2 / 2. **Așteaptă:** releul laboratorului să primească semnul. Plan: `docs/plans/P6-567.md`.
- [x] **P6-569** (centrul, 21 dec 10:00 și 10:45) proba 1.9 a fost citită de `os-786` de pe Kingston, nu de candidatul de pe stick: starea cozii spune acum cine a citit rândul, iar
  pornit de pe Kingston pachetul se ia și de pe stick. QEMU 3 / 3; candidatul `e54a1f3` picat din cauza pregătirii testului (`tools/build.sh`), reparat. **Așteaptă:** pornirea de pe stick (centrul, cu acordul lui Adrian). Plan: `docs/plans/P6-569.md`.
- [x] **P6-568** (Adrian, 21 dec 08:30) meniul Start pe șapte categorii, cu iconițe și nume în română; merge și din taste; programele de consolă se deschid în terminal. „Despre” spune că
  celelalte procesoare pornesc la cerere. QEMU 8 / 8. **Așteaptă:** părerea lui Adrian, la prima pornire cu versiunea nouă. Plan: `docs/plans/P6-568.md`.
- [x] **P6-576** (C-199, a treizeci și noua PREDARE Navigator, hub `f3eeb608f`; cuprinde și predările 25–38, neunite din 18 dec) `js/` și `pagina/` = codul predat,
  la octet (doar `js/README.md` e al nostru); 81 de fișiere noi, niciunul șters. Teste proprii 54 + 188, construirea pentru nucleu, test262 48 954 / 48 974. Nelegat de `web/`. Plan: `docs/plans/P6-576.md`.
- [x] **P6-577** (C-206 pasul 1; „da” Adrian 22 dec 12:09) puntea Claude pornește singură la fiecare pornire, când `punte.cheie` și `telecomanda.releu` sunt pe stick
  sau pe disc; fără cheie, nimic. Jurnalul spune `pornita singura la pornire`; Setări > Pornire are rândul „puntea Claude” (se poate opri). Nu pornește cât rulează o listă
  automată (lista e înainte). QEMU `punte`, `punte-tine`, `setari`, `servicii`: 4 / 4. **Pe Kingston fără stick:** cheia și adresa nu sunt pe disc — aștept „da”. Plan: `docs/plans/P6-577.md`.
- [x] **P6-589** (C-210 M-1 pasul 2, PREDAREA Cyber-GPU `1599999`) proba scurtă „starea în RAM” în `test-placa` (`--stare-ram`, oprită implicit): 12 × 768 referința / V / MV,
  apoi 26 × 768 3 × 8 cu V, 200 de pași fiecare; verdictul M-1a/b/c după PROBE-1. Pasul 1 gata (`679c43f`: bibliotecile la `1599999`, QEMU 2 / 2). **Pasul 2a gata** (23 dec 13:45):
  `test-placa --ram-vram --stare-ram` = mecanismul pe modelul mic (starea pe placă / V / MV la bit, ultimul micro-lot + optimizatorul într-o trimitere) + poarta 12 × 768 / 26 × 768 scrisă; QEMU `kronos-gpu-stare-ram`.
  **Pasul 2b gata** (`d662d34` [candidat], 23 dec 18:00): aceeași probă, după modelul mic, la 12 × 768 (6 × 4: referința / V / MV) și 26 × 768 (3 × 8, V), 200 de pași; arena urcată pe bucăți de
  64 MiB, starea în RAM pe bucăți de 16 MiB sub 4 GiB, greutățile / m / v prin SHA-256, verdictul M-1a / b / c. QEMU `kronos-gpu-stare-ram` (drumul mare pe modelul mic pe plăci).
  **Așteaptă:** proba pe placă (centrul, ~20–25 min). Plan: `docs/plans/P6-589.md`.
- [x] **P6-593** (C-210, nota centrului 23 dec 18:06 (1), K1 din `e25-revizie-motor`; PREDAREA Cyber-GPU `f4cc9ec`) tăierea normei la adunarea pe micro-loturi: lista pasului
  #513 se face cu `acc_n` (numărul real de micro-loturi), nu cu un `2` scris de mână — cu 4 micro-loturi tăia la 0,5 din normă, acum la 1,0, ca Kronos (K-C1 din 23 dec a rulat cu 0,5).
  `check_clip` înaintea trimiterii (altfel „NU A RULAT”), pragul adevărat în raport (`clip_threshold`). Bibliotecile la `f4cc9ec`. QEMU `kronos-gpu-antrenare-513-q8-adunare-4`, `kronos-gpu-stare-ram`.
  Schimbă drumul implicit → un singur lucru nou pe Release. Plan: `docs/plans/P6-593.md`.
- [x] **P6-594** (C-210, nota 18:06 (2), Z4-1 din `e25-revizie-os`) punctul de control într-un singur fișier se recitește la `.nou`, **înainte** să plece cel vechi; o recitire
  greșită lasă punctul vechi întreg (înainte: era deja șters). QEMU `antrenare-punct-bucati` (un octet stricat după scriere). Plan: `docs/plans/P6-594.md`.
- [x] **P6-595** (C-210, nota 18:06 (2), Z4-2 / Z5-1 / Z5-2 din `e25-revizie-os`, reparațiile lor aplicate) rularea #513 cu puncte de control e refuzată înainte de primul pas dacă discul
  n-are loc (2 × punct − cel existent + model + 256 MiB); rândurile rulării se adaugă pe discul propriu la fiecare punct (`…-randuri-513-pe-parcurs.txt`, completat, nu rescris);
  o scriere refuzată a raportului listei nu mai oprește raportul (oprire abia după 3 la rând). QEMU `kronos-gpu-antrenare-513-loc`, `auto-randuri`, `-blocat`, `auto-raport-refuz`. Plan: `docs/plans/P6-595.md`.
- [x] **P6-596** (C-210, nota 18:40 p. 1–4, M-1 reluat; PREDARE Cyber-GPU `253b531`) starea în RAM a probei `--stare-ram` se cere întâi **peste 4 GiB** (nu mai trebuie
  să fie la rând); fiecare formă își cere doar starea ei (una fără RAM = `SARIT`, celelalte rulează); rândurile „poarta” prin `model_mare::gate` (26 × 768 cu starea pe placă = `NU INCAPE`, nu „argument invalid”).
  QEMU `kronos-gpu-stare-ram-sus` (RAM-ul de sub 4 GiB ocupat, starea vine de sus, V / MV la bit) + `kronos-gpu-stare-ram`. Plan: `docs/plans/P6-596.md`.
- [x] **P6-597** (C-210, nota 18:40, M-2 „P comun”, PREDARE Cyber-GPU `253b531`) proba separată `test-placa --ram-vram --p-comun`: modelul mic, apoi 12 × 768 la 6 × 4 cu un P pe strat și cu P comun (`Plan::new_p_only_tiles3`, 200 de pași fiecare), apoi 26 × 768 la 3 × 8 cu P comun, nimic în RAM; verdictul prin `model_mare::judge_p_only_probe` (M2-a / M2-b / M2-c). QEMU `kronos-gpu-p-comun` (P comun = un P pe strat la bit) + `boot`. Plan: `docs/plans/P6-597.md`.
- [x] **P6-600** (C-210, PREDAREA Cyber-GPU VITEZA nr. 4 `05cd07d` + zonele comune C-205) la #513 cu adunare: `--zone-comune` (toate micro-loturile pe zonele planului, `acc = g` după micro-lotul 0; fără cele n − 1 copii ale zonelor) și `--greutati-o-data` (micro-loturile 1 … n − 1 fără copiile greutăților, `weights_once` pe semnele profilului), oprite implicit, la capătul rândului. QEMU `boot`, `kronos-gpu-antrenare-513-greutati-o-data` (4 micro-loturi, oracolul la fiecare pas: MERGE; −9 QMD pe pas la modelul mic). Nimic nou pentru placă în afară de lansările mai puține și copia `acc = g` (programul de copiere existent). Plan: `docs/plans/P6-600.md`.
- [x] **P6-601** (C-210, PREDAREA Cyber-GPU `6fd4dce`, drumul de mărire pe placă) `--mareste-16` la capătul rândului, după `--zone-comune [--greutati-o-data]`, cu `--start-pachet`: modelul de 12 × 768 din pachet mărit la 16 straturi înainte de arenă (`model_mare::grow`, printre: straturile noi = copia celui de dedesubt cu cele 4 ieșiri la zero, m și v de la zero), harta + SHA-256 al greutăților mărite, poarta `budget` / `preflight` pe liberul măsurat (NU INCAPE = refuz, LA LIMITA doar ca probă), rândul DP la sfârșit (pasul 1 în biți, liberul după arenă, DP-2 / DP-3 / DP-4; DP-1 cere rândul (r)). Acum brațul (b) 6 × 4. Plan: `docs/plans/P6-601.md`.
- [x] **P6-602** (C-210, drumul DP brațul (a); nota centrului 08:17 / 08:54, brațul B: L3 + L4 la 8) `--adunare-loturi-8`: 8 micro-loturi pe pas (lot 3 × 8 = aceleași 24 de ferestre ale lui Kronos, în aceeași ordine), doar peste `--zone-comune` (altfel refuz cu motivul); QEMU `kronos-gpu-antrenare-513-adunare-8` 114 / 114 (oracolul la fiecare pas MERGE, tăierea la 1,0 pe media celor 8). Plan: `docs/plans/P6-602.md`.
- [x] **P6-603** (C-210 nota 08:54 (2)) reparația R4-1 a Echipei 25, pusă neschimbată: faza rândului `--faza-bucati` citită fără amprenta K5, deci o noapte tăiată în faza pe simboluri se reia de la punct (nu mai e refuzată „ambele faze sunt gata”); QEMU `boot`, `auto`, `auto-reluare` 3 / 3. Plan: `docs/plans/P6-603.md`.
- [x] **P6-604** (C-210 nota 11:42, PREDAREA Cyber-GPU `ee77b3d`) probele `--stare-ram` (M-1) și `--p-comun` (M-2): fiecare rând al probei și un rând de pas (pasul 1, la 25 de pași, ultimul: pierderea, pasul mediu) ca `pe parcurs`, pe loc; rândurile de rutină ale jurnalului gpu ținute în memorie pe toată proba, golite o dată pe pas (ca P6-174). QEMU `kronos-gpu-stare-ram`, `kronos-gpu-p-comun`, `boot`. Plan: `docs/plans/P6-604.md`.
- [x] **P6-605** (C-210 brațul B, L2 + L5) pe placă, o rulare `--start-pachet` ia modelul din `reteta.json` a pachetului (12 sau 16 straturi, restul ca #513; altfel refuz cu numele); 16 straturi cer `--zone-comune`, `--mareste-16` peste 16 = refuz; poarta `budget` / `preflight` înaintea pasului 1 și pentru forma din rețetă. QEMU `kronos-gpu-antrenare-513-start`. Plan: `docs/plans/P6-605.md`.
- [x] **P6-606** (C-210 nota 10:34 (1)) înaintea fiecărui `test-placa` din listă, o bandă roșie mare sus pe ecran: „PLACA VIDEO LUCREAZĂ — ecranul poate rămâne neschimbat până la capătul testului; nu reporniți”; de aflat pe placă dacă imaginea revine după listă. QEMU `auto-placa`. Plan: `docs/plans/P6-606.md`.
- [x] **P6-607** (C-210 notele 15:49 / 16:27, NaN-ul lui A2; PREDAREA Cyber-GPU `bed4c46`) `--nefinit-unde` (ultimul cuvânt, rulare lungă, oprit implicit): la norma NaN, înainte de oprire, `g` / `acc` citite și `nefinit::locate` numește primul tensor stricat și micro-lotul; fără pași trimiși înainte, fără puncte și model scrise. Plus patch-ul Cyber-GPU: rândul bugetului spune „OPRIT INAINTE, după pasul N” și coada se repornește prin rândul centrului `coada: REPORNITA dupa Q-<nr>`. Paza (`--garda-scarii`): așteaptă Kronos. QEMU `boot`, `kronos-gpu-antrenare-513-nefinit`. Plan: `docs/plans/P6-607.md`.
- [x] **P6-608** (C-210 nota 18:01, proba (b); PREDAREA Cyber-GPU `1951888`) `--scara-513 <S>` = ultimele două cuvinte, doar imediat după `--nefinit-unde`: reluarea din 88.000 la altă scară a erorii (S putere a lui 2, 1.024 … 16.384, `probe_scale`); aceeași S în toate listele, în 1/(S·n) și în normă, verificate înaintea primei trimiteri (`check_scale_pair`, rândul „aceeasi S: DA”); nimic scris, nimic trimis înainte. QEMU `boot`, `kronos-gpu-antrenare-513-scara`. Plan: `docs/plans/P6-608.md`.
- [x] **P6-609** (C-210 nota 08:54 (2)) reparațiile R4-2, Z9-1, Z9-2, Z7-3 ale Echipei 25, puse neschimbate: fiecare rulare lungă #513 cu fișierul ei „pe parcurs” (cel al unei rulări oprite cu eroare rămâne și ajunge pe stick); o redenumire tăiată de o pană nu mai pierde ambele versiuni (`drop_name_if_shared`) + golirile din `rename` / `remove`; tampoanele mari = „memorie insuficientă”, nu panică. QEMU `boot`, `disc-propriu` (două redenumiri tăiate), `nvme`, `auto`, `auto-reluare`, `auto-randuri` (rularea dinainte), `auto-randuri-blocat`, `kronos-gpu-stare-ram`, `kronos-gpu-antrenare-513-nefinit` 9 / 9. Nimic nou pentru placă. Plan: `docs/plans/P6-609.md`.
- [x] **P6-610** (CI roșu pe `main`, jobul `stick`) `tools/verifica-rand.py` copiază și `nefinit::probe_scale` din biblioteca Cyber-GPU de la commit-ul fixat, ca rândurile cu `--scara-513 S` (P6-608) să se verifice pe gazdă; pasul din CI rulat local trece, 8192 primit, 3000 / 32768 refuzate. Plan: `docs/plans/P6-610.md`.
- [x] **P6-611** (C-210 nota 21:08 + nota 22:07 (2)) reparațiile R14-1 + R10-1 + R10-3 ale `e25-revizie-os`, puse neschimbate: punctul 88.000 (scris de `36dee32`, fără amprenta K5) e primit **doar** de o rulare `--nefinit-unde` (care nu scrie nimic), cu semnătura de azi fără amprentă și același start; `--nefinit-unde` fără punctul rândului = REFUZAT înainte de primul pas; rândurile opririi nu mai pretind un punct scris. QEMU `boot`, `kronos-gpu-antrenare-513-nefinit` (refăcut: refuz fără punct / pană / reluare cu NaN, 0 puncte scrise), `-513-scara` 3 / 3. Nimic nou pentru placa video. Plan: `docs/plans/P6-611.md`.
- [x] **P6-612** (C-210 notele 22:05 (a) / 22:39 (1)) cuvântul `--rata-pe-pas` (ultimul, oprit implicit, doar cu `--rata-kronos`, fără puncte de control și fără `--nefinit-unde`): ceasul rețetei numără pași (pasul k la (k − 1) × 0,275 s), deci rândurile M / Z / O au aceleași rate la bit și dovada R-V4a se poate judeca. QEMU `kronos-gpu-antrenare-513-rata-pas` (nou), `boot`, `ghpush` 3 / 3; nimic nou pentru placa video. Plan: `docs/plans/P6-612.md`.
- [x] **P6-613** (C-210 nota 22:39 (2), R-3 partea sigură; PREDAREA Cyber-GPU `d52979c`) `--fara-zone-moarte` (imediat după `--zone-comune [--greutati-o-data]`, oprit implicit): `dlogits` + `dwide` scoase din arenă (−228,0 MiB la lot 6), fereastra de pază fără pagini la `0x101000000000`, lista finală verificată cu `dead_zones::check` înaintea pasului 1. + RP-1: cu `--rata-pe-pas`, suma SHA-256 a pierderilor și normelor (și cu greutățile) la capăt. QEMU `-513-zone-moarte-refuz` (check refuză `xent` pe modelul mic), `-513-rata-pas`, `boot`, `ghpush`.
- [x] **P6-614** (predările `e25-integrator` / `e25-revizie-os`, 25 dec) reparațiile R5-1, R8-1, R8-2, R16-1 (neschimbate, commit separat) + cele 12 legări (`aplica-toate.sh`: TOATE TREC, 45 / 116 / 108 = baza; fără `memoria`: hotărârea lui Adrian) + proba QEMU R16-1; în `-513-start` ordinea așteptată „forma din rețetă” înaintea „ratei” (R8-1 mută rândul, cum scrie revizorul). QEMU `boot`, `disc-propriu`, `lansator`, `desface`, `desface-parquet`, `kronos-kgr`, `kronos-note-ec1`, `-513-start` 8 / 8; `-513-mareste` (~2 h fără KVM) la TUF / CI. Plan: `docs/plans/P6-614.md`.
- [x] **P6-615** (predarea `e25-revizie-os` trecerea 26) R25-1 („primul pas” al unei rulări reluate: `k == 0` → `k == start`, deci `--greutati-o-data` / `--fara-zone-moarte` merg și la reluare) + R22-3 (minutul pe ceasul pașilor la `--rata-pe-pas`) + R24-2 (textul refuzului R-3 la lista pasului 2), neschimbate; QEMU `boot`, `-513-rata-pas` (cu `ceasul la sfarsit 1.1 s`), `-513-start`, `-513-punct`, `-513-zone-moarte-refuz` 5 / 5. Plan: `docs/plans/P6-615.md`.
- [x] **P6-616** (C-210 nota 07:51 + nota 10:05) paza `--garda-scara` cu GR-1…GR-8 + GG-1…GG-5 (biblioteca `a35449e`), oprită implicit: cuvântul 1/(S·n) citit înapoi prin placă la fiecare schimbare, listele la S-ul pasului, pasul tăiat înaintea lui `opt_step`, refacerea la S / 2, cheile în punct; QEMU `boot`, `ghpush`, `--lungi …-513-garda` (T-G3) și `-garda-martor` (T-G1); CERERE de reluare din 88.000 în hub. Plan: `docs/plans/P6-616.md`.
- [x] **P6-617** (C-199, a șaizeci și șaptea PREDARE Navigator, hub `ef78cd953`; cuprinde 43–66) `js/`, `pagina/` și `media/` nou (`cyber_media`: JPEG + sunete / filme) copiate la octet; teste 15 + 55 + 236, construirea pentru nucleu la toate trei, test262 48 954 / 48 974 (341 s); pasul `media/` în CI. Nelegate de `web/` / nucleu. Plan: `docs/plans/P6-617.md`.
- [ ] (C-210 nota 15:09) proba reluării chiar întreruptă (rândul scurt O + R-3 cu punct): **centrul o pornește fără cod nou (nota 18:30 (1), R29-1 p. 3: `ore-max 1` + aceeași listă a doua oară)**; `--opreste-dupa K` doar dacă proba nu lămurește.
- [x] **P6-619** (PREDAREA Cyber-GPU L-3 `9f871de`, 25 dec) R-3 (`--fara-zone-moarte`) și pe faza pe bucăți: scos refuzul, rândurile R-3 spun faza, refuzul lui `check` spune zona și programul; prima listă de după trecere = prima listă a rulării pe simboluri (același `check`). QEMU `-513-bucati-zone-moarte`: `check: 203 QMD, 2 tacute … DA`, aceleași numere ca oracolul, TRECE. Plan: `docs/plans/P6-619.md`.
- [x] **P6-620** (C-210 nota 20:41; PREDAREA `e25-revizie-motor` PROBA-GARDA-0bdc50d §0 / §3 (i)) paza `--garda-scara` pe un singur loc de lot: `--baza` aduce mereu `--doua-locuri` și paza le refuza (GR-8), deci rândul probei era refuzat la pornire; acum cu paza al doilea loc e oprit (rândul `P6-620` în raport), fără paza totul ca azi. QEMU `--lungi -513-garda-doua` (forma de pe placă, `ram doua`) 19 / 19, `boot`. Varianta (ii) (două locuri, pentru noapte) rămâne la alegerea lui Kronos. Plan: `docs/plans/P6-620.md`.
- [x] **P6-621** (C-199, a șaizeci și opta PREDARE Navigator, hub `c15bcaced`) `media/` (VP8 + WebM, după RFC 6386 / 8794) și `pagina/` (înregistrarea unui canvas) copiate la octet; `js/` neschimbat la cod. Teste `media` 18 / 18, `pagina` 237 / 237, construirea pentru nucleu la toate trei. Plan: `docs/plans/P6-621.md`.
- [x] **P6-622** (PREDAREA Cyber-GPU R-8 `b6f38fa`, C-210) P împăturit: `--p-impaturit` (oprit implicit) = `Plan::with_folded_p` pe planul pe simboluri (−378 MiB la lot 6) + cele 3 programe împăturite puse de `attn_fold::finish_folded` în fiecare listă finală; QEMU `-513-impaturit-refuz`, `--lungi -513-impaturit` (rescrise 2/2/2, pasul = oracolul), `boot`. Proba R8P o pornește centrul. Plan: `docs/plans/P6-622.md`.
- [x] **P6-623** (R31-1 `e25-revizie-os` + `e25-revizie-motor` `CITIRE-L3-ca7f5cf.md` §4; C-210 nota 26 dec 01:04 p. 1) `antrenare punct-nou` refuză un punct neterminat fără model scos, afară de `antrenare punct-nou <pas>`; `antrenare punct-513` spune ce acord e pe disc. Plan: `docs/plans/P6-623.md`.
- [x] **P6-624** (C-210 nota 26 dec 04:02, forma pentru noapte) paza `--garda-scara` pe două locuri de lot: câte un cuvânt 1/(S·n) pe loc, pasul k + 1 pregătit cât lucrează placa și trimis abia după verdictul pasului k; cu `--nefinit-unde` rămâne P6-620; QEMU `--lungi -513-garda-doua` (3 pași, o refacere) 30 / 30, `boot` TREC. Plan: `docs/plans/P6-624.md`.
- [x] **P6-625** (C-199) a șaizeci și noua predare Navigator (hub `8ef6387a6`): `media/` Opus (codorul și decodorul CELT, „da”-ul lui Adrian 25 dec 23:21 pentru anexa A a RFC 6716), `pagina/` înregistrarea cu sunet; teste 25 + 239 + 55, construirea pentru nucleu. Plan: `docs/plans/P6-625.md`.
- [x] (revizii `e25-revizie-os` R31-1 + `e25-revizie-motor` CITIRE-L3 §4; **făcut de P6-623**, rândul bifat la 1 ian 2027) `antrenare punct-nou` să refuze un punct neterminat care se poate relua (88.000), dacă lista nu-l numește pe pas; rândul din raport spune „neterminat, se poate relua”; scenariu QEMU cu un `punct.ck` mic neterminat.
- [x] **P6-626** (C-210 nota 26 dec 05:06) rândul nopții cu economiile + paza pe două locuri ca probă scurtă (de la zero, ≤ 26.000 de pași, doar `punct-proba.ck`): cheile pazei pe rândul fiecărui punct și în `antrenare punct-513` (și pentru `punct-proba.ck`); QEMU `--lungi -513-bucati-garda` 17 / 17 (refacere la 8192 pe bucăți, două locuri, punct cu chei), `boot`. Plan: `docs/plans/P6-626.md`.
- [x] **P6-627** (C-210 notele 26 dec 09:31 / 09:44; PREDĂRILE Cyber-GPU `53a9fce` / `3bf1cf6`) noaptea 2: rândurile economiilor cu `liber dupa arena` scrise și după prima listă (`pe parcurs`) și la oprire; refacerile pazei și urcarea scării pe parcurs; `antrenare punct-deoparte` (copia punctului 88.000, recitită, fără ștergeri, fără scriere peste); QEMU `boot`, `--lungi -513-impaturit`, `--lungi -513-bucati-garda`. Plan: `docs/plans/P6-627.md`.
- [x] **P6-628** (PREDAREA `e25-revizie-os` R35-5; `e25-revizie-motor` `PROBA-P626-9cc7bec.md` §4 a) rândul nopții 2 reia din punctul 88.000 (scris înainte de K5) și scrie puncte noi **doar** cu copia întreagă a punctului pusă deoparte de `antrenare punct-deoparte` (aceeași mărime, același SHA-256); fără copie = refuz, ca azi; fără comanda nouă `punct-pastreaza` (dublura lui `punct-deoparte`). QEMU `boot`. Plan: `docs/plans/P6-628.md`.
- [x] **P6-629** (rest din P6-628; C-210 nota 26 dec 12:49 (i)) R35-5 în simulare: scenariul `--lungi kronos-gpu-antrenare-513-punct-deoparte` (punct fără amprentă tăiat după pasul 2 → refuz → `punct-deoparte` → refuz cu un octet altfel în copie → PRIMIT, REIAU, punctul pasului 3 cu amprentă, copia neatinsă); `antrenare punct-513` spune dacă un punct fără amprentă are copia întreagă deoparte. Plan: `docs/plans/P6-629.md`.
- [x] **P6-630** (PREDAREA `e25-revizie-os` R36-2; C-210 nota 26 dec 14:36) o rulare care scrie pune la loc (`bucati::recover`) un `punct.ck` tăiat între cele două redenumiri, înaintea citirii fazei și a căutării; înainte: „niciun punct” → pasul 1 și prima salvare scria peste el. Testul de pornire nou. Plan: `docs/plans/P6-630.md`.
- [x] **P6-631** **Ceasul ratei la pasul 2** (C-210 nota 26 dec 13:48, întrebarea OS): la P626 rata pasului 2 e 4,37e-5 la martor și 5,4e-8 cu `--garda-scara`. Răspuns din rapoarte: ceasul pornește la fel (pregătirea pasului 1); prima trimitere spre placă (~66 s) cade după ceas la martor (părțile pasului 1) și înainte de ceas cu paza (citirea înapoi a cuvântului 1/(S·n)). Rândul nou `ceasul retetei (P6-631)` (cuvintele VRAM negolite la pornirea ceasului: martorul 2.498.058, paza 0) + `--lungi kronos-gpu-antrenare-513-ceas` TRECUT 16 / 16. Reparația (golirea înaintea ceasului) așteaptă centrul. Plan: `docs/plans/P6-631.md`.
- [x] **P6-632** **I16** (PREDAREA Cyber-GPU `3bf1cf6`, proba de încăpere 16 × 768 cu toate economiile; C-210 nota 26 dec 17:10): rândul primește `--mareste-16` urmat de `--fara-zone-moarte` / `--p-impaturit` (înainte refuzat pe nume, P6-613 / P6-622); poarta modelului mărit numără arena fără ce dau înapoi R-3 / R-8; QEMU `boot` (rândul I16 la cuvânt) și `--lungi -513-mareste-impaturit` TREC (2 → 4 straturi, `rescrise 4/4/4`, pasul = oracolul); R-3 peste modelul mărit îl judecă proba I16 (în SIMULARE lanțul pe simboluri nu are capul f16). Cererea I16 în hub. Plan: `docs/plans/P6-632.md`.
- [x] **P6-633** **`--garda-creste N`** (PREDAREA Cyber-GPU 521, `nota-OS_C-210_garda_urcarea.md`, GU-1 … GU-3; oprit implicit): rândul primește `… --garda-scara --garda-creste N` (N 100 … 2.000; fără el 2.000, ca azi), paza pornește cu `ScaleGuard::new(16384, S_MIN, N, …)`, reluarea GR-3 neschimbată; QEMU `ghpush` 166 / 166 (formele rândului) și `--lungi -513-garda-creste` 27 / 27 (NaN la pasul 1, S înapoi abia după pasul 3 cu N = 3). Tot aici: rândul cererii I16 îndreptat (fără `--ferestre-pachet`, C-210 nota 20:33). Plan: `docs/plans/P6-633.md`.
- [x] **P6-634** **`--din-deoparte N`** (PREDAREA Cyber-GPU 522, `predictie_C-210_garda_creste_proba.md`; C-210 nota 20:52 (ii)): proba scurtă `--garda-creste 250` din copia 88.000 fără să scrie nimic — rularea `--nefinit-unde` își ia startul din `deoparte/punct-513-pas<N>.ck` în loc de `punct.ck` (acum 117.064), copia și `punct.ck` doar citite; QEMU `ghpush` 166 / 166 și `--lungi -513-din-deoparte` 39 / 39 (fără copie REFUZAT, din copie REIAU după pasul 1, 0 puncte scrise, aceeași sumă). Plan: `docs/plans/P6-634.md`.
- [x] **P6-635** **R39-1** (PREDAREA `e25-revizie-os`): `tools/verifica-rand.py` nu se mai compila de la P6-633 / P6-634 (`GUARD_GROW_RANGE`, `FROM_ASIDE_RANGE`); acum copiază orice interval `RangeInclusive<u32|usize>` din `ciclu.rs`; CI verifică rândul I16 cu `--garda-creste 250`, proba `--din-deoparte 88000` (primite) și `--garda-creste 99` (refuzat). Plan: `docs/plans/P6-635.md`.
- [x] **P6-636** **Cheia G a pazei în punct** (PREDAREA Cyber-GPU 523, `nota-OS_C-210_garda_cheia_g.md`, biblioteca `367721c`; revizia `GARDA-CRESTE-71eb14a.md` §4): cu `--garda-scara` punctul primește `garda_creste` = G; o reluare cu alt G e refuzată înainte de primul pas (și la plafon), cheia lipsă la plafon e primită cu orice G; rândul `garda_creste: punct <N|lipsa>, rand <G>: DA|NU`; `antrenare punct-513` arată cheia. QEMU `--lungi -513-garda-cheia` TRECUT 22 / 22 (CGQ-1); CGQ-2 / CGQ-3 văzute în prima încercare, scenariul întreg `-garda-cheia-lipsa` (~2 h) pentru TUF. Plan: `docs/plans/P6-636.md`.
- [x] **P6-637** **R40-1** (PREDAREA `e25-revizie-os`): rândul `--faza-bucati … --nefinit-unde --din-deoparte N` își citea faza din `punct.ck` (după noaptea 2: rulare terminată la buget → BUCATI) și era REFUZAT înainte de primul pas — proba scurtă `--garda-creste 250` din copia 88.000 n-ar fi rulat. Acum faza se citește din copia pe care o reia. QEMU `--lungi kronos-gpu-antrenare-513-din-deoparte-faza` (nou) TRECUT 37 / 37 (~1 h 20 min). Plan: `docs/plans/P6-637.md`.
- [x] **P6-638** **R41-1** (PREDAREA `e25-revizie-os`): `raport-lung` reia măsurarea de cel mult 3 ori (pica la gazda încărcată, nu din cod); pragul de 8 rânduri și consola neschimbate. QEMU `raport-lung` TRECUT; cu gazda încărcată 3 + 3 rulări: fără reparație 1 picat cu 9 rânduri, cu reparație 0 picate așa (1 oprit la limita de 60 s, altă cauză). Plan: `docs/plans/P6-638.md`.
- [x] **P6-639** **ZERO-ACC** (PREDĂRILE Cyber-GPU 525 / `e25-revizie-motor`): fără a doua scriere a zerourilor în `acc` la pornirea #513 cu adunare (~66 / ~85 s la pasul 1). Pe `wip/P6-639` `7ebab60` [candidat]: QEMU q8-adunare aceeași sumă ca codul vechi (ZQ-1 în SIMULARE), ceas 16 / 16 (negolite 2.498.058 → 10). Proba ZQ TRECE (`cand-857i`, 27 dec 22:53–23:54); unit în `main` la P6-648.
- [x] **P6-640** **R42-2** (PREDAREA `e25-revizie-os`): la un punct refuzat de paza din alt motiv decât cheia G, mesajul nu mai arată `garda_creste … : DA`; rândul G apare doar când se termină în `NU`. `cargo check` curat; scenariile `-garda-cheia*` neschimbate (TUF).
- [x] **P6-641** **A3** (C-210 nota 12:55, `centru/PLAN-5-IANUARIE.md` A3: rândul nopții la 16 × 768): `--mareste-16` merge acum și cu `--faza-bucati` (înainte REFUZAT `nu cu faza pe bucati`); verificarea mării pe procesor citește lotul ca bucăți pe faza pe bucăți. QEMU `--lungi kronos-gpu-antrenare-513-bucati-mareste` (nou): faza pe bucăți și trecerea la simboluri pe modelul mărit. CERERE DE PROBĂ A3 în hub. Plan: `docs/plans/P6-641.md`.
- [x] **P6-642** **A5** (C-210, `centru/PLAN-5-IANUARIE.md` A5 / L-5: notele la 16 straturi): QEMU `--lungi kronos-note-mare-16` (nou) — `run kronos --note-kronos` pe un model cu forma lui #513 mărit (16 × 768, 482 MiB, toate 16 straturile calculate), pe procesor: TRECUT în 2 467 s, cod 0, cadrele înapoi, notele `romana 4.295643`, `examen_bpb 4.402101`. Nimic nou pentru placă. Plan: `docs/plans/P6-642.md`.
- [x] **P6-643** (C-199) predările Navigator 70 … 75 dintr-o dată (hub `cbafbd805`): `js/` (colectorul), `pagina/` (WebCodecs, filmele, fonturile, pipeta), `media/` (VP8 decodor, WebM) copiate la octet; construirea pentru nucleu merge, teste 55 / 252 / 28, test262 48 954 / 48 974. Nelegate (N3b). Plan: `docs/plans/P6-643.md`.
- [x] **P6-644** **R45-1** (PREDAREA `e25-revizie-os`): pe faza pe bucăți poarta `model_mare` numără arena planului pe bucăți (2 656 MiB la 16 × 768), nu pe cea pe simboluri (5 928 MiB → LA LIMITĂ, orice noapte pe bucăți oprită); modelul T45 reprodus (ÎNCAPE, marja 3 632), QEMU `--lungi -513-bucati-mareste` 20 / 20 (regresie; ramura nouă e doar pe placă). Plan: `docs/plans/P6-644.md`.
- [x] **P6-645** **T46-2** (PREDAREA `e25-revizie-os`): după R45-1 un rând de 16 straturi (> 26 000 de pași) ar fi rescris `punct.ck` 117 064 (12 straturi, modelul scos) fără acord; acum „modelul scos” ajunge doar pentru un rând de aceeași formă, altfel trebuie `antrenare punct-nou`; QEMU `boot` TRECUT. Plan: `docs/plans/P6-645.md`.
- [x] **P6-646** (C-199): predarea Navigator 76 (hub `3bd1ea428`) în repo la octet — `js/` atomii; teste 55 / 252, test262 48 954 / 48 974. Nelegată (N3b). Plan: `docs/plans/P6-646.md`.
- [x] **P6-647** **T47-3** (PREDAREA `e25-revizie-os`, confirmată de `e25-revizie-motor`): `antrenare punct-nou` fără pas nu mai dă acordul pentru un punct neterminat cu modelul scos și nici pentru capătul fazei pe bucăți (la a doua pornire a listei nopții ar fi pornit rularea de la pasul 1); cu pasul, ca înainte; QEMU `boot` și `antrenare-513-punct-pazit` TRECUT. Plan: `docs/plans/P6-647.md`.
- [x] **P6-648** unirea `wip/P6-639` (ZERO-ACC) în `main` după proba ZQ TRECE (`cand-857i`, nota centrului 28 dec 00:06); QEMU `boot` și `-513-q8-adunare` TRECUT. Plan: `docs/plans/P6-648.md`.
- [x] **P6-649** **A4** (C-210, PREDAREA `e25-revizie-os` T48-1): cererea de probă A4 cu lista reviziei (345 B, fără `antrenare punct-nou`: un acord pus într-o listă de probă rămâne pe disc nefolosit); rândul ei în CI (`verifica-rand.py` PRIMIT); QEMU `boot` TRECUT; `[candidat]` cu tot `main`. Plan: `docs/plans/P6-649.md`.
- [x] **P6-650** **T-G4**: reluarea dintr-un punct scris de paza la S = 8192 — QEMU `--lungi kronos-gpu-antrenare-513-garda-reluare` (nou) TRECUT 27 / 27: NaN la pasul 1 (refăcut la 8192, G 250), rularea întreagă, aceeași tăiată după pasul 2 (punctul pasului 1 cu `scara 8192`), reluată: punctul final = al rulării întregi bit cu bit (`03ca2100e5b273ee`). Nimic nou în nucleu sau pentru placă. Plan: `docs/plans/P6-650.md`.
- [x] **P6-651** (C-199): predarea Navigator 77 (hub `0ae9d191a`) în repo la octet — `js/` obiectul `prototype` al funcțiilor făcut la nevoie (`vm.rs`: `make_closure`, `fill_proto`, `lazy_proto`); teste 55 / 252 / 28, test262 48 954 / 48 974. Nelegată (N3b). Plan: `docs/plans/P6-651.md`.
- [x] **P6-652** (C-210 P-A, nota centrului 28 dec 04:37): poarta fazei pe bucăți a modelului mărit judecă și faza pe simboluri de după trecere (planul ei construit pe gazdă, R-3 / R-8) și ia pe cea mai rea — refuzul vine la pornire, nu după ~2 h; CALCUL 16 × 768 lot 6: simboluri INCAPE marja 1 035, bucăți 3 632 → noaptea pornește; QEMU `--lungi -513-bucati-mareste` 21 / 21. Plan: `docs/plans/P6-652.md`.
- [x] **P6-654** **Z4-2 partea a doua** (`e25-revizie-os` CONSTATARI Z4-2, „Primele 10”): primul punct de control care nu se poate scrie (disc plin, eroare) oprește rularea #513 sigur, acolo (`NU A TERMINAT`, rândul `pe parcurs` `Z4-2: oprit la primul punct nereusit`), în loc de ore de pași fără punct; punctul vechi rămâne întreg și același rând îl reia. Comutatorul de test `gpu punct513-esec-sim K`; QEMU `--lungi kronos-gpu-antrenare-513-punct-esec` TRECUT 18 / 18, `boot` TRECUT. Nimic nou trimis la placă. Plan: `docs/plans/P6-654.md`.
- [x] **P6-655** (C-210 nota 10:38, doar răspuns scris) placa de după ~o lună, partea OS: GA102 confirmat; ~1 săptămână de sesiuni OS fără model nou (recunoașterea, BAR1 / zona VRAM, porțile reverificate la 24 / 48 GB în QEMU); două plăci ~2–3 săptămâni, nu acum. Plan: `docs/plans/P6-655.md`.
- [x] **P6-656** (PREDĂRILE `e25-revizie-os` T51-1 / `e25-revizie-motor` T55-1, T55-2) verificarea lotului cu `--mareste-16` pe forma mărită, doar când mărirea are loc; forma mărită care nu încape la lotul cerut = `NU A RULAT (T55-1)`, nu coborârea lotului. QEMU `kronos-gpu-antrenare-513-lot-marit` (nou) 8 / 8. Plan: `docs/plans/P6-656.md`.
- [x] **P6-657** (C-210 nota 28 dec 14:58 (1), PF-4; PREDAREA Cyber-GPU 535) comutatorul doar de probă `--trecere-proba S`: capătul fazei pe bucăți mutat la S s (doar el; bugetul și rata ale rețetei), doar pe o probă (≤ 26.000 de pași) a rândului `--faza-bucati`, semnat în punct; altfel refuzat. QEMU `boot`, `ghpush` TRECUT; `--lungi -513-trecere-proba` (nou). Adaos: R56-1, R56-2 (textul opririi Z4-2). Plan: `docs/plans/P6-657.md`.
- [x] **P6-658** (C-215 (A), Adrian 28 dec 15:22) inventarul chatului cu Kronos: `docs/CHAT_KRONOS.md` (unde se vorbește, ce model, ce e probat, 16 straturi, durata, lista de finisat, ce desenează biblioteca de ferestre).
- [x] **P6-685** (C-215 (A) p. 2) răspunsul tăiat la buget (fereastra, `--conversatie`) se oprește la ultima propoziție întreagă (`.`, `!`, `?`, `…`; nu „1.5”); răspunsul mai lung decât 32 era deja (P6-664, 128); `--test-taiere` 12 cazuri; QEMU `kronos-fereastra` 14 / 14, `kronos-kgr` 118 / 118. Plan: `docs/plans/P6-685.md`.
- [ ] **C-215 (A) finisaje** (din `docs/CHAT_KRONOS.md` §3, mici / medii, nimic pe placă): (2) gata (P6-685); (7) gata (P6-664, Ctrl+L); (3) gata (P6-686, Sus / Jos / Home / End); (5) gata (P6-688, „mărește” + colțul tras); (6) gata (P6-687, bula crește pe parcurs); rotița gata (P6-706, o treaptă = o bulă, PS/2 și USB); chatul pe paleta temei gata (P6-708); (7) alegerea modelului din fereastră gata (P6-711: rotița, clicul, mărimea fiecărui model; lista e din P6-664 / P6-678). Înfățișarea nouă (B): doar după „da”-ul lui Adrian pe propunerea centrului.
- [x] **P6-711** (C-215 (A) p. 7) lista de modele din fereastra lui Kronos se alege și cu mouse-ul (rotița = un rând, clic = ales, clic pe cel ales = deschis, ca Enter) și arată mărimea fiecărui model; QEMU `kronos-fereastra` TRECUT (62 de verificări). Plan: `docs/plans/P6-711.md`.
- [x] **P6-712** (bancul TUF: `kronos-fereastra` roșu în 6 rulări la rând, „n-am prins fereastra cat Kronos scrie”) cu KVM răspunsul de 12 simboluri al modelului mic se termina între două priviri ale testului; opțiunea de test `--test-pauza-simbol MS` (implicit 0) ține 150 ms după fiecare simbol, deci ≥ 1,8 s de „Kronos scrie”. QEMU `kronos-fereastra` TRECUT (63 de verificări); dovada pe KVM: următoarea rulare TUF. Plan: `docs/plans/P6-712.md`.
- [x] **P6-713** (PREDAREA `e25-revizie-os` T75) lista de modele: într-o fereastră îngustă calea lungă se oprește la 12 px de mărime (RO75-1, diff-ul revizorului), mărimile se citesc o dată la deschiderea listei (RO75-2), `--test-pauza-simbol` cel mult 2000 ms (RO75-3). QEMU `kronos-fereastra` TRECUT (66 de verificări; pas nou la 640 × 400). Plan: `docs/plans/P6-713.md`.
- [x] **P6-714** (`e25-revizie-os` RO74-4 / RO74-5, mărunte) rotița: PS/2 se prinde iar după o pauză de 100 ms și aruncă pachetele cu octetul rotiței greșit; USB ignoră valorile peste ±8 și oprește rotița dacă al 4-lea octet stă pe aceeași valoare 64 de rapoarte; în coada unei ferestre rotirile se adună într-un singur eveniment. QEMU `mouse`, `usb-mouse`, `windows`, `kronos-fereastra`, `appwindow`, `usb-hotplug` TREC. Plan: `docs/plans/P6-714.md`.
- [x] **P6-715** (PREDAREA Navigator 89, hub `70d2eb7f7`) `js/` (`vm.rs` `mix`, `object.rs` `PropMap::entry_at`) și preludiul + cele două teste noi din `pagina/` (worklet-urile offline eliberate, `<audio>` cu `srcObject` auzit în Web Audio) la octet; teste 74 / 255, test262 48 954 / 48 974 = cifra Navigatorului; nimic pentru placă.
- [x] **P6-716** (PREDAREA `e25-revizie-os` T76, RO76-1) rotița USB: rapoartele fără mișcare a mouse-ului nu mai numără spre pragul de 64 → o derulare lungă cu mouse-ul nemișcat nu mai oprește rotița (diff-ul revizorului); fantoma tot se oprește. QEMU `usb-mouse`, `mouse`, `usb-hotplug` TREC. Plan: `docs/plans/P6-716.md`.
- [x] **P6-717** (C-216 nota centrului 31 dec 07:17 (2)) pachetul cu șirul lângă el: `copiaza-pachet` primește bucățile trecute și în `SHA256SUMS` (forma pe care o cere `verifica-pachet`; suma = cea din `index.json`), înainte REFUZAT; lista finală a probei de 200 de pași (hub `integrare/cyber-universe/C-216/`) = `copiaza-pachet linia_noua_16x768` + `verifica-pachet linia_noua_16x768` pe stick (pe disc stă `bucata_00027.bin` de la S218). QEMU nou `auto-lista-pachet-bucati` (PICĂ fără reparație), `antrenare-copiaza-pachet`, `auto-lista-noaptea-1`, `verifica-pachet` TREC. Plan: `docs/plans/P6-717.md`.
- [x] **P6-718** (predările `e25-revizie-os` T77 / `e25-revizie-motor` P717) RO77-1: o copie de pachet a listei care nu se încheie cu `GATA` / `DEJA PE DISC` (sau un rând de copie refuzat de listă) oprește rândurile care citesc pachetul și acordul `punct-nou`, ca un `verifica-pachet` refuzat; R77-1: blocul din `LISTA-NOPTII.md` §8 cu nume. QEMU nou `auto-lista-copie-refuzata` + 5 vechi TREC. Plan: `docs/plans/P6-718.md`.
- [x] **P6-688** (C-215 (A) p. 5) fereastra lui Kronos se poate mări (butonul din bară, a doua apăsare înapoi) și trage de colț (cel puțin 640 × 400); serverul de ferestre are ferestre redimensionabile la cerere (`Window::open_resizable`, `Event::Resize`); QEMU `kronos-fereastra` 25 / 25. Plan: `docs/plans/P6-688.md`.
- [x] **P6-689** (PREDAREA `e25-revizie-os` trecerea 69) fereastra lui Kronos: „1.” al unei liste nu mai e sfârșit de propoziție (RO69-1), răspunsul încheiat pe ultimul simbol nu mai e tăiat (RO69-2), istoricul citit o dată cât Kronos scrie (RO69-3), Home se oprește la fereastra plină (RO69-4), răspunsul nesalvat rămâne pe ecran (RO69-5); QEMU `kronos-fereastra` 27 / 27. Plan: `docs/plans/P6-689.md`.
- [x] **P6-690** (B-007) cadrul fizic 0 nu se mai recuperează din memoria bootloader-ului și nu se mai dă ca rădăcină de tabele: programele nu mai cad rar la prima instrucțiune; găsit cu P6-689, care îl declanșa sigur în `kronos-kgr`; QEMU `kronos-kgr` 118 / 118, `boot` 16 / 16. Plan: `docs/plans/P6-690.md`.
- [x] **P6-697** (PREDAREA `e25-revizie-os` trecerea 71) „Antrenare Kronos”: `RO71-1.diff` aplicat neschimbat (un singur shell pe fereastră; după o așteptare tăiată, `r` așteaptă același răspuns, fără a doua citire de 1,1 GB), RO71-2 (Esc merge și cât citește), RO71-3 (`antrenare punct-513` spune dacă punctul s-a schimbat între antet și sumă); QEMU `kronos-fereastra` 48 / 48 (3 citiri, 1 shell), `antrenare-model-513` 27 / 27. Nimic pentru placă. Plan: `docs/plans/P6-697.md`.
- [x] **P6-698** (PREDAREA Telecomanda, mic) în căutarea din bară, „kronos” + Enter deschide acum fereastra „Vorbeste cu Kronos” (uneltele de consolă vin după ferestre și, alese, se deschid într-un terminal, ca în meniul Start); QEMU `lansator` 21 / 21. Plan: `docs/plans/P6-698.md`.
- [x] **P6-699** (C-216 nota 30 dec 15:28) lista nopții 1 a liniei noi (varianta A, 16 din prima) repetată într-o pornire QEMU: `auto-lista-noaptea-1` (copia deoparte la octet, acordul pentru 117.064, 7 / 7 rânduri) și `-fara-loc` (fără loc: acordul REFUZAT, T54-1); `tools/test.sh` primește `disk-mb=N`; cererea de probă a lui `7cfb89d` în hub. Plan: `docs/plans/P6-699.md`.
- [x] **P6-700** (PREDAREA Navigator 87, hub `347a46178`) `js/` (tablourile „bare”: lungimea în `Object::alen`; `lazy` în motor) și preludiul + testul din `pagina/` la octet; teste 72 / 253, test262 48 954 / 48 974. Plan: `docs/plans/P6-700.md`.
- [x] **P6-701** (PREDAREA `e25-revizie-motor` R74-1) la o reluare după pană, rândul tăiat se ia din antetul `== [k/N]` al raportului, nu primul rând cu același text: lista nopții 1 tăiată în [5/7] se reia de la [5/7], fără REFUZAT și fără ESUAT; QEMU `auto-reluare-dublu` (pică fără reparație, trece cu ea), `auto-reluare`, `auto-reluare-alt`. Plan: `docs/plans/P6-701.md`.
- [x] **P6-702** (PREDAREA `e25-revizie-os` T72) RO72-2: „Antrenare Kronos” așteaptă 180 s pe ceas (nu pe numărul de evenimente) și redesenează la `Resize` cât citește; RO72-3: „+n” pe bară doar dacă încape; `LISTA-NOPTII.md` §8: copia ~1,1 GiB. QEMU `kronos-fereastra` 48 / 48, `desktop` 19 / 19. Plan: `docs/plans/P6-702.md`.
- [x] **P6-703** (C-216 nota 30 dec 17:35 (3), RO72-1) lista nopții 1 începe cu `antrenare verifica-pachet --forma 16x768`: rândul primit în lista automată; fără `BUN`, rândurile aceleiași liste care citesc pachetul NU A RULAT (nimic trimis), `punct-nou` fără acord, lista ESUAT; QEMU `auto-lista-noaptea-1` 8 / 8, `-alt-pachet` (nou), `-fara-loc`, `verifica-pachet` TREC.
- [x] **P6-696** (C-215 (B)) etichetele ferestrelor deschise pe bara desktopului, după Cauta (cea din față cyan cu linie aurie; clic = fereastra în față; anunțurile după etichete); apelul de sistem nou 59 `taskbar` (doar programele sistemului); QEMU `desktop` 19 / 19 + `windows`, `appwindow`, `cadere`, `lansator`, `teme`, `putere`, `kronos-fereastra`. Plan: `docs/plans/P6-696.md`. Cu el C-215 (B) e gata.
- [x] **P6-695** (C-215 (B)) „Antrenare Kronos” în categoria Kronos a meniului Start, doar de citit: fereastra cere shell-ului `antrenare punct-513` și spune pe înțeles pasul, dacă rularea e la capăt, pierderea, mărimea și proba; de aici nu pornește nimic (pornirea = „da”-ul lui Adrian, din lista nopții); QEMU `kronos-fereastra` 47 / 47, `desktop`, `lansator`, `ajutor`. Plan: `docs/plans/P6-695.md`. Din (B) rămân etichetele pe bară.
- [x] **P6-691** (C-215 (B)) „Rezuma un document” în categoria Kronos a meniului Start: o fereastră de ales documentul (disc / stick, doar fișierele pe care Kronos le citește), apoi rezumatul în fereastra lui Kronos; QEMU `kronos-fereastra` 32 / 32, `desktop`, `lansator`, `ajutor`. Plan: `docs/plans/P6-691.md`.
- [x] **P6-694** (PREDAREA `e25-revizie-os` trecerea 70) `RO70-1-3.diff` aplicat neschimbat: după o mărire cât Kronos scrie istoricul nu se mai recitește la fiecare desen (RO70-1), fereastra mărită nu se mai trage de bară (RO70-3); proba nouă în `kronos-fereastra` (1 mărire în timpul răspunsului, 0 recitiri); QEMU `kronos-fereastra` 37 / 37, `windows` 5 / 5. Nimic pentru placă. Plan: `docs/plans/P6-694.md`.
- [x] **P6-704** (RO70-2 + RO70-4, `e25-revizie-os` T70) colțul tras face o pânză nouă doar la 8 px (și mărimea exactă la eliberare): 200 de mișcări de 1 px = 25 de pânze, nu 200; „Rezumă un document” citește lista unui dosar mare cu tampon dublat până la 1 MiB și spune „lista e taiata” dacă tot nu încape. QEMU `kronos-fereastra` 52 / 52, `windows`, `appwindow` (rândul lui `demo` înaintea pozei: picase din ordinea rândurilor). Plan: `docs/plans/P6-704.md`.
- [x] **P6-705** (PREDAREA `e25-revizie-os` T73 + C-216 nota 30 dec 20:31 (3)) RO73-2: un rând refuzat pentru pachet sau `ore-max` nu mai arată întâi „PLACA VIDEO LUCREAZĂ” / `in lucru (inceput)`; RO73-3: `antrenare punct-nou` înaintea lui `verifica-pachet` în aceeași listă e REFUZAT (nimic scris); lista probei de 200 de pași pe pachetul nou în hub (`integrare/cyber-universe/C-216/LISTA-PROBA-200-PACHET-NOU.txt`). QEMU nou `auto-lista-ordine`, `auto-lista-noaptea-1` / `-alt-pachet` / `-fara-loc`, `auto-reluare-dublu` TREC. Plan: `docs/plans/P6-705.md`.
- [x] **P6-707** (PREDAREA Navigator 88, hub `15cf47f3b`) `js/` (tabelul de nume unic, legat între traducător și mașină: `Atoms::link` / `find`, `strings_find` / `put`, `fixed_keys`, `link_names`; `Prelude` cu tabelul de nume) și documentele din `pagina/` la octet; teste 74 / 253, test262 48 954 / 48 974. Plan: `docs/plans/P6-707.md`.
- [x] **P6-708** (C-215 (A), „chatul pe paleta temei”) fereastra lui Kronos urmează tema din Setări > Aspect: pe tema întunecată culorile propunerii, neschimbate la bit; pe cea luminoasă suprafețele, textul și albastrul lui `tema::LIGHT`. QEMU `teme` 11 / 11 (fereastra fără model: 32 083 de puncte de fond luminos, 0 întunecat), `kronos-fereastra` 53 / 53. Plan: `docs/plans/P6-708.md`.
- [x] **P6-709** (PREDAREA `e25-revizie-os` T74, RO74-1) pragul de 8 px al colțului tras se măsoară pe mărimea pe care fereastra o poate lua (marginea ecranului, minimul): sub înălțimea minimă, 200 de mișcări de 1 px = 26 de pânze (fără reparație 201). QEMU `kronos-fereastra` 55 / 55. Plan: `docs/plans/P6-709.md`.
- [x] **P6-710** (PREDAREA `e25-revizie-os` T74, RO74-3) fereastra lui Kronos pe tema luminoasă: gri 4,78 : 1 (era 3,07), albastrul rândurilor mici 4,83 : 1 (3,66), bula ta 1,29 : 1 (1,05); tema întunecată neschimbată. QEMU `teme` 12 / 12, `kronos-fereastra` 55 / 55. Plan: `docs/plans/P6-710.md`.
- [x] **P6-660** (C-215 (B), „da” Adrian 28 dec 15:41 și 18:38) fereastra de chat și desktopul în înfățișarea nouă (paleta panoului, clepsidra, coloana MODELUL / CONVERSAȚII, bulele TU / KRONOS, „Kronos scrie...”, „Trimite”; grila, ceasul mare, cartela, bara aurie în meniu), **unită în `main` 29 dec** peste P6-664 (Ctrl+S, Ctrl+L, Esc în răspuns, bula înaltă C215-2 păstrate, în desenul nou); QEMU `kronos-fereastra` 9 / 9, `desktop` 14 / 14, `teme` 8 / 8, `terminal` 13 / 13, `lansator` 19 / 19, `prima-pornire` 10 / 10. Plan: `docs/plans/P6-660.md`.
- [x] **P6-678** (C-215 (B), nota centrului 28 dec 18:39) categoria „Kronos” în meniul Start, cu semnul clepsidră: „Vorbeste cu Kronos” (`kronos-chat`) și „Modele Kronos” (`kronos-modele` = `kronos --fereastra-modele`, fereastra deschisă cu lista modelelor); „Kronos si Claude” → „Claude”; „Rezumă” și „Antrenare” în meniu: nefăcute, cu mărimea în plan (Antrenare = „da” separat). QEMU `desktop` 14 / 14 (8 categorii), `kronos-fereastra` 11 / 11, `lansator` 19 / 19, `ajutor` 16 / 16. Plan: `docs/plans/P6-678.md`.
- [x] **P6-679** (PREDAREA `e25-revizie-os`, trecerea 65) RO65-1 rândul de scris gol cât Kronos răspunde (întrebarea doar ca bulă „TU”); RO65-2 „(in folosinta)” încape în panou la orice cale; RO65-3 `ui::place`: fereastra nouă mutată 30 px pe fereastră deschisă, dar oprită la marginea ecranului cât încape întreagă. QEMU `windows` 5 / 5, `kronos-fereastra` 12 / 12, `desktop` TRECE. Nimic pentru placă. Plan: `docs/plans/P6-679.md`.
- [x] **P6-680** (PREDAREA Cyber-GPU 549, C-216 proba-24 a treia, lansarea 2868) (B) micro-loturile în RAM-ul de tranzit spațiate după cel mai mare tranzit al formei (`staging_len_max`, biblioteca `29fecfc`), oprire pe pas dacă un micro-lot trece de spațiul lui; (A) pe procesor, pașii 1–12: distinctele, tranzitul și capătul pierderilor fiecărui micro-lot față de spațiul vechi. QEMU `-513-q8-adunare-4` 118 / 118, `-513-refac-refuz` 8 / 8, `-513-oprire-unde` 27 / 27. Proba a patra: centrul. Plan: `docs/plans/P6-680.md`.
- [x] **P6-659** (C-210 nota 14:58 (2)) `docs/LISTA-NOPTII.md`: lista primei nopți de 16 straturi, variantele A (punct-deoparte) și B (doar acordul), cu rândurile așteptate; toate rândurile PRIMIT la `verifica-rand.py`.
- [x] **P6-661** (PREDĂRILE `e25-revizie-os` T54-1 / T54-2; `e25-revizie-motor` R58-1) după un `NU` al lui `antrenare punct-deoparte`, `antrenare punct-nou` din aceeași listă e REFUZAT (varianta A nu mai devine B pe tăcute); o probă `--faza-bucati` cu alt `--trecere-proba` pornește pe bucăți de la pasul 1 (înainte: refuzată, fără ieșire); teste de pornire noi, QEMU `boot` TRECUT; cererea PF-4 din hub cu `ore-max 2`. Probele întregi în QEMU (`.nou` + lista A; două probe cu `gpu trecere513-sim`): pentru bancul TUF. Plan: `docs/plans/P6-661.md`.
- [x] **P6-662** (C-216, PREDAREA `e25-drum24` 28 dec 18:30) forma de 20 / 24 de straturi doar pe o probă: diff-urile 01–03 (forma din rețetă pe un rând-probă, lotul probei nu coboară, `--mareste-24` doar în probă) pe `wip/P6-662`, cu scenariile noi. Unirea în `main`: după PF-4 și după ce centrul alege drumul (M / P). Plan: `docs/plans/P6-662.md`.
- [ ] **„fără `acc`” (C-216 E a, VITEZA nr. 5)** legat în OS, oprit implicit, după regula Cyber-GPU (`integrare/cyber-gpu/C-216/studiu_C-216_E_economii_24_cyber-gpu.md` §2): proba lui la bit vine după PF-4 și înaintea probei de 24 × 768.
- [x] **P6-666** (C-216, nota centrului 29 dec 04:11: proba-24 pe placă, 0 pași — comenzile unui pas 367.376 o. față de zona de 128 KiB) zona de comenzi 1 MiB doar pe rândul cu `--mareste-24` (lista probei neschimbată; celelalte rânduri 128 KiB, ca înainte); SIMULAREA socotește comenzile pe forma de placă (CALCUL de sus) față de 1 MiB și 128 KiB; oprirea scrie `NU A RULAT` și intră în rezumat / `ESUAT`. Plan: `docs/plans/P6-666.md`.
- [x] **P6-677** (PREDAREA Cyber-GPU 548, C-216 R-4 împreună) lista `LISTA-PROPUSA-R4-impreuna.txt` e PRIMITĂ (3 / 3), dar rândul V-R4LN (`--act-comun --ln-comun`) ar fi avut 132.720 o. de comenzi pe pas > 128 KiB → oprit de P6-307; acum rândul cu ambele cuvinte ia zona de 1 MiB a lui P6-666 (ca `--mareste-24`), restul rămân la 128 KiB. QEMU `boot` 16 / 16, `-513-refac-refuz` 8 / 8. Plan: `docs/plans/P6-677.md`.
- [x] **P6-676** (PREDAREA `e25-revizie-motor` R67-1) rândul `dupa oprire, din jurnal` spune câte evenimente de după oprire a pierdut inelul jurnalului și, dacă n-a găsit `RC_TRIGGERED` dar inelul a pierdut, trimite la `gpu-jurnal-NNN.txt`. QEMU `boot` 16 / 16, `-513-oprire-unde` 27 / 27. Nimic pentru placă.
- [x] **P6-681** (PREDAREA `e25-revizie-os` trecerea 66, RO66-1) rândul (A) al lui P6-680: „distincte” = lungimea listei `dst` a micro-lotului (pe bucăți fără ultima bucată, a țintelor), ca regula Cyber-GPU a lui PRE-2; restul rândului neschimbat. QEMU `-513-q8-adunare-4` 118 / 118. Nimic pentru placă, vine cu următorul candidat. Plan: `docs/plans/P6-681.md`.
- [x] **P6-682** (PREDAREA Navigator 84, hub `bf9e257e1`) `js/` (doar `cyber_js` la cod) și documentele `pagina/` la octet; teste 66 / 252, test262 48 954 / 48 974. Nimic pentru placă. Plan: `docs/plans/P6-682.md`.
- [x] **P6-684** (PREDAREA Navigator 85, hub `4ce1f5600`) `js/` (doar `cyber_js` la cod: harta de biți a colectorului, destructurarea, numele metodelor) și documentele `pagina/` la octet; teste 67 / 252, test262 48 954 / 48 974. Nimic pentru placă. Plan: `docs/plans/P6-684.md`.
- [x] **P6-692** (PREDAREA Navigator 86, hub `84ab83725`) `js/` (doar `cyber_js` la cod: `replace` direct, numele / lungimea funcțiilor native, RO67-1) și documentele `pagina/` la octet; teste 70 / 252, test262 48 954 / 48 974. Nimic pentru placă. Plan: `docs/plans/P6-692.md`.
- [x] **P6-693** (PREDAREA Telecomanda T1-g) `T1g-scenarii.diff` aplicat neschimbat: proba `telecomanda` așteaptă prima `verifica`, rândul „primul cadru CEC3” se scrie și după un cadru vechi; QEMU `telecomanda`, `telecomanda-cec3` TREC. Nimic pentru placă. Plan: `docs/plans/P6-693.md`.
- [x] **P6-683** (PREDAREA Cyber-GPU 552 + `e25-revizie-os` trecerea 67) P6-680 în candidatul nopții de 16 × 768 (spațiul 77 824 B, N-1 … N-3) + RO67-2: rândul de capăt al lui (A) numește separat micro-lotul n−2 (fără vecin); RO67-1 (`js/`) rămâne Navigatorului. QEMU `-513-q8-adunare-4` 119 / 119; `[candidat]` pentru noaptea de 16 × 768, cererea de probă în hub. Plan: `docs/plans/P6-683.md`.
- [x] **P6-675** (PREDAREA Navigator 83, hub `d7eb9c37c`) `js/` (doar `cyber_js` la cod) și documentele `pagina/` la octet; teste 65 / 252, test262 48 954 / 48 974. Nimic pentru placă.
- [x] **P6-674** (PREDAREA Cyber-GPU 547, C-216: proba-24 oprită la pasul 11 = defect MMU în jurnale) biblioteca `76a804e` (câmpurile lui `RC_TRIGGERED`: Xid, canal, VA-ul defectului) + (a) lansările părții oprite cu numele lor, (b) harta zonelor pasului cu VA la pasul 1, (c) rândurile `RC_TRIGGERED` copiate lângă oprire, cu adresa pusă pe hartă și căutată în tabelele OS. Nimic nou pentru placă. Gata: QEMU `boot`, `-513-oprire-unde` (SIMULARE: Xid 31, canalul 7, `NEMAPATA`).
- [x] **P6-673** (PREDĂRILE `e25-revizie-os` RO62-1 și `e25-revizie-motor` §3a, 29 dec) pe paza cu două locuri rândurile pasului și cel de la capăt scriu numărul adevărat de părți (`p1.len() + p2.len()`, nu `n_parts`); eroarea lui #513 are eticheta lui #513, nu a antrenării mini. Gata: QEMU `boot` 16 / 16, `-513-oprire-unde` 14 / 14 (rândul nou `antrenare #513 pe placa: oprita: timeout … (eroarea antrenarii #513; …)`).
- [x] **P6-672** (C-216, nota centrului 29 dec 13:15: proba-24 oprită la partea 12 a pasului 11) zona de comenzi exclusă (CALCUL: fiecare pas pe aceleași locuri; `simulate_guard_steps` pe toți pașii rulării, rând nou în raport) + rândul `unde s-a oprit placa` (înregistrările părții citite după oprire → lansarea oprită și programul); SIMULARE `gpu oprire513-sim`, scenariul `-513-oprire-unde` 14 / 14.
- [x] **P6-671** (PREDAREA Navigator 82, hub `6ba49f58e`; C-216 nota 12:10) `js/` și documentele `pagina/` la octet (teste 62 / 252, test262 48 954 / 48 974); rândul nopții cu `--adunare-fara-acc` pregătit pe hârtie: azi REFUZAT (`--faza-bucati`), variantele în `docs/LISTA-NOPTII.md` §7. Plan: `docs/plans/P6-671.md`.
- [ ] **„Fără `acc`” pe faza pe simboluri a rândului nopții** (după P6-671 §7): cod doar după alegerea variantei de centru / Cyber-GPU; oprit implicit; hotărârea de intrare în noapte: Adrian (~3 ian).
- [x] **P6-670** (PREDAREA Cyber-GPU R-4 pașii 2 + 3, C-216 E b) „refac în loc să țin” legat în OS, oprit implicit: `--act-comun` (o zonă `act` pentru toate straturile, refăcută cu `gelu_tr`) și `--ln-comun` (`h1` / `h2` comune, refăcute cu `ln_fwd`); A-1 semnătura punctului, A-2 fără F7, A-3 rândurile din raport, A-4 poarta; pe bucăți refuzat. QEMU `boot` 16 / 16, `-513-refac-refuz` 7 / 7, `--lungi -513-refac` 11 / 11 (`ACELEASI NUMERE` la bit cu martorul); `579ea67` [candidat]. Plan: `docs/plans/P6-670.md`.
- [x] **P6-669** (PREDAREA `e25-revizie-os` RO60-1 / T60) un rând #513 refuzat înainte de primul pas (T46-2, Z4-2 disc plin, `--din-deoparte` …) scrie acum `antrenare #513 pe placa: NU A RULAT: refuzat inainte de primul pas` → lista se încheie ESUAT, nu GATA; diff-ul reviziei aplicat neschimbat + teste de pornire (QEMU `boot` 16 / 16, `ghpush` 166 / 166, `-513-loc` 13 / 13). Plan: `docs/plans/P6-669.md`.
- [x] **P6-668** (PREDAREA Cyber-GPU 545 p. 2–3, C-216) biblioteca Cyber-GPU `367721c` → `e9c4ba4` (fereastra BAR0 nu mai scrie peste o citire 0xffffffff; `StepCut`) + rândul bibliotecii `StepCut::fit_line` lângă rândul OS al comenzilor unui pas, pe aceeași listă (QEMU `boot`, `-513-doua-locuri` 46 / 46: 4976 = 4976 octeți, fără nepotrivire). Plan: `docs/plans/P6-668.md`.
- [x] **P6-667** (PREDAREA Navigator 79–81, hub `840374fbc` / `ea459f0ce`) `js/` (tabelele de proprietăți, B6 276–281) și documentele `pagina/` la octet; teste 58 / 252, test262 (vezi jurnalul).
- [x] **P6-665** (PREDAREA `e25-revizie-os` RO57-1 / T57; ordinea `e25-revizie-motor` P662-76e9279) punctul de control scris într-un fișier recitit pe SHA-256 câte 4 MiB, generația veche din primii 96 de octeți: 2 copii în heap în loc de 3 (−2.095 MiB la 24 × 768); diff-ul aplicat neschimbat pe `main` (`01e3b0b` [candidat]) și pe `wip/P6-663-b`; QEMU `antrenare-punct-bucati`, `-513-punct` TRECUT. Plan: `docs/plans/P6-665.md`.
- [x] **P6-664** (C-215 (A), nota 18:39; PREDĂRILE `e25-chat-os` 01–07 și `e25-revizie-os` T56) chatul cu Kronos: istoria adăugată la capăt (RO56-1, pierderea istoriei de peste 64 KiB), scoaterea discuției (Ctrl+S / `kronos --scoate`) în bucăți de 64 KiB, răspunsul lung oprit din Esc, alegerea modelului (Ctrl+L), bula înaltă, litera tăiată; diff-urile aplicate neschimbate; QEMU `kronos-fereastra` TRECUT (captura refăcută: rândul de ajutor are tastele noi). Plan: `docs/plans/P6-664.md`.
- [x] **P6-663** (C-216 (E), nota 19:15 la C-210; PREDAREA Cyber-GPU 540, nota V5; PREDAREA `e25-revizie-os` RO58-1 / T58) „fără `acc`” legat în OS, oprit implicit: `--adunare-fara-acc` (ultimul cuvânt; doar cu `--adunare-loturi-N` + `--zone-comune`, pe simboluri, cu `-cst`), `g` ține suma, `tab` în locul lui `acc`, `finish_no_g` + paza `check_no_g`, `colsum_tab_add` (SHA-256 verificat). Oprirea din SIMULARE („program necunoscut”) = `colsum_tab_add` și tabelul lui lipseau din lista `maps` a trimiterilor (T58, +2 rânduri, aplicat neschimbat). QEMU `--lungi -513-fara-acc` TRECUT 10 / 10 (FA-1 `ACELEASI NUMERE` la bit), `boot` TRECUT; unit în `main` 29 dec. Plan: `docs/plans/P6-663.md`.
- [ ] **Repetiția întreagă a listei nopții în QEMU cu antrenarea în SIMULARE** (lista, cu lanțul prefăcut, e gata: P6-699; ce rămâne = aceeași listă cu pașii în SIMULARE, ~5–8 h fără KVM): scenariu `--lungi` nou, pe bancul TUF.
- [x] **P6-618** (C-210 nota 08:54 (3)) unirea `wip/tuf-z7-4` (`ea69c0a`, P6-TUF-128, Z7-4): `kronos` verifică KREF și `--vectori` rând cu rând (`forward_rows`), fără logit-urile întregii secvențe în cei 32 MiB; QEMU `kronos-kgr` 118 / 118, `kronos-kgr-1` 97 / 97. Proba cu 512 simboluri pe modelul mare: nefăcută (cere un fișier de vectori nou de la Kronos). Plan: `docs/plans/P6-TUF-128.md`.
- [x] **P6-599** (C-210, PREDAREA Cyber-GPU K2 / K5 `2a59e80`, „înaintea nopților lungi”) punctul de control al rulării #513 cu valori care nu sunt numere se scrie la `….nefinit`, cel bun rămâne, rularea se oprește sigur; reluarea verifică și `adam.m` / `adam.v`; o rulare din pachet poartă în semnătură SHA-256 al lui `ferestre.bin` și `index.json` (altă listă = „alte date”, punct fără amprentă nereluat, amprenta trece la faza pe simboluri). QEMU `boot`, `antrenare-ferestre`, `kronos-gpu-antrenare-513-punct`. Nimic nou pentru placă. Plan: `docs/plans/P6-599.md`.
- [ ] (C-210, nota 18:06 (2)) restul din „Primele 10” ale `e25-revizie-os` (după Z4-1 … Z5-2); Z4-2 partea a doua gata (P6-654); rămâne Z5-2: reîncercarea raportului și mutarea lui pe `/disk/raport` (scriere pe discul propriu — de întrebat centrul dacă intră sub „da”-ul pentru `/disk`).
- [x] **P6-598** (C-210, nota 18:06 (3)) unirile Laboratorului: `wip/tuf-sdoc` 0018116, `wip/tuf-foi` b1476f7, `wip/tuf-docx` 24127a9, `wip/tuf-pdf-adnotari` 436b0d6 — unite în `main` (conflicte doar la rândurile de test din `kernel/`, ambele păstrate); QEMU `documente-suita`, `documente-word`, `documente`, `pdf-adnotari`, `pdf`, `foi`, `boot` 7 / 7. Ramurile rămân. Plan: `docs/plans/P6-598.md`.
- [ ] (C-210, nota 17:31) legarea `echipa-25/e25-note` (`note_ec1`) și `e25-pachete` (`pachet_kronos`) în OS — după probele de pe placă de acum.
- [x] **P6-590** (CI programat roșu 23 dec, `teste-12`) `auto-urgenta` aștepta textul vechi „limita automata” de dinainte de P6-582; acum „limita automata a listei”. QEMU 1 / 1 (`c908d5f`).
- [x] **P6-591** (C-206, notele centrului 23 dec 13:51 / 14:02) `copiaza` prin punte răspunde imediat și copiază pe un fir al lui, bucată cu bucată (1 MiB); puntea
  răspunde între timp, mersul în `stare`, capătul în jurnal; o copie odată, fără repornire / actualizare cât merge. Încetineala: FAT32 parcurge tot lanțul la fiecare scriere. cargo 36, QEMU `punte`, `punte-tine`. Plan: `docs/plans/P6-591.md`.
- [x] **P6-592** **FAT32: scrierea la capătul unui fișier mare** (din P6-591): `write` pornește de la capătul salvat al lanțului (verificat: mărimea + capătul în FAT), iar clusterele luate noi nu mai trimit citirea sursei la început; copia de 24 MiB în bucăți de 1 MiB: 790 de pași prin FAT în loc de ~18 000. QEMU `fat-mare`, `fatwrite` 2 / 2. Plan: `docs/plans/P6-592.md`.
- [x] **P6-588** (C-205, Q-17, nota centrului 23 dec 11:24) „NU TRECE” la K-C1 = regula pornirii de la zero (pierderea pasului 1 în 2 % de ln V), greșită pentru un start din
  modelul antrenat al pachetului: din pachet trece acum cu pierderea cel mult ln V + 2 %; regula veche afișată lângă. Doar verdictul; nimic nou pentru placă. QEMU `kronos-gpu-antrenare-513-pasi` 1 / 1. Plan: `docs/plans/P6-588.md`.
- [x] **P6-587** (C-210, nota centrului 23 dec 09:13: „jurnalul pierderii pe fereastră, ca harta să se strângă din mers”; PROBE-1 E-1) `--pierderi-ferestre` la capătul rândului
  unei nopți (după `--ferestre-pachet` / `--faza-bucati`): pierderea fiecărei ferestre scrisă pe disc la fiecare punct de control (KPF1, recitit), pentru harta greutății lui Kronos. Oprit implicit; nimic nou pentru placă. QEMU `kronos-gpu-antrenare-513-pierderi` (16 ferestre, recitite) + `ghpush` (forma rândului). Plan: `docs/plans/P6-587.md`.
- [x] **P6-586** (C-199, a patruzeci și doua PREDARE Navigator, hub `e665c9ccb`; a 41-a e cuprinsă în ea) `pagina/` = codul predat, la octet (19 fișiere schimbate): culorile animate
  amestecate ca în Chrome (Oklab pentru culorile scrise nou, `color-mix()` cu `currentcolor`), `animation-range` citit corect; `js/` neschimbat. Teste proprii 191, construirea pentru nucleu. Nelegat de `web/`. Plan: `docs/plans/P6-586.md`.
- [x] **P6-579** (C-199, a patruzecea PREDARE Navigator, hub `b2f9db04e`) `pagina/` = codul predat, la octet (19 fișiere; trecerile de vedere, scriptul JSON cu codarea
  elementului); `js/` neschimbat. Teste proprii 189, construirea pentru nucleu. Nelegat de `web/`. Plan: `docs/plans/P6-579.md`.
- [x] **P6-578** (C-206 pasul 2; „da” Adrian 22 dec 12:13) prin punte, unelte noi `reporneste` (în OS sau, cu cheia `permite-windows-o-data`, o dată în Windows) și
  `opreste-calculatorul` (ACPI S5, nou în nucleu); refuzate cât lucrează placa, în primul minut al unei versiuni noi, înainte de confirmarea gărzii și într-un ciclu de probe.
  Fapta vine după răspuns, cu rândul ei în jurnal și discurile golite. QEMU `punte`, `punte-tine`, `punte-reporneste`, `punte-opreste`: 4 / 4. Plan: `docs/plans/P6-578.md`.
- [x] **P6-580** (C-206 pasul 3; „da” Adrian 22 dec 12:09–12:13) prin punte, unelte noi `lista-porneste` (exact textul verificat cu `lista-verifica`, cu SHA-256-ul lui, toate rândurile
  PRIMIT, doar cu cheia lui Adrian `permite-punte-lista`, cu coada oprită și nimic altceva în lucru; rulează ca o listă găsită la pornire), `coada-opreste` (merge și cât lucrează placa)
  și `coada-porneste` (ridică doar oprirea pusă prin punte). `stare` arată coada. QEMU `punte` (lista `ceas 5 / ramai / hw` pornită prin punte, rulată, închisă). Plan: `docs/plans/P6-580.md`.
- [x] **P6-581** (nota centrului 23 dec 00:07, K-C1, C-205 p. 2) un pachet cu `index.json` în `SHA256SUMS` își aduce șirul de date (W2 + conversație): indexul din pachet,
  bucățile noi lângă pachet (copiate de `antrenare copiaza-pachet`), cele W2 din `/disk/antrenare/date`; `index.json` W2 neatins. QEMU 5 / 5. Plan: `docs/plans/P6-581.md`.
- [x] **P6-582** (C-206 pasul 6) prin punte, unealta `opreste-urgent` (nivelurile 1 și 2 ale C-200, merge și cât lucrează placa; la capăt repornire): refuzată fără lucru sau cu o oprire
  în curs; jurnalul `punte …` pe stick, hub-ul neatins. cargo 15 + 8 + 9, QEMU `urgenta`, `punte`, `punte-tine`, `punte-reporneste`, `punte-opreste`: 5 / 5. Plan: `docs/plans/P6-582.md`.
- [x] **P6-583** (C-206 pasul 5; predarea Cyber-GPU `2c9524d`) prin punte, unealta `placa` (doar citire, și cât lucrează placa): placa video din copia în RAM a ultimei citiri a tabloului
  (`card_view`: LUCREAZA cu MASURAT ≤ 10 s / TABLOU MUT / ODIHNA / LIPSESTE) + temperatura procesorului; se citesc în plus `/usb/antrenare` și `/usb/hub/urgenta.txt`. Nimic nou pentru placă.
  cargo 16 + 8 + 10, QEMU `punte`, `punte-tine`, `punte-reporneste`, `punte-opreste`, `urgenta`: 5 / 5. Plan: `docs/plans/P6-583.md`.
- [x] **P6-584** (C-206 pasul 4) prin punte, unealta `actualizeaza` (`versiune` = `os-<număr>`, doar Release oficial semnat): Release-ul pus pe discul de pe care a pornit OS-ul (Kingston sau stick), apoi
  repornire în el; neconfirmat = revine singur la cel vechi (`boot/vechi/`, P6-550 / P6-553). Cere cheia de semnare și `hub/coada-reporneste`; refuzat cât lucrează placa sau rulează altceva; capătul în
  `/disk/raport/punte.txt`. cargo 17 + 8 + 10, QEMU `punte`, `punte-reporneste`, `punte-opreste`, `update`, `revenire`, `ghpush` 6 / 6. Plan: `docs/plans/P6-584.md`.
- [x] **P6-585** (C-209, PLAN-OS 5.6 „citit și trimis un mesaj”) `email proba [secunde]`: proba întreagă a contului într-un rând de listă — IMAP și autentificarea, cea mai nouă scrisoare citită
  fără semnul „citită”, o scrisoare cu un cod trimisă contului propriu și așteptată înapoi; `EMAIL PROBA: TRECE` / `PICA la pasul N`. Nu scrie adrese, expeditori sau subiecte (raportul e public),
  nu șterge nimic, nu atinge agenda și „Trimise”. QEMU `email-proba`, `email`, `email-agenda`, `email-redirectionare` 4 / 4. **Pe workstation așteaptă:** contul + parola de aplicație pe stick (Adrian). Plan: `docs/plans/P6-585.md`.
- [x] **P6-575** (C-202, întrebarea laboratorului 22 dec 14:36) jurnalul punții `/disk/raport/punte.txt` are acum căderile (cât a stat legată), refuzurile la sunat și fiecare
  legare din nou (cât a stat nelegată); `punte stare` spune de cât e nelegată. Răspuns: după o cădere puntea sună singură din nou (5 s … cel mult 5 min), dar nu după o repornire a OS-ului.
  QEMU `punte`, `punte-tine`: 2 / 2; nimic nou pentru placă. Plan: `docs/plans/P6-575.md`.
- [x] **P6-570** (nota centrului 21 dec 13:46) scriptul din Windows alege pornirea după partiția stick-ului, nu după nume sau după un identificator vechi, și nu mai ia Kingston-ul drept
  stick. Probat fără mașină (PowerShell în cloud, date inventate, DA 23 dec 00:35): `tools/windows/proba-bucla-automata.ps1` 12 / 12; unit în `main`. Pe workstation rămâne doar `citeste`. Plan: `docs/plans/P6-570.md`.
- [x] **P6-571** (C-205 pasul 1; „da” Adrian 21 dec 22:36) `instaleaza-os kronos`: modelele de conversație (`kronos/`), textele notelor și pachetele cerute după nume, de pe stick
  pe Kingston, cu suma verificată înainte și după; un fișier altfel pe disc nu se scrie peste. QEMU `instaleaza-os`, `auto`: 2 / 2. **Așteaptă:** rândul în lista centrului. Plan: `docs/plans/P6-571.md`.
- [x] **P6-572** (cererea centrului 22 dec 03:05, C-205 pasul 1) rândurile exacte pentru OS-ul 1.9 și Kronos pe Kingston: o listă pe `cand-795b`, de pe stick, cu `hub/permite-disc`
  (`instaleaza-os`, `scrie`, `kronos` de două ori). Nimic nou în cod; `cand-795b` = `cand-795a` + doar `instaleaza-os kronos`. QEMU `instaleaza-os`: 1 / 1. Plan: `docs/plans/P6-572.md`.
- [x] **P6-573** (C-205, nota laboratorului 22 dec 10:20) cheia publică de semnare a lui Adrian unită în `main` (`/etc/cheie-actualizari.pub`); CI-ul oprește Release-ul
  dacă semnătura nu se potrivește cu ea; testul cozii care presupunea un OS fără cheie o scoate și o pune la loc. QEMU 4 / 4. Plan: `docs/plans/P6-573.md`.
- [x] **P6-574** (C-205 pasul 2, cererea Kronos din `stare/kronos.md`, 22 dec 11:20) raportul oricărei rulări lungi #513 are pierderea medie pe minut la minutele 5, 30, 120, 240
  ale ceasului rețetei (`--rata-kronos`; fără el: `NESOCOTITA`), cu motivul la un minut fără pași. Răspunsul la cele două șiruri: azi un singur șir (W2); propus un șir amestecat. QEMU `kronos-gpu-antrenare-513-pasi`, `-rata`: 2 / 2. Plan: `docs/plans/P6-574.md`.
- [ ] **Paznicul și examenele lungi din listă** — așteaptă Adrian (nota centrului 16 dec 02:55: deocamdată nu se schimbă). În listă, paznicul pe nucleu armat de un
  `test-placa` rămâne armat după el (`tco::end_cycle` e chemat doar de ciclu), iar hrănirea cere un rând de jurnal la cel mult 30 de
  minute; ieșirea unui program nu se numără. Un rând lung pe procesor după un test (1.5) poate fi tăiat de o repornire. Ocolire de azi:
  examenul înaintea testelor. Propunere: ieșirea programului = semn de viață (ca pașii lungi, P6-439). Citit în cod, neprobat.
- [~] **P6-523** (C-202, prioritar în etapa 3) puntea Claude ↔ OS, conector MCP propriu: **planul e scris**, `docs/plans/P6-523.md`; toate cele patru
  răspunsuri sunt date (20 dec): varianta O (OAuth, la laborator). Partea fără rețea: P6-559.
- [x] **P6-548** (C-199) a douăzeci și patra predare Navigator (hub `f3a4583fa`): `pagina/` la zi (fișiere, liste, întrebări, tipărire, mouse-ul în câmpuri, codificarea
  ghicită); motorul `js/` neschimbat. Teste proprii 50 + 143; test262 nerulat din nou. Nelegate de `web/`. Plan: `docs/plans/P6-548.md`.
- [x] **P6-TUF-115 unită, P6-547** (cererea laborator-tuf 18 dec 20:30; PLAN-OS 5.6) e-mailul: o agrafă în listă pe scrisorile cu fișiere. La verificare, un defect
  reparat: scrisoarea care e chiar un fișier (PDF-ul trimis singur de un scaner) sau un text cu nume n-avea agrafă. Scenariu nou `email-agrafa`; QEMU 23 / 23.
  Neprobat pe un cont adevărat. Plan: `docs/plans/P6-547.md`.
- [x] **P6-546** (cererea laborator-tuf 18 dec 18:20) `wip/tuf-email-clic` (`bd9708f`) unită din nou, pentru o probă care pica uneori („cadre pierdute după ELF”).
  Cauza era în proba comună de după fiecare scenariu: număra memoria cât încă se închidea un program. Reparată acolo, plus aceeași scăpare în
  `email-clic-capcane`. Doar probe. Plan: `docs/plans/P6-546.md`.
- [x] **P6-TUF-114 unită, P6-544** (cererea laborator-tuf 18 dec 15:50; PLAN-OS 5.6) e-mailul: clic pe rândul atașamentului îl deschide. La verificare, patru defecte
  reparate, între care: dublu clic pe o scrisoare din listă pornea un atașament; dublu clic pe „Sterge” ducea în Coș două scrisori. Scenariu nou `email-clic-capcane`.
  Neprobat pe un cont adevărat. Plan: `docs/plans/P6-544.md`.
- [x] **P6-545** (CI) `kronos-gpu-mm-tc-f16-dxdw` depășea limita de 2 400 s pe unele mașini GitHub (CI 768, 770; în 771 a trecut cu 4 minute sub ea). Nu e codul: același arbore
  trece în sesiune. Limita e acum 4 800 s. Plan: `docs/plans/P6-545.md`.
- [x] **P6-542** (CI roșu) partea `stick` din CI 768 cădea la `verifica-rand.py`: lista albă cheamă de la P6-537 o funcție pe care unealta n-o copia; aceeași greșeală
  era în `main` și ar fi oprit Release-ul de noapte. Reparat; pasul întreg din CI rulat în sesiune: trece. Plan: `docs/plans/P6-542.md`.
- [x] **P6-543** (C-199) a douăzeci și treia predare Navigator (hub `4e749c7c4`): `pagina/` la zi (întrebările despre ecran, calculele și culorile din stiluri, tastele);
  motorul `js/` neschimbat. Teste proprii 50 + 113; test262 nerulat din nou. Nelegate de `web/`. Plan: `docs/plans/P6-543.md`.
- [x] **P6-TUF-113 unită, P6-541** (cererea laborator-tuf 18 dec 13:54; PLAN-OS 5.6) e-mailul: tastele 1–9 deschid atașamentul în programul lui. La verificare, patru
  defecte reparate, între care: un pachet de programe primit ajungea dintr-o tastă la instalare; un program numit `factura.pdf` era păstrat lângă documente; tasta ținută
  apăsată deschidea mai multe ferestre. Scenariu nou `email-deschide-capcane`. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-541.md`.
- [x] **P6-TUF-112 unită, P6-540** (cererea laborator-tuf 18 dec 11:44; PLAN-OS 5.6) e-mailul: atașamentul ales dintr-o listă de fișiere. La verificare, șapte defecte
  reparate, între care: fișierul cu parola contului apărea în listă și se putea trimite; `/usb/poza` scris întreg devenea `/usb/poza.png`; un nume cu virgulă nu pleca.
  Scenariu nou `email-fisiere-capcane`; QEMU 19 / 19. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-540.md`.
- [x] **P6-TUF-110 + P6-TUF-111 unite, P6-538** (cererea laborator-tuf 18 dec 10:15; PLAN-OS 5.6) e-mailul: filtrul listei (necitite / cu stea) și mai multe scrisori
  deodată. La verificare, cinci defecte reparate, între care: Ctrl+A imediat după Ctrl+T nu alegea nimic; un refuz pierdea alegerea; un dosar refăcut între timp putea
  muta alte scrisori. Scenariu nou `email-alese-refuz`. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-538.md`.
- [x] **P6-539** (C-199) a douăzeci și doua predare Navigator (hub `98f147f15`) în `js/` și `pagina/`: mișcările scrise în CSS, `@import`, ferestrele modale, Tab prin meniuri.
  Teste proprii 50 + 106; test262 48 954 / 48 974, rulat de noi. Nelegate de `web/`. Plan: `docs/plans/P6-539.md`.
- [x] **P6-537** (C-201, cererea centrului 18 dec 07:58) `antrenare model-pe-stick [<pas>…]`: modelele #513 de pe disc în `/usb/kgr-din-os/`, recitite și comparate.
  QEMU 4 / 4 + o copie la mărimea adevărată. **Pe placă: TRECE** (18 dec 11:30, `cand-752b`: 2 modele, aceiași octeți, 778 s și 938 s). Plan: `docs/plans/P6-537.md`.
- [x] **P6-TUF-109 unită, P6-536** (cererea laborator-tuf 18 dec 06:30; PLAN-OS 5.6) e-mailul: steaua pe scrisorile importante. La verificare, patru defecte reparate:
  steaua peste un subiect lung, scrisoarea deschisă fără stea, Ctrl+I pierdut după Ctrl+U, dosarul care nu păstrează stele. QEMU 14 / 14. Neprobat pe un cont adevărat.
  Plan: `docs/plans/P6-536.md`.
- [x] **P6-519** (C-198 pasul 1.9, partea OS) faza „pe bucăți” în rularea #513: toți cei 5 pași în `main`, doar SIMULARE (`--faza-bucati`, același rând de două ori în listă).
  `kronos-gpu-antrenare-513-trecere` verde în CI 762. **Proba pe placă așteaptă „da”-ul lui Adrian** (4 programe noi + pachetul S174 pe disc); până atunci rândul e refuzat pe nume.
- [x] **P6-535** (C-199) a douăzeci și una predare Navigator (hub `0740a9141`) în `js/` și `pagina/`: formularele din tabele, `<base target>`, ferestrele despărțite,
  butoanele acoperite. Teste proprii 50 + 103; test262 48 954 / 48 974, rulat de noi. Nelegate de `web/`. Plan: `docs/plans/P6-535.md`.
- [x] **P6-534** (PREDARE Cyber-GPU 18 dec 00:12; PLAN-OS 3.8) rândurile procesorului unei nopți întregi ajung și într-un fișier mic, `…-procesorul-513.txt`: la 1.7
  se pierduseră la trimitere (fișierul mare trece de 1 MiB) și viteza rămăsese nejudecată. QEMU `auto-randuri`, `auto-randuri-blocat`, `antrenare-model-513`. Nimic nou
  pentru placă. Plan: `docs/plans/P6-534.md`.
- [x] **P6-TUF-107 + P6-TUF-108 unite, P6-532** (cererea laborator-tuf 17 dec 22:00; PLAN-OS 5.6) e-mailul: ciornele redeschise și semnătura. La verificare, șapte defecte
  reparate, între care: ciorna unui răspuns putea pleca la altcineva (un rând ascuns în subiect); ciorna celui de-al doilea cont pleca din contul de pe ecran. QEMU 13 / 13.
  Neprobat pe un cont adevărat. Plan: `docs/plans/P6-532.md`.
- [x] **P6-533** (C-199) a douăzecea predare Navigator: `js/` + `pagina/` = hub `3051f16f6`; test262 rulat și de noi, 48 954 / 48 974; dicționarul `br` = cel din RFC 7932.
  Plan: `docs/plans/P6-533.md`.
- [x] **P6-TUF-106 unită, P6-531** (cererea laborator-tuf 17 dec 18:30; PLAN-OS 5.6) e-mailul: agenda de adrese, cu lista celor potriviți la „Catre”. La verificare, șapte
  defecte reparate, între care: Tab putea înlocui o adresă scrisă întreagă cu alta din agendă; agenda necitită o dată era rescrisă goală. QEMU 10 / 10. Neprobat pe un
  cont adevărat. Plan: `docs/plans/P6-531.md`.
- [x] **P6-530** (C-199) a nouăsprezecea predare Navigator: `js/` + `pagina/` = hub `1d7480820`; motorul nu mai curăță memoria prea devreme; test262 rulat și de noi,
  48 954 / 48 974. Plan: `docs/plans/P6-530.md`.
- [x] **P6-TUF-105 unită, P6-528** (cererea laborator-tuf 17 dec 16:30; PLAN-OS 5.6) e-mailul: mai multe conturi. La verificare, șapte defecte reparate, între care:
  parola unui cont în plus era citibilă de orice program; un cont scris greșit bloca Ctrl+K; vestea aduna scrisorile altor conturi, iar clicul pe ea deschidea alt
  cont. QEMU 15 / 15. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-528.md`.
- [x] **P6-529** (C-199) a optsprezecea predare Navigator: `pagina/` = hub `b32e7415a`, motorul neschimbat. Plan: `docs/plans/P6-529.md`.
- [x] **P6-525** (cererea centrului 17 dec 11:28, C-198 3.2) reluarea după pană nu mai ia punctul altui rând: compară semnătura. QEMU 4 / 4, cu scenariul nou
  `auto-reluare-alt`. **Pe placă: D2 TRECE** (17 dec 17:02, `cand-739c`). Plan: `docs/plans/P6-525.md`.
- [x] **P6-TUF-104 unită, P6-526** (cererea laborator-tuf 17 dec 11:38; PLAN-OS 5.6) e-mailul: răspunsul către toți și redirecționarea. La verificare: un nume ascuns în
  scrisoare putea schimba destinatarul; reparat. QEMU 7 / 7. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-526.md`.
- [x] **P6-527** (C-199) a șaptesprezecea predare Navigator: `js/` + `pagina/` = hub `c00feb815`. Plan: `docs/plans/P6-527.md`.
- [x] **P6-TUF-103 unită, P6-524** (cererea laborator-tuf 17 dec 09:31; PLAN-OS 5.6) e-mailul: semnul „necitită”. La verificare, șapte defecte reparate,
  între care: o scrisoare citită pe telefon rămânea cu punct și era anunțată ca nouă; Ctrl+U ținut apăsat schimba semnul de multe ori.
  QEMU 7 / 7. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-524.md`.
- [x] **P6-522** (PREDARE Cyber-GPU 17 dec 09:12, prioritară înainte de 1.7) jurnalul plăcii creștea cu 11 KiB pe pas la 6 × 4 (361 MB la capătul lui 1.6), iar
  copia lui pe stick oprea OS-ul. Acum nu mai crește, iar pe stick merg doar capetele unuia mare. QEMU `disc-propriu`, `jurnal-panica`. Pe placă neprobat.
  Plan: `docs/plans/P6-522.md`.
- [x] **P6-521** (cererea centrului 17 dec 08:58) proba D n-a pornit: un rând mare dinaintea ei ocupase toată memoria de sub 4 GiB. 384 MiB de acolo sunt
  păstrați acum pentru plăci. QEMU `ram-513` (contraproba pică exact ca placa). Pe placă neprobat. Plan: `docs/plans/P6-521.md`.
- [x] **P6-TUF-102 unită, P6-520** (cererea laborator-tuf 17 dec 07:55; PLAN-OS 5.6) e-mailul: ștergerea în Coș și mutarea. La verificare, șapte defecte
  reparate, între care: Delete ținut apăsat golea lista; o mutare părăsită ducea altă scrisoare în Coș; una adusă înapoi era anunțată ca nouă.
  QEMU 6 / 6. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-520.md`.
- [x] **P6-518** CI 750 roșu la `teste-24`: un refuz de moment al GitHub la citirea lui `cyber-gpu`, nu un test picat. Accesul se încearcă acum de 4 ori.
  Plan: `docs/plans/P6-518.md`.
- [x] **P6-TUF-101 unită, P6-517** (cererea laborator-tuf 17 dec 06:21; PLAN-OS 5.6) e-mailul: vestea scrisorilor noi pe bara de jos. La verificare, șase
  defecte reparate, între care: expeditorul și subiectul ajungeau în rapoarte, o scrisoare veche anunțată ca nouă, vestea goală la un subiect lung cu
  diacritice. QEMU 7 / 7. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-517.md`.
- [x] **P6-TUF-100 unită, P6-516** (cererea laborator-tuf 17 dec 04:24; PLAN-OS 5.6) e-mailul: copia scrisorii trimise în dosarul „Trimise”. La verificare,
  două defecte reparate: copia nu se făcea dacă serverul spunea ceva înainte de „+”; cu IMAP la Gmail și trimiterea prin alt server, copia nu o făcea
  nimeni. QEMU 5 / 5. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-516.md`.
- [x] **P6-515** (C-199, a cincisprezecea PREDARE Navigator, hub `a162568b9`) `pagina/` la zi (desenul 3D WebGL, sunetul din scripturi, regulile
  filmelor și subtitrările, filmele pe bucăți); motorul `js/` neschimbat; teste proprii 50 + 73. test262 nerulat de noi. Nelegate de `web/`.
  Plan: `docs/plans/P6-515.md`.
- [x] **P6-TUF-99 unită, P6-514** (cererea laborator-tuf 17 dec 02:35; PLAN-OS 5.6) e-mailul: dosarele și căutarea. La verificare, patru defecte reparate: lista
  dosarelor nu derula, nu mai mergea după un dosar care nu se deschide, scrisorile vechi rămâneau sub numele dosarului nou, `dosar = Arhiv&AQM-` din cont nu
  mai mergea. QEMU 5 / 5. Neprobat pe un cont adevărat. Plan: `docs/plans/P6-514.md`.
- [x] **P6-TUF-97 + P6-TUF-98 unite, P6-513** (cererea laborator-tuf 17 dec 00:55; PLAN-OS 5.6, D5) e-mailul în OS: `/bin/email` (IMAP + SMTP cu TLS 1.3) și
  fereastra lui. La verificare: parola (`/usb/email.parola`) era citibilă de orice program; acum e ascunsă ca celelalte chei. QEMU 10 / 10. Neprobat pe un
  cont adevărat. Plan: `docs/plans/P6-513.md`.
- [x] **P6-510** (predarea PRIORITARĂ Cyber-GPU, nota `C-201_jurnalul_gol`) rândurile unei rulări lungi întâi pe discul propriu (`/disk/raport`), apoi pe
  stick; semnele de după și ele; ce n-a ajuns pe stick se copiază la lista următoare sau înainte de `trimite`. QEMU `auto-randuri` (stick-ul refuză
  scrierile, două porniri) + 12. Plan: `docs/plans/P6-510.md`.
- [x] **P6-512** (aceeași notă Cyber-GPU, sfârșitul §2) un lacăt pe fiecare disc: o scriere pe stick care nu se mai întoarce nu mai oprește discul propriu și
  restul OS-ului. QEMU `auto-randuri-blocat` (pică pe codul vechi) + 23 de scenarii. Plan: `docs/plans/P6-512.md`.
- [x] **P6-511** (C-199, a paisprezecea PREDARE Navigator, hub `ebab16237`) `js/` + `pagina/` la zi (`WebAssembly`, desenele SVG din scripturi,
  animațiile SVG, `fetchLater`); teste proprii 50 + 66. test262 nerulat de noi. Nelegate de `web/`. Plan: `docs/plans/P6-511.md`.
- [x] **P6-509** (roșu pe bancul TUF, `e598741` și `bbbfde1`) repornirea de la distanță așteaptă ca telefonul să primească răspunsul (cel mult 5 s);
  `inregistrare <secunde>` dă exact atâtea secunde. QEMU `telecomanda-reporneste`, `inregistrare`, `telecomanda`, `-releu`, `-fereastra`. Plan: `docs/plans/P6-509.md`.
- [x] **P6-506** (C-201, nota centrului 16 dec 20:25 a; PLAN-OS 1.6) după antrenarea lungă OS-ul s-a oprit înainte de raport. Cauza probabilă,
  **nedovedită**: cele 5 010 rânduri scrise pe ecran de două ori, pe un nucleu lent, peste ceasul de 5 minute (nu explică tăcerea agentului). Consola
  mută ecranul cel mult de două ori pe text, `finish` pune mijlocul doar pe serial / raport, marcaje noi. QEMU `raport-lung` + 9. Plan: `docs/plans/P6-506.md`.
- [x] **P6-507** (predarea Cyber-GPU, nota C-201_1.6 §1) rândurile unei rulări lungi pe stick înainte de eliberarea memoriei
  (`/usb/raport/ciclu-auto-<data>-randuri-513.txt`). QEMU `antrenare-model-513`. Plan: `docs/plans/P6-507.md`.
- [x] **P6-508** (C-199, a treisprezecea PREDARE Navigator, hub `b312797f3`) `js/` + `pagina/` la zi (desenul, fonturile și animațiile din
  scripturi); teste proprii 41 + 63. test262 nerulat de noi. Nelegate de `web/`. Plan: `docs/plans/P6-508.md`.
- [x] **P6-TUF-95 unit** (laborator-tuf 16 dec 20:02; PLAN-OS 5.1–5.3) modulele K.G.B. de documente rulează în OS cu `std` (67 de teste): foi cu formule,
  `.docx`, PDF cu ștampile. Programul doar în imaginea scenariului. QEMU `office-std`, `kgb`. Plan: `docs/plans/P6-TUF-95.md`.
- [x] **P6-TUF-96 unit** (laborator-tuf 16 dec 22:05; PLAN-OS 5.3) `/bin/diapozitive`: vederea `.pptx`, de la zero. QEMU `diapozitive`, `ajutor`, `aplicatii`,
  `desktop`, `log`. Neprobat pe un `.pptx` real. Plan: `docs/plans/P6-TUF-96.md`.
- [x] **P6-505** `kgb-std`, `calc-std`, `pdf-std` (programe de probă, 31 MiB) doar în imaginea scenariului lor, nu și pe stick: initrd 16 MiB în loc
  de 47, iar CI-ul nu mai construiește `typst` în fiecare parte. QEMU: cele 8 scenarii de la pasul 6. Plan: `docs/plans/P6-505.md`.
- [x] **P6-504** (C-199, a douăsprezecea PREDARE Navigator, hub `f10d8287d`) `js/` + `pagina/` la zi (pagina citită pe bucăți, Înapoi fără
  reîncărcare, codificările din Asia, timpii paginii); teste proprii 40 + 56. test262 nerulat de noi. Nelegate de `web/`. Plan: `docs/plans/P6-504.md`.
- [x] **P6-TUF-89 pasul 6 unit** (laborator-tuf 16 dec 18:08; PLAN-OS 4.3) foi de calcul (`calamine`, `rust_xlsxwriter`) și PDF (`typst`) făcute în OS
  cu `std`. `wip/tuf-std-calc` `e8767cd` fără conflicte; QEMU `calc-std`, `pdf-std`, `kgb-std`, `std-hello`, `std-fire`, `boot`, `log`, `desktop`.
  `cyber_std` și `office/vendor` rămân (`office/kgb-proba` le folosește). Plan: `docs/plans/P6-TUF-89.md`.
- [x] **P6-503** (C-199, a unsprezecea PREDARE Navigator, hub `53490b2c4`) `js/` + `pagina/` la zi (politica de conținut, trecerea la https,
  `<object>` / `<embed>`, memoria „slabă” eliberată, notificarea BSD pusă); teste proprii 40 + 46. test262 nerulat de noi. Nelegate de `web/`.
  Plan: `docs/plans/P6-503.md`.
- [x] **P6-TUF-89 pasul 5 unit** (laborator-tuf 16 dec 15:29; PLAN-OS 4.3) testele K.G.B. construite cu `std` (145) + încuietorile cedate corect pe un
  procesor (defect al pasului 4). `wip/tuf-std-kgb` `eb68629` fără conflicte; QEMU `kgb-std`, `kgb`, `std-fire`, `std-fire-1`, `std-hello`, `fire`.
  `cyber_std` și `office/vendor` rămân (`office/kgb` și `office/kgb-proba` le folosesc); se hotărăște după pasul 6. Plan: `docs/plans/P6-TUF-89.md`.
- [x] **P6-502** (C-199, a zecea PREDARE Navigator, hub `1da6f8b0b`) `js/` + `pagina/` la zi (ferestrele deschise de o pagină, `Referer` / `SameSite`,
  memoria de pagini); teste proprii 39 + 41. test262 nerulat de noi (repo în afara celor permise sesiunii). Nelegate de `web/`. Plan: `docs/plans/P6-502.md`.
- [x] **P6-501** (PLAN-OS 2.4, E2) toate nucleele scriu ecranul *write-combining* (registrul PAT al nucleului 0 pe fiecare + `sfence` la predarea
  ecranului). QEMU `ecran-antrenare`, `smp-start`, `smp-2`, `windows`, `desktop`, `telecomanda`. Proba 2.4 reluată = `CERERE DE PROBĂ`. Plan: `docs/plans/P6-501.md`.
- [x] **P6-TUF-89 pasul 4 unit** (PREDARE laborator-tuf 16 dec 13:24; PLAN-OS 4.3) firele în `std`, peste `SYS_FUTEX`. `wip/tuf-std-fire` `c730a09`
  fără conflicte; QEMU `std-fire`, `std-fire-1`, `std-hello`, `fire`, `boot`. Plan: `docs/plans/P6-TUF-89.md`.
- [x] **P6-500** (predarea Cyber-GPU, C-198 §2) rândul cu tipul memoriei ecranului pe fiecare nucleu și timpul codorului, doar citire. Găsit în
  QEMU: doar nucleul 0 scrie *write-combining*, celelalte scriu fără cache (registrul PAT diferă). QEMU `ecran-antrenare`. Plan: `docs/plans/P6-500.md`.
- [x] **P6-499** (nota centrului 16 dec 12:15) jurnalele peste 1 MiB pleacă scurtate în hub, nu mai sunt refuzate la fiecare trimitere (codul 1).
  QEMU `ghpush`. Plan: `docs/plans/P6-499.md`.
- [x] **P6-498** (nota centrului 16 dec 12:15 + predarea Cyber-GPU, **prioritar**) 1.6 n-a pornit: rezerva de RAM sub 4 GiB era 72 MiB, adunarea 6 × 4
  cere 87 MiB; acum 96 MiB. QEMU `ram-513` (128 GiB, ca workstation-ul) pică pe rezerva veche. Plan: `docs/plans/P6-498.md`.
- [x] **P6-497** (nota centrului 16 dec 11:25) agentul din listă pornește și înaintea unui rând `run kronos` (examenul de 98 de minute rula fără el).
  Examenele mergeau pe un singur nucleu: `cpu porneste` pus în listă înaintea lor le dă pe toate, fără cod nou; aceleași note pe 1 și 2
  nuclee (QEMU `auto-agent`, `kronos-kgr`, `kronos-kgr-1`). Nimic nou pentru placă. Plan: `docs/plans/P6-497.md`.
- [x] **P6-TUF-94 unit** (PREDARE laborator-tuf 16 dec 11:29; PLAN-OS 4.2) editorul pentru cod: culori Python, arborele proiectului, căutare în
  proiect, diferențe. `wip/tuf-editor-cod` `1458ace` fără conflicte; QEMU `editor-cod`, `editor2`. Plan: `docs/plans/P6-TUF-94.md`.
- [x] **P6-496** (C-198 2.6, partea OS; cerut de laborator) telecomanda: `stare` (un rând, și doar cu vedere) și `reporneste` (doar cu
  control și cu placa liberă). QEMU `telecomanda-reporneste` (nou, mașina chiar repornește), `telecomanda`, `telecomanda-fereastra`,
  `telecomanda-releu`. Nimic nou pentru placă. Plan: `docs/plans/P6-496.md`.
- [x] **P6-495** (laborator-tuf, 16 dec 09:51) lista automată cu `telecomanda N` (sau `ramai`) pornea telecomanda înainte ca rețeaua să aibă
  adresă: „retea fara adresa” și OS-ul repornea. Acum așteaptă adresa cel mult 30 s, cu un rând în raport. QEMU `auto-telecomanda` (cu DHCP
  întârziat; pica fără reparație), `auto-telecomanda-fara-cheie`, `auto-ramai`, `auto`. Nimic nou pentru placă. Plan: `docs/plans/P6-495.md`.
- [x] **P6-494** `SYS_FUTEX` (apelul 58; cerut de laborator pentru `std` pasul 4, firele; D-018, PLAN-OS 4.3): așteptare și trezire pe un
  `u32` din memoria programului, cu limită de timp, fără să consume procesor; `cyber_user::futex::{wait, wake}`. QEMU `fire` (4 nuclee, de 8
  ori), `fire-1`, `boot`, `smp-start`, `smp-2`, `log`, `drepturi`. Nimic nou pentru placă. Plan: `docs/plans/P6-494.md`.
- [x] **P6-493** (C-199, a noua PREDARE Navigator, hub `293b2b52c`) `js/` + `pagina/` la zi (scripturi `async`, `popover` / `dialog`,
  erori cu fișier și rând, adresa și istoricul); test262 pe copie 48 954 / 48 974, teste proprii 38 + 38. Nelegate de `web/`.
  Plan: `docs/plans/P6-493.md`.
- [x] **P6-490** (C-199, a opta PREDARE Navigator, hub `6019439d4`) `js/` + `pagina/` la zi (pagina de ~3 ori mai rapidă, arborii din
  umbră scriși în HTML, `document.write`); test262 pe copie 48 954 / 48 974, teste proprii 38 + 28, cele 8 scripturi de viteză
  6 254 → 2 014 ms, măsurate și de noi. Nelegate de `web/`. Plan: `docs/plans/P6-490.md`.
- [x] **P6-489** (C-199, a șaptea PREDARE Navigator, hub `971b3e0b`) `js/` + `pagina/` la zi (`indexedDB`, workeri, elemente proprii,
  memoria eliberată); test262 pe copie 48 954 / 48 974, teste proprii 38 + 24. Nelegate de `web/`. Plan: `docs/plans/P6-489.md`.
- [x] **P6-488** CI roșu pe `main`: (727) `println!` din programe trimitea rândul pe bucăți și alt text intra în mijlocul lui; acum
  un singur apel, verificat în `fire-1` (pică pe codul vechi). (726) testele verzi, Release-ul refuzat de GitHub (403) fiindcă
  `ci.yml` s-a schimbat pe `main` în timpul rulării; jobul spune acum cauza, regula e în `NOTITE-TESTE.md`. Plan: `docs/plans/P6-488.md`.
- [x] **P6-487** (C-199, a șasea PREDARE Navigator, hub `f213ab94`) `js/` la zi + crate-ul nou `pagina/` (`cyber_pagina`: pagina din
  JavaScript), cu pas de CI; test262 pe copie 48 954 / 48 974, teste proprii 38 + 18. Nelegate de `web/`. Plan: `docs/plans/P6-487.md`.
- [x] **P6-486** (PREDARE laborator-tuf 15 dec 23:58) unirea P6-TUF-89 pasul 3 (`std::fs` + `std::path`; PLAN-OS 4.3): `wip/tuf-std`
  `de41c2b` în `main` fără conflicte; QEMU `std-hello`, `fs-seek`, `boot`, `kgb`, `fire` 5 / 5. Nimic nou pentru placă. Plan: `docs/plans/P6-486.md`.
- [x] **P6-485** (bancul TUF) candidatul `2f74203` a dispărut de la Releases la câteva minute după publicare, cu un nume refolosit
  (`cand-708a`): curățarea nu recunoștea cererile noastre cu titlu și număra o ciornă. Reparat, 11 / 11 cazuri. Plan: `docs/plans/P6-485.md`.
- [x] **P6-484** (C-198 3.2, nota centrului 15 dec 20:55) reluarea după pană citea `punct.ck` și pentru probe, care scriu în
  `punct-proba.ck` de la P6-471: proba 3.2 ar fi căzut. Acum citește fișierul rândului tăiat; `auto-reluare` pe un disc ca pe
  workstation pica pe codul vechi. Oprirea de la distanță = C-200 `reporneste`. Plan: `docs/plans/P6-484.md`.
- [x] **P6-483** (C-199, a cincea PREDARE Navigator, hub `6d532877`) `js/` = motorul mai rapid (setul fix 12 740 → 1 492 ms) și cu
  fusurile orare reale; test262 pe copie 48 954 / 48 974, ca în predare. Nelegat de pagini (N3b). Plan: `docs/plans/P6-483.md`.
- [x] **P6-482** (predarea Cyber-GPU C-197, 15 dec 18:14) rev-ul `5cfb7fa`: pregătirea pasului făcea o înmulțire în plus la fiecare
  pas (G1 = NU pe `cand-708c`, 112,1 %); acum costul nu mai crește cu pasul, aceleași numere la bit (verificat și de noi, pe
  1 000 000 de pași). QEMU 5 / 5. Proba = lista 1.6 pe candidatul acesta (`CERERE DE PROBĂ`). Plan: `docs/plans/P6-482.md`.
- [x] **P6-481** (C-198 1.5, nota centrului 15 dec 16:00) proba notelor lui Kronos a căzut pe placă: examenul cerea 32 MiB
  dintr-o bucată (logit-urile unei ferestre întregi), cât tot heap-ul programului `kronos`. Acum câte 16 poziții, iar zonele
  de lucru sunt în afara heap-ului; un model antrenat în OS e numit așa. Scenariul nou `kronos-note-mare` (model cu mărimile
  lui #513, 374 MiB, cele 7 texte) pica pe codul vechi cu același mesaj. Proba = `CERERE DE PROBĂ`. Plan: `docs/plans/P6-481.md`.
- [x] **P6-480** roșu pe bancul TUF pe `main` `c9ccd3a` (`profil`, `prima-pornire`; CI-ul verde): nu alocatorul, ci ceasul
  nucleului, calibrat la pornire dintr-o singură măsurătoare de 10 ms (pe o gazdă ocupată bate de 56 de ori pe secundă în loc
  de 100; pe workstation cu ~3,5 % prea rar). Acum cea mai scurtă din 3–20 de ferestre de 50 ms; nota de pe TUF primește
  motivul real pe primul rând (`MOTIV: …`). Plan: `docs/plans/P6-480.md`.
- [x] **P6-478** (predarea Cyber-GPU C-197, 15 dec 09:30) rev-ul `0fc1265`: 457 → 53 de blocuri peste 4 KiB pe pasul #513, aceiași
  octeți pentru placă (nota lor); `alloc` pune restul blocului înapoi fără să plece de la capătul listei. QEMU `boot`, `gpu`,
  `memorie`, `kronos-gpu-antrenare-513-q8-pmax`. Plan: `docs/plans/P6-478.md`.
- [x] **P6-477** (C-197, nota centrului 15 dec 07:05) alocatorul parcurgea încă 0,5–2 mil. de noduri pe pasul #513: cererile peste
  4 KiB mergeau prin lista ordonată, iar listele pe mărimi se goleau la fiecare creștere a heap-ului. Liste pe mărimi până la
  4 MiB, golite doar când contează. Pe codul real (SIMULARE) 1,96–3,23 mil. → ~2 000 pe pas; QEMU `memorie` și
  `kronos-gpu-antrenare-513-pasi` numără nodurile (pragul 10 000). Proba pe placă = `CERERE DE PROBĂ`. Plan: `docs/plans/P6-477.md`.
- [x] **P6-476** (nota Cyber-GPU `C-197_cand691c_verdict.md`, punctul 3) raportul spune ce driver Cyber-GPU a rulat:
  `CYBER_GPU_REV` scos la construire din `kernel/Cargo.toml` (`kernel/build.rs`; rămăsese la `408c69c`, rula `31c1349`);
  testele iau același rev (`{CYBER_GPU_REV}`). QEMU `boot` + 7 scenarii `gpu*`. Nimic nou pentru placă. Plan: `docs/plans/P6-476.md`.
- [x] **P6-474 CI roșu pe `main` (`a2cb3b9`)**: `kronos-gpu-antrenare-513-buget` număra și rândul modelului de la capăt
  (P6-471) printre punctele de control („punctele acestei porniri 2” în loc de 1); acum numără doar punctele, QEMU trecut. Plan: `docs/plans/P6-474.md`.
- [x] **C-201 = revizia de seară** (punctele OS gata; preluat 14 dec 20:40, sesiunea OS; punctele 1 și 2 sunt ale OS-ului).
  - [x] **P6-471** p.1 punctul de control nu mai e un singur loc: (a) o rulare nu scrie peste punctul altei rulări decât
    cu modelul lui scos (`model_513_pas_<pas>*.kgr` cu `sursa` lui) sau cu acordul listei `antrenare punct-nou` (o dată,
    pentru exact acel punct), altfel REFUZAT înainte de primul pas; (b) probele (≤ 26 000 de pași) scriu în
    `punct-proba.ck`; (c) capătul oricărei rulări care contează (terminată / buget / urgență / `ore-max`) scrie singur
    `model_513_pas_<N>.kgr`, fără să scrie peste modelul altei rulări (`-2`, `-3` …). QEMU `antrenare-513-punct-pazit`
    (nou), `kronos-gpu-antrenare-513-punct`. Plan: `docs/plans/P6-471.md`.
  - [x] **P6-472** p.2 răspuns punct cu punct: (a) excepțiile procesorului în listă repornesc (nu mai „SISTEM OPRIT”),
    QEMU `auto-exceptie`; (c) fereastra limitelor luată la pornire; (d) runde de hub ratate la rând = rând `pe parcurs`;
    (b) paznicul pe nucleu cere cheia lui Adrian. Plan: `docs/plans/P6-472.md`.
  - [x] **P6-473** p.2 b, restul: rândul paznicului pe nucleu `pe parcurs` (ARMAT + hrănit de K ori / NEHRANIT / NEARMAT)
    la fiecare punct de control al unei rulări lungi; QEMU `paznic-nucleu`, `antrenare-model-513`. Armarea fără cheia lui
    Adrian = prag de siguranță = aștept „da”. Plan: `docs/plans/P6-473.md`.
- [x] **C-200 = oprirea de urgență prin hub** (preluat 14 dec 08:37, sesiunea OS; prioritate: înaintea oricărei alte nopți în OS).
  - [x] **P6-463** nivelurile 1–3: firul nucleului citește `live/urgenta.md` din hub la ~2 min de la fiecare pornire, înaintea
    listei; `opreste` = antrenarea #513 se oprește la locul bugetului (pasul în lucru, punctul de control, reluabilă), lista
    se închide, `gata`, repornire; `opreste-acum` = fără punct nou, calea Esc ≤ 20 s, discurile golite, repornire;
    `reporneste` = 0xCF9 întâi, `gata` la pornirea următoare; niciodată stingere; număr o singură dată (jurnalul
    `hub/urgenta.txt`), text străin `refuzat`, fără token / rețea = mesaj la pornire; în mașini virtuale doar cu
    `hub/urgenta-si-in-vm`. QEMU `urgenta`, `boot`, `auto`, `auto-reluare`, `auto-ramai`, `ghpush`. Proba scurtă pe placă
    (10 min, nivelul 1) = `CERERE DE PROBĂ` în hub. Plan: `docs/plans/P6-463.md`.
  - [x] **P6-464** limitele automate: `ore-max N` (1–168 h) în `auto/teste.txt`, obligatoriu lângă un rând #513 de peste
    4 000 de pași (altfel rândul e refuzat); la depășire nivelul 1 singur; pașii pe oră sub jumătate din prima oră timp de
    60 min → nivelul 1 + motivul; rândul „oprire de urgenta: … · ore-max: N” pe ecran și în raport. Merge și fără hub.
    QEMU `auto-urgenta`, `auto`, `auto-reluare`, `auto-ramai`, `auto-placa`, `auto-intrerupt`, `auto-telecomanda`,
    `urgenta`, `boot`. Plan: `docs/plans/P6-464.md`.
- [x] **C-199 = P6-479** a patra PREDARE Navigator (preluat 15 dec 12:40, sesiunea OS; hub `271017eb`): `js/` înlocuit la
  octet cu noua copie (`Temporal`, `normalize`, `Atomics.wait`). test262 pe copie 48 941 / 48 974 = 99,9 %, ca în predare;
  testul de viteză de 3,8 ori mai rapid decât copia veche (4 151 → 1 091 ms, media a 3 rulări). Nimic nou pentru placă. Plan: `docs/plans/P6-479.md`.
- [x] **C-199 = P6-467** a treia PREDARE Navigator (preluat 14 dec 14:40, sesiunea OS; hub `08268f4e`, J5, test262
  90,1 %): `js/` înlocuit la octet cu noua copie (`README.md` păstrat), aceleași comenzi de CI, aceeași bară. Nimic nou
  pentru placă; test262 pe copie 44 137 / 48 974 = 90,1 %, ca în predare. Plan: `docs/plans/P6-467.md`.
- [x] **C-199 = P6-466** PREDAREA Navigator (preluat 14 dec 12:40, sesiunea OS; a doua predare, hub `b1fbd7ee`, J4,
  test262 84,4 %): motorul JavaScript `cyber_js` copiat la octet în `js/` (crate separat lângă `web/`, + `README.md`),
  pasul de CI (testele proprii + construirea pentru `x86_64-unknown-none`), cifra test262 legată în
  `tools/navigator-progres.py` (al doilea argument = copia test262 `e4a5a93b`). Încă nelegat de `web/` (N3b = nota
  centrului). Nimic nou pentru placă. Plan: `docs/plans/P6-466.md`.
- [~] **C-198 = drumul din `PLAN-OS.md`** (preluat 13 dec 10:36, sesiunea OS), pașii OS în ordinea „Pe sesiuni”:
  1.4 → 1.5 → 1.9 → 2.2 → 2.3 → 2.4 → 2.5 → 2.7 → 3.1 → 3.2 → 3.3 → 3.5 → 3.6 → 3.7 → 4.1 → 4.4 → 4.5 → 4.6 → 5.4 (sistem) → 5.7.
  - [x] **1.4 = P6-447** (`0253da9`) lot 6 × adunare 4 (lot 12 nu încape, lipsesc ~665 MiB): `--adunare-loturi-4` = 4 loturi diferite pe pas
    (24 de ferestre, ca Kronos lot 12 × 2), lanțurile A0 … A2 + G într-o trimitere (Cyber-GPU `Accum::micro_mixed`);
    `ferestre.bin` lot 12 × 2 primit și ca 4 × 6. QEMU `kronos-gpu-antrenare-513-q8-adunare-4`, `ghpush`. Proba (200 de pași)
    = `CERERE DE PROBĂ` în hub. Plan: `docs/plans/P6-447.md`.
  - [x] **1.5 = P6-450** (partea OS) toate notele lui Kronos în OS: `run kronos --model <m.kgr> --note-kronos /usb/antrenare`
    = româna (3 texte), `examen_bpb` (primele 100 000 de caractere, netăiate), martorii cod / numere / fabule (tăiați ca
    româna), rândul `NOTE KRONOS: …` + suma fiecărei bucăți; textul `numere` generat cu codul Kronos (= suma S155).
    QEMU `kronos-kgr`, `kronos-kgr-1`. Prima probă (15 dec) a căzut din memorie → P6-481; textele sunt pe stick, rămâne proba nouă. Plan: `docs/plans/P6-450.md`.
  - [ ] **1.9 = P6-519** partea „pe bucăți” în OS — **LIBER** din 17 dec 06:37 (1.6 TRECE la română); rândul din capul Cozii.
  - [x] **2.2 = P6-455** partea OS a planului telecomenzii, D1 = A1 (Adrian, 13 dec): OS-ul sună el spre releul TUF
    (DNS → TCP 443 → TLS 1.3 cu clientul nostru `tls/`, adus în nucleu → `GET /os` + `Upgrade` → `ASTEPT` / `ping` / `PERECHE`
    → sesiunea CYBER-ECRAN de azi), o singură cheie de la un capăt la altul (`telecomanda.cheie`; releul nu o are),
    `telecomanda.releu` pe stick (adresa nu intră în repo / hub / jurnal), rândurile de jurnal. Copia: hub
    `integrare/cyber-universe/C-198_2.2_telecomanda_os.md`. Plan: `docs/plans/P6-455.md`.
  - [x] **2.3 a = P6-456** TLS 1.3 în nucleu: `net/tls_link.rs` (`with_tls`: DNS → TCP → clientul nostru `tls/`, rădăcinile
    din `/etc/certs`, ora UTC și cu ceasul plăcii pe ora locală). QEMU `https-nucleu` (pagina întreagă, nume greșit refuzat),
    `https`, `ceas`, `blocare`, `boot`, `telecomanda`. Nimic nou pentru placă. Plan: `docs/plans/P6-456.md`.
  - [x] **2.3 b = P6-457** sesiunea telecomenzii peste orice „țeavă” (`telecomanda::Pipe`; azi `TcpPipe`, la 2.3 c legătura
    TLS spre releu): pauza după chei greșite, strângerea de mână și sesiunea sunt aceleași, octet cu octet. QEMU `telecomanda`,
    `telecomanda-fereastra`. Nimic nou pentru placă. Plan: `docs/plans/P6-457.md`.
  - [x] **2.3 c = P6-491** clientul releului: `telecomanda releu porneste | opreste | stare`; OS-ul sună releul de pe TUF prin TLS
    (`GET /os`, `ASTEPT` / `ping` / `PERECHE`), ține prin el sesiunea CYBER-ECRAN de azi și se reface singur (5 s … 5 min); o singură
    sesiune odată pe ambele drumuri. QEMU `telecomanda-releu` (nou) și 8 scenarii vecine; o dată și cu releul adevărat al
    laboratorului, local (TCP și WebSocket). Plan: `docs/plans/P6-491.md`.
  - [x] **2.3 d = P6-492** cu `telecomanda.releu` pe stick, releul pornește singur la pornirea OS-ului, după lista automată; fără fișier,
    nimic. QEMU `telecomanda-releu`, `telecomanda`, `boot`. Plan: `docs/plans/P6-492.md`.
  - [ ] **2.3, proba reală** — așteaptă: Funnel + releul ca serviciu pe TUF (laboratorul), fișierul `telecomanda.releu` pe stick, un
    candidat (doar după probele A–D; nota centrului: fără `[candidat]` acum). De pe telefon: și pagina 2.6 (laboratorul).
  - [x] **2.4 = P6-458** (PREDARE Cyber-GPU `5f467b9`, copia în hub `integrare/cyber-gpu/C-198/`) ecranul viu cât antrenează
    placa: scrierile ecranului în rafale ≤ 64 KiB cu pauză și desktopul ≤ 10 cadre/s cât e pornit ritmul; `opreste-antrenarea`
    din telecomandă = calea Esc (doar cât rulează placa); garda „placa ocupată” pentru orice rând (și lista automată);
    sarcina ecranului `gfx::ecran_sarcina` (tot ecranul 10/s prin codorul telecomenzii, fără rețea); `--ecran-ab` = 8 blocuri
    A / B cu firul pașilor legat de un nucleu rezervat, un rând pe bloc. QEMU `ecran-antrenare`, `kronos-gpu-antrenare-513-ecran-ab`,
    `telecomanda`, `gpu`, `ghpush`, `boot`. Proba = `CERERE DE PROBĂ` în hub. Plan: `docs/plans/P6-458.md`.
  - [x] **2.5 = P6-451** parola unică de control într-o fereastră a desktopului care nu se ascunde: fereastra parolei e
    „deasupra” (mereu peste celelalte, nu ia tastele și clicurile aplicației din față, fără buton de închidere, nu intră în
    capturi), cu secundele rămase; se închide când parola nu mai e vie. QEMU `telecomanda-fereastra` (fără rețea),
    `telecomanda`, `appwindow`, `captura`, `blocare`. Plan: `docs/plans/P6-451.md`.
  - [~] **3.1** coada din hub (P6-351): pașii 1–6 erau în `main`. **P6-453** (13 dec): un rând al cozii poate fi și un rând
    al listei automate (aceeași listă albă; fără `paznic proba*` și cuvintele listei), rulat ca în listă, `GATA` în starea
    cozii. QEMU `boot`, `ghpush`, `auto`. Rămâne „o zi pe workstation” (centrul: `placa/coada-os.md` + comutatorul
    `/usb/hub/coada-pornita`, Adrian). Plan: `docs/plans/P6-453.md`.
  - [x] **3.2 = P6-459** (`72f3a56` [candidat]) lista automată: `ramai` = după listă OS-ul rămâne pornit (fără
    repornire); `reia N` = o listă tăiată (pană, repornire) în rândul #513 cu puncte continuă de la acel rând, dacă
    punctul de pe disc e neterminat (altfel INTRERUPT, ca înainte); `antrenare roteste [--pastreaza K]` = modelele vechi de
    lângă punct, șterse doar cu cheia lui Adrian `hub/permite-rotire` (aștept „da”). QEMU `auto-reluare` (pana simulată),
    `auto-ramai`, `auto`, `auto-intrerupt`, `auto-telecomanda`, `boot`. Proba pe placă (o oprire în mijlocul rândului) =
    `CERERE DE PROBĂ` în hub. Plan: `docs/plans/P6-459.md`.
  - [x] **2.7 a = P6-460** fișiere prin telecomandă în ambele sensuri (`primeste` / `bucata` → `primite/` pe stick, SHA-256
    verificat; `trimite` doar din `primite/`, `auto/`, `raport/`, niciodată o cheie; cel mult 32 MiB) + ~14 cadre pe
    secundă (10 în antrenare, regula 2.4). QEMU `telecomanda`, `telecomanda-fereastra`, `ecran-antrenare`. Nimic nou pentru
    placă. Plan: `docs/plans/P6-460.md`.
  - [x] **3.3 = P6-461** „pleacă în Windows o dată și întoarce-te” (P6-349 pasul 7): rândul de coadă
    `- Q-<nr> · windows · <minute>` (10–960) → OS-ul (doar cu cheia `hub/permite-windows-o-data` și placa liberă) scrie
    `PORNIT · PLEC IN WINDOWS …` în hub, pune `boot/windows-o-data.txt`, face „Windows” implicit în `limine.conf`
    (`efi_boot_entry` = `BootNext`, o dată) și repornește; întoarcerea = `bucla-automata.ps1 inapoi` (sarcina programată la
    10 min, nu repornește cât rulează Kronos) → `GATA · intors din Windows`; fără script, OS-ul pune singur Cyber Universe
    implicit (`ESUAT`). QEMU `revenire`, `boot`, `ghpush`. Proba pe workstation = „da” al lui Adrian (cheia + sarcina
    programată). Plan: `docs/plans/P6-461.md`.
  - [x] **2.7 b = P6-462** textul copiat din OS spre telefon: memoria de copiere a sistemului (`ui/clip.rs`, UTF-8, ≤ 64 KiB,
    doar în RAM; apelul `SYS_CLIP`), editorul Ctrl+C (rândul) / Ctrl+V, telecomanda doar cu control: `copiaza` → `CLP `
    + textul, `lipeste <base64>` → în memorie. QEMU `boot`, `telecomanda-fereastra`, `telecomanda`, `editor2`. Nimic nou
    pentru placă. Plan: `docs/plans/P6-462.md`.
  - [x] **4.1 = P6-468** Git cu rețea în OS (pașii 4–5 din P6-TUF-62): `git clone <https://…> [dosar]`, `fetch`, `pull`
    (doar fast-forward; refuz la ramuri despărțite sau schimbări nesalvate), `push [ramura] --da` (doar `os/*` din
    `/usb/config/git.conf`, doar depozitele lui Adrian, niciodată `main`, fără force; jurnalul `.git/push-jurnal.txt`),
    `ramura-noua`; protocolul smart HTTP v0 peste HTTPS-ul nostru, pachetul primit verificat + `.idx` v2 scris; tokenul
    fin `/usb/git.token` din seif. QEMU `git-retea` (față de `git http-backend`, verificat apoi cu `git fsck`), `git`,
    `boot`; nativ `tools/git-retea-nativ.sh`. Nimic nou pentru placă. Plan: `docs/plans/P6-468.md`.
  - [x] **4.4 = P6-469** Claude în OS ca agent de lucru: unealta `git` în fereastra Claude (status / diff / log / show /
    ramuri pe loc; adauga, commit, ramura-noua, fetch, pull, clone, push doar după „Da”; la push fereastra arată ce ar
    trimite git; `--da` / `--force` / `push main` refuzate fără întrebare) + costul conversației în bara de jos și pe
    serial (`pret_intrare` / `pret_iesire` în `/etc/claude.conf`). QEMU `claude-git` (sarcina mică cap-coadă față de
    serverul Git de test, verificată cu git), `claude-tools`, `claude-app`, `agent`, `git-retea`. Plan: `docs/plans/P6-469.md`.
  - [x] **4.6 = P6-475** hub-ul din OS: `hub stari` (starea fiecărui proiect pe un ecran: „Actualizat” + primele rânduri
    din „Acum”), `hub acum` (`ACUM.md`), `hub decizii` = „În vigoare acum” + ultimele decizii noi, `hub nota <text>` = un
    fișier nou în hub `integrare/cyber-universe/note-os/AAAA-LL-ZZ_HHMMSS.md` (niciodată peste altă notă; refuzat fără
    text / token / în modul musafir), `hub note` = ultimele note. QEMU `ghpush` (+ `agent`, `urgenta` pe același server
    de test). Nimic nou pentru placă. „Gata când” = folosit de Adrian. Plan: `docs/plans/P6-475.md`.

- [x] **C191-1** Curățenia de după ședință (PLAN §6): arhiva întreagă, `STATE.md` ≤ 150, `docs/jurnal/`, `TASKS.md` nou,
  `CLAUDE.md` / `SCHEDULE.md` la zi, `docs/RAMURI.md`, starea din hub ≤ 40. Gata 8 dec (aștept `verificat`).
- [x] **C191-2 = P6-409** `--pasi-513 N` (10–2 000 de pași #513; pașii 1–10 = S141, seria + rezumatul, regula LL socotită
  la rândul F7 după martorul din aceeași pornire) + rândurile probei lungi și lot 12 [SG-1]. Gata 8 dec; proba pe placă =
  `CERERE DE PROBĂ` în hub. Rândurile `pas-lung <k>: pierderea <x> norma <y>` = formatul notei Cyber-GPU C-192_F7_pachet. Plan: `docs/plans/P6-409.md`.
- [x] **C191-2b = P6-410** Proba de cauză F7 (SG-1 a, nota Cyber-GPU `C-192_F7_pachet.md`, `ab1478c`): `--norme-grupuri`
  (ultimul cuvânt, după `--pasi-513 N`) — la pașii 1–10 gradientul adus în RAM și normele pe cele 75 de grupuri
  (`f7_long::grad_groups`), rândul `norme-grupuri pas <k>: …`, verificat față de `res[0]`; la rândul F7 după martor, citirea
  cauzei (`judge_cause`, informativ). Dependența cyber-gpu adusă la `ab1478c`. Gata 8 dec; proba = `CERERE DE PROBĂ` în hub.
  Partea opțională „subnormale pas 4” nu e făcută. Plan: `docs/plans/P6-410.md`.
- [x] **C-195 = P6-411** Paznicul după înghețarea din 8 dec: `paznic` arată SMI_EN / GBL_SMI_LOCK / TCO1_CNT; proba
  (și armarea) opresc TCO_EN cât merge ceasul și refuză dacă e blocat (TCO_LOCK); `paznic proba` în lista automată;
  `permite-disc` redenumit `permite-disc-folosit-<data>` după GATA; `ceas placa local` (ceasul plăcii pe ora locală).
  Gata 8 dec, QEMU. Pe placă doar prin probă pornită de centru. Plan: `docs/plans/P6-411.md`.
- [x] **C191-3 = P6-412** Banda rapidă [SG-3]: `cand-NNNx` primit și de canalul live (`actualizeaza cand-…`; `ciclu-test`,
  coada și `/bin/actualizeaza` îl primeau din P6-351); `candidat.sh --publica` păstrează ultimii 3 + cei din
  `RELEASES_PASTRATE.md` + cei cu `CERERE DE PROBĂ` deschisă în hub (`tools/candidati-de-sters.py`, nu șterge nimic dacă
  hub-ul nu se citește); rândul scurt `test-placa --baza …` = cele 31 de opțiuni ale martorului, același text I9.
  Gata 8 dec, QEMU `ghpush` / `boot` / `auto`. Plan: `docs/plans/P6-412.md`.
- [x] **C191-4 = P6-413** Defectul E10: cele 3 eșecuri copiate întreg (os-553, os-595, os-596) sunt identice cuvânt cu cuvânt
  (LOGINIT 0x119, un cuvânt 0xbadfffff); `i7-citit` îl recunoaște (`E10 recunoscut`), iar ciclul rulează rândul **o singură dată**
  din nou (FLR + lanțul, ca rândul următor). Gata 8 dec, QEMU `gpu-tur` / `auto-placa` / `ghpush` / `auto` / `boot`.
  Pe placă: Release-ul următor; limita SG-2 o ridică centrul după prima reîncercare reușită. Plan: `docs/plans/P6-413.md`.
- [x] **C191-5 = P6-414** CI în trepte [SG-2, SG-3]: push = verificare fără `tests/istoric.txt` și fără Release; Release
  `os-NNN` doar pe noapte (02:41, dacă e cod nou) sau la cerere; istoricul (7 scenarii vechi, ~183 min) săptămânal; jobul
  `hotarare` + `tools/shard.py --treapta / --matrice / --verifica`, `tools/test.sh --treapta`; D-017 înlocuiește D-013.
  Gata 9 dec (gazdă + QEMU `boot`); prima rulare de noapte o arată pe GitHub. Plan: `docs/plans/P6-414.md`.
- [x] **P6-415** CI roșu (a): CI 639 `prima-pornire` pica la cursa dintre desktop și fereastra lui (desktop-ul își scrie
  acum rândul înainte s-o pornească); CI 638 Release refuzat 403 (tokenul rulării de push; push-ul nu mai face Release,
  D-017). Gata 9 dec (scenariul de 3 ori + `desktop`). Plan: `docs/plans/P6-415.md`.
- [x] **P6-430** CI roșu (a): CI 656 (programată, `d13ee1f`) — `calculator` „ecran uniform” doar pe GitHub (local 3 / 3):
  testul citea captura QEMU înainte să fie scrisă întreagă; acum o așteaptă întreagă (≤ 10 s) și spune clar dacă e tăiată.
  Gata 10 dec, QEMU 5 / 5 cu captură. Plan: `docs/plans/P6-430.md`.
- [x] **P6-437** CI roșu (a): CI 666 (`7b5fb2f`, P6-435 b) — `ghpush`: motivul refuzului pentru `--start-pachet` așezat
  înaintea lui `--rata-kronos` numea `--pasi-513`; acum un cuvânt de sfârșit găsit mai devreme e numit primul. Gata 11 dec,
  QEMU `ghpush` + `auto`. Plan: `docs/plans/P6-437.md`.
- [x] **P6-434** CI roșu (a): CI 662 (`23b2014`, P6-432 b) — `kronos-kgr` și `kronos-kgr-1` picau pentru că textele
  așteptate ale examenului pe grup erau în altă ordine decât pe serial (testul le caută în ordine); ordinea corectată, codul
  neschimbat. Gata 11 dec, QEMU 2 / 2. Plan: `docs/plans/P6-434.md`.
- [x] **C191-6 = P6-424** Unirea N2 (`wip/tuf-navigator-n2`, vârful `03bf0b4c`, PREDAREA laboratorului 9 dec 19:40) în `main`,
  fără conflicte, după CI 649; QEMU local 9 / 9 (`web`, `navigator*`, `net`, `layout-boot-usb`, `boot`, `antrenare-copiaza-date`). Plan: `docs/plans/P6-424.md`.
- [~] **C191-7** Antrenarea lungă pe date reale de pe disc (O1 pasul 2), apoi P1 pe placă — „da” al lui Adrian 9 dec 19:04
  (prima prioritate): trepte 5 min → 30 min → 2 h → o noapte, fiecare cu `CERERE DE PROBĂ`; următoarea doar după una curată.
  - [x] **P6-423** treapta 1 (~5 min): `antrenare copiaza-date` (datele lui Kronos de pe stick pe `CYBERDATE`, verificate
    ca la Kronos, sigur la orice tăietură; în lista automată) + `--pasi-513` până la 4 000. Gata 9 dec, QEMU; proba = `CERERE DE PROBĂ`. Plan: `docs/plans/P6-423.md`.
  - [x] **P6-425** treapta 2 (~30 min) în cod: `--pasi-513` până la 26 000; ceasul de siguranță al listei (20 min pe test)
    împins după fiecare pas și la citirea loturilor; viteza ținută (`--viteza-513` cu `--pasi-513`: cererea după pasul 1, apoi
    la 480 s); cheia „viteză maximă continuă” găsită și în forma din „În vigoare acum” (era pierdută la curățenia din 8 dec);
    `pas-lung` din 10 în 10 peste 4 000. Gata 10 dec, QEMU; proba doar după o treaptă 1 curată. Plan: `docs/plans/P6-425.md`.
  - [x] **P6-426** treapta 3 (~2 h) în cod: `--punct-513 M` după `--pasi-513 N` = la fiecare M pași (și după ultimul)
    greutățile + m + v din VRAM scrise pe `/disk/antrenare/punct-513/punct.ck` (golirea sigură, recitit); o rulare a
    aceluiași rând care găsește un punct neterminat îl reia (aceleași numere ca fără pană); `--pasi-513` până la 100 000,
    peste 26 000 doar cu `--punct-513`. Gata 10 dec, QEMU; proba doar după o treaptă 2 curată. Plan: `docs/plans/P6-426.md`.
  - [x] **P6-427** treapta 4 (o noapte) în cod: loturile trase pe rând de pe disc, câte unul înaintea fiecărui pas (în RAM
    doar pozițiile, ~29 MB la 600 000 de pași; o reluare citește doar de la pasul ei); lansările pe pas numărate din primul
    lot și verificate la fiecare pas; `--pasi-513` până la 600 000 (tot cu `--punct-513`); raportul unei nopți subțiat
    (și tabloul „sub sarcină” scrie rândul doar la pașii arătați). Gata 10 dec, QEMU; proba doar după o treaptă 3 curată.
    Plan: `docs/plans/P6-427.md`.
  - [x] **P6-428** Release la cerere (nota centrului 10 dec 07:15): CI 654 din `main` (`03c5c41` = codul `5202c53`) VERDE
    43 / 43 → **`os-654`** cu treptele 1–4 + N2; anunțat `GATA DE TEST` în hub cu rândurile treptei 1; trecut în
    `RELEASES_PASTRATE.md`. Plan: `docs/plans/P6-428.md`.
  - [x] **P6-431** (C-197, nota centrului 10 dec 19:40, după treapta 1 pe `os-654`): (a) verdictul rulării lungi ajunge
    întreg în raport — răspunsul nucleului către `kronos` și copia raportului păstrează acum și sfârșitul (până acum îl
    tăiau la 1 MiB); verdictul are coada `rularea lunga: N / N pasi, toate … numere: DA`; (b) rândul `pierderea medie pe
    ferestre de 100 / 500 pasi`; (c) `procesorul in pasul N` doar la pașii 1–10, din 100 în 100 și ultimul. Pasul 1 =
    1,0191 e corect (drumul pe 8 biți, ca `os-630`); 1,010662 = S141 F32, greșit în anunțul nostru. Gata 10 dec, QEMU. Plan: `docs/plans/P6-431.md`.
  - [~] **P6-432** (C-197 b, partea a doua) evaluarea pe setul de validare la sfârșitul rulării lungi — alegerea centrului
    (10 dec 22:10): pe procesor (B); setul = româna lui Kronos (2). **P6-432 a gata (11 dec):** nucleul e fără registre
    vectoriale (ore pe lot), dar programul `kronos` are deja examenul pe procesor cu tokenizerul #513 → comanda nouă
    `antrenare model-513` scrie modelul ultimului punct de control ca KGR1 F32 (`run kronos --model … --examen …`;
    `--referinta` + `kronos --verifica` dovedesc exportul), QEMU `antrenare-model-513`. **P6-432 b:** cele trei texte de
    validare ale lui Kronos pe stick (de la centru / Kronos) + `--examen` pe mai multe fișiere. **P6-432 b, partea OS, gata
    (11 dec):** `--examen` repetat = un rând pe text (cu mărimea și SHA-256 al fișierului) + `EXAMEN: bpb X pe grupul de N
    texte` = suma biților ÷ suma octeților, ca `bpb_romana_curat` la Kronos; un text lipsă refuză grupul; fișierele mari
    citite în bucăți (doar începutul în memorie); tăierea = `inceput_de_text` al lui Kronos (verificat în Python), QEMU
    `kronos-kgr`, `kronos-kgr-1`. Rămân doar textele pe stick (Kronos) și proba. Plan: `docs/plans/P6-432.md`.
  - [~] **P6-435** (C-197, nota centrului 11 dec 08:20: treapta 3 cu rețeta reală a lui Kronos). Aflat: rularea de pe
    placă diferă de `S171_A_t152` în cinci lucruri (rata, startul = #513 deja antrenat, ferestrele, lotul 12 × 2, faza pe
    bucăți), deci doar rata NU o face comparabilă cu K1. **a gata (11 dec):** `--rata-kronos` = rata după ceasul
    `reteta.json` de pe `CYBERDATE` (încălzire, vârf, răcire; secundele în punctul de control; S141 judecă doar pasul 1),
    QEMU `kronos-gpu-antrenare-513-rata`. **b gata (11 dec, C-197 nota 10:55 (B)):** `--start-pachet` = rularea lungă
    pornește din `start_f32.kgr` al pachetului de pe `CYBERDATE` (SHA-256 = `SHA256SUMS`, forma = #513 și a rețetei;
    S141 / Q3 nu se aplică, pasul 1 judecat prin pierderea la pornire față de ln V), QEMU `kronos-gpu-antrenare-513-start`.
    **d gata (11 dec):** `--adunare-loturi` (ultimul cuvânt, doar cu `--pas-q8-adunare-2`, pe o rulare lungă) = cele două
    micro-loturi ale adunării sunt **loturi diferite**, trase unul după altul (lot 12 → 24 de ferestre pe pasul
    optimizatorului, ca Kronos `--lot 12 --adunare 2`); micro-lotul 0 pe zona lui de lot (după `acc`, una pe loc), pierderile
    lui aduse înapoi printr-o copie proprie; S141 / Q3 nu judecă; oracolul procesorului pe lotul dublu, QEMU
    `kronos-gpu-antrenare-513-q8-adunare-loturi`. Reparat tot acum: paginile de înregistrări ale adunării cu două locuri.
    **c gata (12 dec):** `--ferestre-pachet` (ultimul cuvânt, pe o rulare lungă, fără `--date-reale`) = loturile din
    `ferestre.bin` al pachetului, în ordinea buclei din Windows (sumă = `SHA256SUMS`, antetul = rețeta și rularea, K = 1,
    datele = W2 după `index.json` `792e69dd…be29`, răspunsul Kronos 11 dec 17:15), QEMU `kronos-gpu-antrenare-513-ferestre`.
    **f gata (12 dec):** oprirea la buget = cu `--rata-kronos`, rularea se oprește ca Kronos (înaintea unui pas, când
    ceasul ≥ bugetul rețetei; `N` din `--pasi-513 N` = cel mult); punctul final după pasul la care s-a oprit, notat
    `oprit = buget` (același rând pornit din nou o ia de la pasul 1); verdictul `B / B pasi (oprita la buget …)`, QEMU
    `kronos-gpu-antrenare-513-buget`. **g gata (12 dec):** punctele de control și cu adunarea (`--pas-q8-adunare-2`,
    `--adunare-loturi`): `acc` e rescris întreg de fiecare pas, deci starea rămâne w, m, v; semnătura punctului `; adunare 2`;
    QEMU `kronos-gpu-antrenare-513-q8-adunare-punct` (tăiată după pasul 2, reluată de la 1 = rularea fără pană, bit cu bit).
    **h gata (12 dec):** timpul punctelor scos din ceasul lui `--rata-kronos` (bucla Kronos nu salvează în buget);
    testul lung al lui g mutat în `tests/lungi.txt` (`tools/test.sh --lungi`; ~5 h pe GitHub > 100 min pe parte), iar în
    CI `-q8-adunare-loturi` scrie punctul după pasul 2; QEMU `-buget` (rândul ceasului). e nu mai trebuie (referința C = S181, fără bucăți). Din P6-435 nu mai rămâne cod: rândul K1 așteaptă pachetul S181 pe
    `CYBERDATE` („da”-ul lui Adrian) și proba de memorie la lot 12. Plan: `docs/plans/P6-435.md`.
  - (vechi) ferestre 128 / 256 / 512 dacă L3 intră în rețetă.
- [x] **C-197 nota 14 dec 18:25 = P6-470** (14 dec 18:40) (1) `lista libera` +74 % pe 20 000 de pași = rândurile care
  rămân tăiau găuri în lista unică a alocatorului → liste pe mărimi pentru blocurile mici (QEMU `memorie`: martorul
  1 542 → 5 207 noduri pe pas, cu reparația 19 → 19); (2) prima pornire fără raport = marcajul `in-lucru.txt` rămas după
  resetul de mână al nopții, aplicat listei noi → marcajul poartă sha-ul listei (QEMU `auto-lista-noua`,
  `auto-intrerupt-sha`). Plan: `docs/plans/P6-470.md`.
- [x] **C-197 nota 14 dec 07:40 + PREDARE Cyber-GPU `31c1349` = P6-465** (14 dec 10:40) Scurgerea din bucla #513: rev-ul
  `cyber-gpu` `e967e32` → `31c1349` (profilul pasului fără bloc pe pas) + seriile noastre pe pas rezervate înaintea pașilor
  + rândul `pe parcurs` cu nodurile listei libere pe pas; QEMU `memorie`: 50 000 de pași cu heap-ul +0 KiB (martorul fără
  limită +31 MiB). Plan: `docs/plans/P6-465.md`.
- [x] **C-197 nota 11 dec 15:30 = P6-438** (preluat 11 dec 17:35) Treapta 3A pe `os-658` oprită de ceasul termic (0x24 la
  60 °C) + punctul de control ~98 s / 1,1 GB. (1) 0x20: Cyber-GPU (`e967e32`): NU e dovedit fals (0x20 ține și memoria
  GDDR6X sub maxim, nevăzută în tablou) → regula lor `observe_c197` legată, **oprită implicit**: doar cu cheia nouă a lui
  Adrian `/usb/hub/permite-0x20-notat` (aștept „da”); fără cheie nimic schimbat. (2) punctul de control: AHCI 128 KiB pe
  comandă (32 de cadre DMA), FAT32 clusterele luate dintr-odată, fără zerourile scrise înainte, sectoarele vecine într-o
  scriere, bucăți de 16 MiB. Gata 11 dec, QEMU (fsck.fat curat). Plan: `docs/plans/P6-438.md`.
- [x] **C-197 nota 11 dec 16:30 = P6-439** (preluat 11 dec 17:35) Paznicul pe nucleu în rulările lungi: era deja armat de
  fiecare test din listă când cheia există (P6-429; raportul 18:03); golul reparat: pașii unei rulări lungi țin firul de
  hrănire „viu” (altfel 30 min fără rânduri = repornire în plină antrenare). INTRERUPT merge deja. Gata 11 dec, QEMU.
  Plan: `docs/plans/P6-439.md`.
- [x] **C-197 nota 13 dec 08:25 (b) = P6-445** (preluat 13 dec 08:38, gata 09:20) `antrenare copiaza-pachet`: pachetul
  Kronos de pe stick (`/usb/antrenare/pachet`) pe `/disk/antrenare/pachet`, prin `SHA256SUMS` (fiecare fișier prin `.tmp`
  cu SHA-256 verificat, `SHA256SUMS` scris ultimul, apoi verificarea întreagă a lui `antrenare pachet`); în lista
  automată. QEMU `antrenare-copiaza-pachet`, `antrenare-pachet`, `auto`. Plan: `docs/plans/P6-445.md`.
- [x] **CI 688 roșu = P6-449** (13 dec 14:35, gata 15:20) `-513-q8-wqa` oprit la 3600 s pe o mașină GitHub lentă (calculul se
  terminase) → limita 7200 s la cele 10 scenarii `-513-q8-*` rămase la 3600 s; Release la cerere nou. Plan: `docs/plans/P6-449.md`.
- [x] **CI 683 roșu = P6-448** (13 dec 12:50) `wifi-pornire` = cursă în autotestul paznicului (ora rândului citită după
  ceas; reparat + `fetch_max` în jurnal), `-513-q8-fa-adunare` oprit la 5400 s pe mașinile lente (limita 7200 s, ca frații).
  Release la cerere nou în locul lui CI 683. Plan: `docs/plans/P6-448.md`.
- [x] **CI 681 roșu = P6-446** (13 dec 09:15) `-513-punct` oprit la 4200 s, partea 2 tăiată la 100 min: mașinile GitHub
  de 1,3–2,3 ori mai lente pe scenariile #513 (și pe cele neatinse de P6-444) → limitele 6600 s și 150 min / parte;
  Release la cerere CI 683 pentru noaptea repetată. Plan: `docs/plans/P6-446.md`.
- [x] **C-197 nota 13 dec 04:15 = P6-444** (preluat 13 dec 04:37, gata 06:00) Treapta 4 (prima noapte, `os-673`) s-a oprit fără raport
  la capătul celor 400 000 de pași. Cauza: 2 texte mici în heap pe pas (verdictul tabloului), eliberate la sfârșit într-o
  listă liberă parcursă de la început (~8·10¹⁰ noduri cu întreruperile oprite) → tăcere, repornire. Reparat: indiciul în
  heap + verdictul fără heap; `antrenare punct-513` (pasul, SHA, în listă); rânduri `pe parcurs` în raport. Plan: `docs/plans/P6-444.md`.
- [x] **CI 678 roșu = P6-443** (12 dec 18:45) `copii`: cea mai veche copie dintr-o secundă era sortată greșit (`-2` < `.`),
  acum după ștampilă + număr; `video`: QEMU pierde sub încărcare exact un buffer de 8 KiB, acceptat și notat. Plan: `docs/plans/P6-443.md`.
- [x] **C-197 nota 12 dec 01:25 = P6-442** (preluat 12 dec 02:38) Treapta 3A bis TRECE, dar punctul de control ~65 s:
  restul găsit — FAT-ul legat a doua oară cluster cu cluster și vechiul fișier eliberat cluster cu cluster (~290 000 de
  comenzi de un sector pe punct) + o trecere SHA în plus; acum pe sector; rândul spune unde se duce timpul. QEMU
  `fatwrite` (2 048 de clustere: 467 de comenzi la scriere, 95 la ștergere). Cererea de probă a treptei 4 (pe `13d5de2`).
  Plan: `docs/plans/P6-442.md`.
- [x] **PREDARE laborator-tuf 13 dec 21:05 = P6-454** Unirea P6-TUF-89 pasul 2 (`std`: `Instant`, `SystemTime`,
  `thread::sleep`, `stdin`, stiva depășită = page fault curat): `wip/tuf-std` `0d82b8f` în `main` fără conflicte; nimic
  nou pentru placă. Gata 13 dec, construirea întreagă + QEMU `std-hello`, `boot`, `kgb`, `fire` 4 / 4. Plan: `docs/plans/P6-454.md`.
- [x] **C-197 nota 11 dec 21:30 = P6-441** (preluat 12 dec 00:40) „Da”-ul lui Adrian (21:25) la regula C-197 de căldură:
  pornită implicit pe rulările lungi (`--pasi-513` peste 4 000), cu cheia `permite-0x20-notat` pe orice test; rândurile
  scurte ca azi; raportul spune de ce e pornită. + `kronos-kgr-1` cu limita de 120 s (CI 670). Release la cerere pentru
  treapta 3A bis. Plan: `docs/plans/P6-441.md`.
- [x] **PREDARE laborator-tuf 11 dec 21:40 = P6-440** Unirea P6-TUF-89 pasul 1 (`std`-ul Rust adevărat, D-018):
  `wip/tuf-std` `8d376c1` în `main` fără conflicte (`std-cyber/`, `tools/std-cyber.sh`, `/bin/hello-std`, scenariul
  `std-hello`); nimic nou pentru placă. Gata 11 dec, construirea întreagă + QEMU `std-hello`, `boot`, `kgb`, `fire` 4 / 4.
  Plan: `docs/plans/P6-440.md`.
- [x] **C-197 nota 11 dec 09:25 = P6-436** Release la cerere cu `739ba45` (proba paznicului pe nucleu, permisă în lista
  automată) + `--rata-kronos` (P6-435 a): codul era deja în `main`, deci doar CI 665 la cerere → `os-665`; `GATA DE TEST`
  în hub când e verde, apoi `RELEASES_PASTRATE.md`. Gata 11 dec (`os-665` anunțat). Plan: `docs/plans/P6-436.md`.
- [x] **C-195 nota 10 dec 08:55 = P6-429** Repornirea la blocaj fără TCO (pe workstation `TCO_EN` blocat de firmware):
  **paznicul pe nucleu propriu** — un nucleu pornit doar pentru pază (în afara planificatorului, fără lacăte, întreruperile
  oprite) urmărește hrănirea ciclului (`tco::feed`) și repornește prin `0xCF9` (nu prin `0xB2` = SMI); armat de ciclu când
  TCO-ul e refuzat. Oprit implicit pe placă: doar cu cheia nouă `/usb/hub/permite-paznic-nucleu` („da” al lui Adrian).
  Propunerile pentru înghețarea întregii mașini (priză comandată / AMT, `WDDT`) în plan. Gata 10 dec, QEMU 10 / 10. Plan: `docs/plans/P6-429.md`.
- [x] **C-197 nota 10 dec 22:15 = P6-433** Proba de zi a paznicului pe nucleu („da” al lui Adrian 22:08): `paznic proba-nucleu`
  (doar cu cheia `permite-paznic-nucleu`; în lista automată): armat + hrănit 25 s, oprit 15 s, apoi nucleul 0 înghețat →
  repornirea prin `0xCF9` în ~10 s (înghețarea are capăt: 60 s); pașii pe stick, iar raportul de după repornire scrie
  `PAZNICUL PE NUCLEU MERGE pe aceasta placa`. Lista probei + lista `paznic proba` (C-195) în hub. Gata 10 dec, QEMU. Plan: `docs/plans/P6-433.md`.
- [x] **C191-8** Verdictul pe cele 3 puncte ale propunerii „`std` pentru OS” (în hub, `idei/`): direcția DA, `SYS_FUTEX` DA
  (al doilea, îl scrie sesiunea OS), stiva din `sys/cyber` (nucleul neschimbat); lucrul începe doar cu „da”-ul lui Adrian. D-018, P6-416.
- [ ] **C191-9** După vizita lui Adrian (SG-9): P6-388 (cifra `cpu proba-rezervare 500`). P6-399 pasul 5 (ecranul la distanță,
  ~30 min) nu mai așteaptă vizita (decizia 9 dec 19:04, prioritatea a doua): cheia e pe stick (C-189, nota 19:10), proba
  `telecomanda 30` o pornește centrul — așteaptă proba, nu cod.
- [x] **P6-417** C191-10, prima bucată — discul propriu (punctele de control): `antrenare kronos-sim --dosar <cale>
  --punct-la N` scrie `punct.ck` (CYBKCK01, golirea sigură) la fiecare N pași; `--taie-la K` = pana simulată; `--reia`
  continuă de la ultimul punct (bucla `LongRun` refăcută din istoricul pierderilor) → același model bit cu bit ca rularea
  fără pană (SHA `03fdea09…`, `progres.csv` identic). Gata 9 dec, QEMU `antrenare-kronos-reluare`. Plan: `docs/plans/P6-417.md`.
- [x] **P6-418** C191-10, a doua bucată — punctele de control și la `kronos-date`: `--punct-la N`, `--taie-la K`, `--reia`
  (cer `--dosar`); punctul ține amprenta datelor (SHA-256 peste `reteta.json` + `ferestre.bin`), iar `--reia` pe date
  schimbate e REFUZAT. `--proba-reluare <dosar>`: tăiat la 13, reluat de la 10 → `model.kgr` identic cu rularea întreagă
  (SHA `b044f7fe…`). Gata 9 dec, QEMU `antrenare-kronos-date-reluare`. Plan: `docs/plans/P6-418.md`.
- [x] **P6-419** C191-10, a treia bucată — punctele de control în bucăți (modelul mare, peste 4 GiB): un punct mai mare
  decât o bucată se scrie în `<cale>.g<N>.000…` + un index mic `CYBKIX01` la `<cale>` (golirea sigură = „commit”-ul);
  pana în orice loc lasă punctul vechi sau pe cel nou, întreg; `load` recunoaște singur forma; codarea pe flux (fără a doua
  copie în RAM). `--punct-bucati <KiB>` la `kronos-sim` / `kronos-date`. Gata 9 dec, QEMU `antrenare-punct-bucati`,
  `antrenare-kronos-reluare-bucati` (același model `03fdea09…`). Plan: `docs/plans/P6-419.md`.
- [x] **P6-420** C191-10, a patra bucată — managerul de lucrări + punctele de control: un pas `antrenare kronos-sim|kronos-date
  --dosar <d> --punct-la N` (doar build-ul de simulare) tăiat de o pană se reia de la ultimul punct (`--reia` pus de lucrare);
  amprenta `punct.ck` dinaintea pasului în `.stare` (`punct=`), deci un punct rămas de la altă rulare nu e luat. Gata 9 dec,
  QEMU `lucrare-antrenare` (același model `03fdea09…`), `lucrare`, `lucrare-reluare`. Plan: `docs/plans/P6-420.md`.
- [x] **P6-421** C191-10, a cincea bucată — agentul de bord vede antrenarea: `lucrare stare [nume]` arată, la fiecare pas
  de antrenare cu puncte, unde a ajuns punctul de control (pasul, faza, ultima pierdere, mărimea; „niciunul inca”), citit doar
  din antet (`punct_control::head`, câțiva KiB și la modelul mare); comanda `antrenare punct <cale>`; în lista albă a
  agentului: `lucrare stare <nume>`, `antrenare punct <cale>` (doar `/disk`, `/usb`, `/tmp`, fără `..`). Gata 9 dec, QEMU
  `lucrare-antrenare` (24), `agent` (63), `ghpush` (125). Plan: `docs/plans/P6-421.md`.
- [x] **P6-422** C191-10, B-007 — testul de stres cu procese dese: `test-stress-procese` pornește `/bin/cat` după fiecare
  0–47 runde (generator determinist, deci în alt loc față de ceas), 120 s; scenariile `stress-procese` și `-smp` (4 nuclee) în
  `tests/stress.txt` (CI-ul de luni). Local: 12 877 de procese fără cădere (B-007 tot nereprodus). Gata 9 dec. Plan: `docs/plans/P6-422.md`.
- [ ] **C191-10** Etapa 3, uneltele rămase: agentul de bord, managerul de lucrări, discul propriu (P6-417 … P6-421) și B-007
  (P6-422, testul țintit) gata; rămâne oprirea la `i7-citit` = E10 — reîncercarea P6-413 așteaptă proba pe placă (Release-ul următor).

## Deschise dinainte (păstrate din coada veche)
- [~] **P6-388** P6-386 pasul 4: testul de pe placă pe nucleul rezervat (`sched::on_reserved`). Cod gata pe `wip/P6-386-p4`;
  în `main` doar după cifra `cpu proba-rezervare 500` ≤ 1 % de pe workstation. Plan: `docs/plans/P6-386.md` pasul 4. (= C191-9)
- [~] **P6-399** C-189 ecranul la distanță: pașii 1, 2, 4, 4b în `main` (os-625); **pasul 3** (fila din panoul TUF) parcat
  cât panoul e pe pauză (SG-12); **pasul 5** (proba pe workstation) la vizită (= C191-9). Plan: `docs/plans/P6-399.md`.
- [ ] **P6-351** C-179 pasul 2: coada de teste din hub pentru `ciclu-test` (fără Windows între teste), `cand-Nx` primit ca
  `os-N`, revenirea sigură la timp, oprirea cozii după 2 eșecuri — așteaptă proba paznicului la vizită (C-179). Plan: `docs/plans/P6-351.md`.
- [ ] **P6-12** `map_mmio` garantează registre fără cache: întâi diagnostic în jurnal, apoi fereastră MMIO proprie
  (observația Cyber-GPU). Fără termen; nu e în coada C-191. Plan: `docs/plans/P6-12.md`.
- [ ] **P5-07** Office în OS pe drumul K.G.B. (redefinit de SG-12; vechiul „suita office ca modul”). Dep: P4-11. Fără plan nou încă.
- [ ] **P5-08** Kronos ca modul în OS (redefinit împreună cu P5-07, SG-12). Dep: P5-07.

## Parcate (nu se lucrează; decizia lui Adrian)
- C-159 pasul 5 (cheia API pentru `/bin/claude`) — SG-12. Scrierile pe placa laptopului (C-116) — SG-12.
- C-41 („Claude din interior” prin GitHub) — amânată de Adrian (29 oct). Wi-Fi pasul 6 pe placa reală — e al laboratorului.

## Fazele (tabel)
| Faza | Ce | Gata | Deschise | Stare |
|---|---|---|---|---|
| 0 | Fundația | 9 | 0 | închisă |
| 1 | Nucleul de bază | 13 | 0 | închisă |
| 2 | Procese și sistem | 11 | 0 | închisă |
| 3 | Hardware real | 11 | 0 | închisă cu ce există (P3-10, SG-12) |
| 4 | Interfața și sistemul de module | 13 | 0 | închisă |
| 5 | Rețea și aplicațiile proprii | 14 | 2 (P5-07, P5-08, mutate „mai târziu”) | închisă; P5-07 / P5-08 redefinite (SG-12) |
| 6 | Loc de lucru cu Claude înăuntru (P6-01 … P6-408) | 420 | 4 (P6-12, P6-351, P6-388, P6-399) | închisă cu ce există (P6-10, SG-12); restul merge în Coadă |
| 7+ | Din `ROADMAP.md` | — | — | se generează când se cere |

Cifrele „gata” sunt numărate din copia întreagă de la 8 dec (rândurile `[x]`; la Faza 6 sunt adunate și sarcinile scrise
sub „Faza 7 și următoarele”, care erau tot P6). P3-10 și P6-10 au fost bifate la curățenie, după SG-12.
