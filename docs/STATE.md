Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.
# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-21 08:35 RO** — sesiune programată, fără Adrian. Dimineața: OS-ul e pe Kingston și pornește fără stick (C-203 p. 4 GATA); „da” la 1.9 și la firmware pe SSD.
  **P6-564** ([candidat]): faza pe bucăți lăsată pe placă; reparat: `punct-nou` din listă ar fi oprit faza a doua. **P6-565**: `instaleaza-os firmware`. QEMU 6 / 6. Rândurile:
  proba scurtă `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 400 --punct-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati`
  2 h, S171, de două ori `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 65663 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati`
  noapte, S174, de două ori `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 124810 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati`
- **2026-12-21 02:35 RO** — sesiune programată, fără Adrian. **P6-563** (C-202): puntea primește și un client cu versiunea 2025-11-25 care trimite `Mcp-Method` (găsit de laborator).
  Gazdă 27 / 27, QEMU `punte` + `punte-tine`: 2 / 2. Nimic nou pentru placă. CI-ul lui `7be2071` e verde. **K-1 TRECE** (20 dec 14:45, `os-786`): română 1,3309, cinci note din cinci.
  Rândul lui K-1, neschimbat: `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 36446 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet`
- 2026-12-20 22:35 RO — **P6-562** (C-202): scenariul `punte-tine`; proba împreună cu releul laboratorului a trecut, 28 / 28 (21 dec 02:05). Detalii: jurnal.
- 2026-12-20 10:35 RO — sesiune programată, fără Adrian. **P6-560** (`6b54f574`, C-202 pasul b): puntea Claude sună releul, își dovedește cheia și răspunde la cereri peste fișierele adevărate;
  oprită implicit, doar din consolă. **P6-561**: jurnalul ei în `live/os-agent.md`, cu limită. Gazdă 26 / 26, QEMU 9 / 9. Nimic nou pentru placă. K-1 (Q-6) rulează din 10:04 pe `os-786`.
- 2026-12-20 08:35 RO — CI 786 verde → **`os-786`** (`5ab06b26`) = GATA DE TEST pentru K-1; nopțile 7 din 7; **P6-559** (`3fc7ea3e`, `c52747f2`, uneltele și protocolul punții). Detalii: jurnal.
- 2026-12-20 04:35 RO — CI 781 roșu la `aplicatii`: **P6-557** (`72705055`); **P6-558** (`5ab06b26`, raportul listei își păstrează sfârșitul). `os-781` nu există. Detalii: jurnal.
- 2026-12-19 12:35 RO — **P6-555** (`db505629` [candidat], cheile și pe SSD); proba cozii din hub TRECE (`cand-766a`); `os-778` = GATA DE TEST. Detalii: jurnal.
- 2026-12-19 00:35 RO — **P6-550** (`e5cf37ac`, actualizarea semnată ca rând al cozii). Așteaptă cheia lui Adrian și BIOS-ul. **Nu împinge `.github/workflows` cât ține rularea de noapte.**
- **2026-12-18 22:35 RO** — sesiune programată, fără Adrian. Comandă nouă: **C-203, „grăbim mutarea în OS”** (ordinea e sus în Coadă; e-mailul și Navigatorul după mutare).
  **P6-549** (`cc2afbfd` [candidat]): coada din hub primește o listă întreagă ca un singur rând, deci nopțile pot merge fără stick schimbat de centru. QEMU 11 / 11. Proba scurtă:
  cele două liste din starea din hub, cu rândul `test-placa --baza --lot-513 6 --pasi-513 400`. Unită **P6-TUF-116** (bancul pornirii de pe SSD), rulat și aici.
  Lista combinată a centrului (nota rulării dinainte, apoi antrenarea) citită în cod: bună, cu `ceas 90`. **Noaptea 2 din 7 TRECE** (română 1,2678); noaptea 3 pornită la 22:45.
- 2026-12-18 12:35 RO — unită **P6-TUF-112** + **P6-540** (`491f120c`: atașamentul ales dintr-o listă, cu șapte reparații), QEMU 19 / 19. Detalii: jurnal.
- 2026-12-18 10:35 RO — unite **P6-TUF-110 + P6-TUF-111** + **P6-538** (`3a8bcae5`: filtrul listei și mai multe scrisori deodată în e-mail),
  QEMU 17 / 17; **P6-539** (`0632fce5`, a douăzeci și doua predare Navigator). **`os-766`** (`72e2c8d8`) = Release oficial, GATA DE TEST. Pe placă: **P6-537 TRECE** (`cand-752b`).
- 2026-12-18 06:35 RO — unită **P6-TUF-109** + **P6-536** (steaua), **P6-537** (`950c6d1b` = `cand-752b`, `antrenare model-pe-stick`); 04:35 — **P6-519 pasul 5** (`a5f93f44`, doar SIMULARE). Detalii: jurnal.
- 2026-12-18 00:35 RO — **P6-534** (`0a74f25e`); **1.7 TRECE** (română 1,2666 ≤ 1,2818). 2026-12-17 22:35 RO — unite **P6-TUF-107 + P6-TUF-108** + **P6-532** (`89f16d37`, ciornele și semnătura e-mailului), **P6-533** (a douăzecea predare Navigator). Detalii: jurnal.
- 2026-12-17 18:35 RO — **P6-530**, unită **P6-TUF-106** + **P6-531**, **P6-519 pasul 4**; CI 758 verde. Detalii: jurnal. Rândul lui 1.7:
  `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 72819 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet`
- 2026-12-17 16:35 RO — unită **P6-TUF-105** + **P6-528** (parolele conturilor noi), **P6-529**, **P6-519 pasul 3**; **proba D2 = 3.2 TRECE** pe `cand-739c`. Detalii: jurnal.
- 2026-12-17 12:35 RO — **P6-525** (`9ed5bee`, reluarea compară semnătura punctului), **P6-TUF-104** + **P6-526**, **P6-519 pasul 2**, **P6-527**, `os-752` = GATA DE TEST. Detalii: jurnal.
- Sesiunile 16 dec 20:35 – 17 dec 08:35 (P6-506 … P6-523, `cand-739a` … `cand-739c`): `docs/jurnal/2026-12.md`.
- 2026-12-16 18:35 și 12:35 RO — după proba 1.6 care n-a pornit: **P6-498** (`d94c6dc` = `cand-708e`, rezerva de RAM la 6 × 4), **P6-499**, **P6-500**, **P6-501**
  (toate nucleele scriu ecranul *write-combining*, `39bb476` = `cand-708f`), **P6-TUF-89 pasul 4**. Detalii: jurnal.
- **2026-12-16 02:35 RO** — **P6-488** (`575cf331`), CI roșu 726 / 727 reparat (`println!` într-un singur apel). **`os-726` NU există** (403 la publicare,
  foarte probabil `ci.yml` schimbat pe `main` în timpul rulării). **Nu împinge `.github/workflows` cât lucrează o rulare `schedule` / la cerere.**
  Paznicul și examenele lungi: nu se schimbă, hotărăște Adrian.
- Reținut din sesiunile mai vechi (restul: jurnal):
  - **Nota centrului 15 dec 22:55** (listele 16 dec), citită în cod: A și B într-o singură pornire DOAR cu B (examenul pe procesor) întâi.
    După un test pe placă, paznicul pe nucleu rămâne armat și cere un rând de jurnal la cel mult 30 de minute; un examen lung și tăcut după
    el poate fi tăiat de o repornire. D scrie doar în `punct-proba.ck`. Listele: starea din hub.
- 2026-12-15 18:35 RO — **P6-482** (rev-ul Cyber-GPU `5cfb7fa`), **P6-483**, **P6-484** (reluarea citea alt punct, `31cf17b` = `cand-708a`), **P6-485**
  (în starea din hub cererile se scriu exact `CERERE DE PROBĂ: <commit> — …`: așa știe curățarea ce nu are voie să șteargă). Detalii: jurnal.
- 2026-12-15 — **P6-481** (`9f9280c` = `cand-708d`), **P6-480** (ceasul nucleului; de la el limitele în secunde țin cât scrie). Detalii: jurnal.
- **Pe placă, 15 dec 15:14:** `cand-708c` (P6-477 + P6-478) **TRECE**: mediana 0 noduri pe pas; 20 000 / 20 000.
- Sesiunile 15 dec 22:35, 12:35, 08:35, 04:35 (P6-476, os-708), 02:35 (P6-475), 00:35 (P6-473 / P6-474), 14 dec 20:40 (P6-471 / P6-472, C-201) și mai vechi: `docs/jurnal/2026-12.md`.
## Unde suntem (8 dec 2026)
- `main` se construiește; **CI 656** (programată) roșu la `calculator` = captura citită pe jumătate (P6-430), partea reluată; **CI 657** (`9fe7f77`) = verificarea. **CI 653** (`5202c53`, P6-427) VERDE (după reluarea lui `teste-40`); **CI 654** (la cerere, `03c5c41`) VERDE → ultimul Release **`os-654`** (10 dec 10:51 RO; treptele C191-7 1–4 + N2). Înainte: **`os-647`** (`ae4b728`, E10 + paznicul + F7), `os-631` (`91cdc64`). CI 632–637 anulate
  de concurență; CI 638 teste verzi dar Release refuzat 403 (os-638 NU există); CI 639 roșu (`prima-pornire`, reparat în
  P6-415); **CI 640** (`df21c04`) VERDE. Rularea de noapte din 9 dec nu a pornit (GitHub); Release-ul următor (cu E10): noaptea
  următoare (00:41 UTC) sau la cerere.
- **Pe placă (workstation, RTX 3070 Ti):** antrenarea #513 pe datele reale ale lui Kronos, lot 6:
  - martorul: **70,2 ms pe pas = 43 753 simb/s** (~112 % din Windows), două rulări identice bit cu bit;
  - F7 (FlashAttention, `--pas-atentie-fa`): 63,9 ms pe pas (48 069 simb/s), dar **oprit**: abaterea pierderii
    1,31e-3 > pragul 1e-3. Decizia F7 se ia pe proba lungă (regula LL), după cauza găsită de Cyber-GPU [SG-1].
  - recordul oficial stă doar în `placa/record.json` din hub (46 016 simb/s, lot 9, date sintetice, `os-620`).
- **În `main` și merge:** ciclul automat de teste pe placă (`ciclu-test`, fără Windows între teste), rețea + stick +
  jurnal, lista automată care repornește singură după panică (os-620), ecranul la distanță pașii 1, 2, 4, 4b (os-625),
  `telecomanda <minute>` în listă (os-627), `pregateste-disc` + varianta semnată de la distanță (os-624), navigatorul
  pe motorul propriu (`web/`), Wi-Fi W1–W2 (oprit până la „DA”), antrenarea Kronos în mic în OS (`antrenare kronos-sim`,
  `kronos-date`, `pachet`, `date-w2`, `reteta`) — doar SIMULARE pe placă.
- **Pe ramuri (neunite):** `wip/P6-386-p4` (testul de pe placă pe nucleul rezervat; intră în `main` doar după cifra
  `cpu proba-rezervare 500` ≤ 1 % de pe workstation); `wip/P6-399` (rest de la ecranul la distanță);
  `wip/tuf-navigator-n2` a fost UNITĂ (P6-424, 9 dec 23:20; ramura rămâne). Inventarul tuturor: `docs/RAMURI.md`.

## Următoarea sarcină
- **Prima prioritate (Adrian 9 dec 19:04; C-197 pasul 1): C191-7 în trepte.** Toate cele 4 trepte sunt în cod și în
  **`os-654`** (GATA DE TEST); probele le pornește centrul, pe rând, fiecare doar după cea dinainte curată. **În „Coada”
  C-191 nu mai e niciun rând liber de cod**: C191-9 așteaptă vizita lui Adrian, C191-10 proba E10 pe placă.
  **Sesiunea următoare:** (1) CI-ul commit-ului P6-563; (2) pe stick e `os-786`, K-1 a trecut pe el; puntea cu P6-563 are nevoie de un Release nou **doar când** centrul cere legarea
  adevărată; (3) C-203 p. 1, 2 și 5 dovedite pe placă, p. 3 și 4 gata în cod; **p. 6 (C-202)**: partea OS și proba împreună gata, așteaptă „da”-ul centrului pentru releu și cheia pusă de Adrian; **p. 7** e la laborator și la centru. Pe workstation așteaptă: discul Kingston, BIOS-ul, cheia de semnare.
  Bancuri: `tools/banc-actualizare.sh [--kingston]`, `tools/banc-ssd.sh`, `tools/pornitor.sh --test`.
  **P6-519 (1.9) gata în cod**; pe placă: „da”-ul lui Adrian (4 programe noi, `PATCH_PHASE_ON_BOARD`) și pachetul S174 pe disc. `…-trecere` ține 72 de minute în CI: nu o rula local.
  Scenariile ei: `kronos-gpu-antrenare-513-bucati`, `-bucati-fereastra`, `-bucati-capat`, `-trecere` (30–70 min fiecare).
  O predare Navigator = `git archive <commit> navigator` din hub: `js/` (păstrezi `js/README.md`) și `pagina/`, apoi test262 o dată.
  C-198 **4.6 gata** (P6-475;
  „gata când” = folosit de Adrian). Din „Pe sesiuni” nu e nimic liber: 1.9 așteaptă „da”-ul pentru placă, 4.5 cere 3.5, 3.5 cere ca centrul să
  închidă 3.1, proba 2.3 cere Funnel și un candidat, 5.4 modelul imprimantei (D4). Fără predare / comandă nouă = „Nimic nou.”.
  C-201 (punctele OS) gata. Noaptea lungă în OS:
  după proba P6-470 (CERERE DE PROBĂ în hub), decizia centrului. C-198 următorul: **4.5** (construiește și testează din OS; depinde și de 3.5) sau
  **4.6** (hub-ul din OS: stările, deciziile, o notă scrisă din OS — după 4.1, deci liber); **3.5** după 3.1 (centrul). P6-465 (scurgerea #513) gata în cod. **C-200 gata în cod** (P6-463 / P6-464;
  proba pe placă o pornește centrul). **C-199 unită** (P6-479, `js/` = hub `271017eb`); o predare nouă a Navigatorului
  = aceeași copiere (`git archive <commit> navigator/js`, păstrezi `js/README.md`) + test262 o dată.
  C-198: 2.4, 3.2, 3.3 gata în cod,
  2.7 a + b gata. **2.3 c și d** gata (P6-491 / P6-492); partea OS din 2.6 gata (P6-496). Următorul din „Pe sesiuni”:
  **3.5** (actualizarea din OS semnată: partea OS, cheia reală e a lui Adrian) sau **4.1** (Git cu rețea: clone / pull /
  push pe ramuri; `user/src/git.rs` are partea locală, P6-TUF-62 pașii 1–3) — 3.6 cere „da”, 3.7 așteaptă 1.7.
  **P6-435 gata în cod (a–h)**: rândul K1 așteaptă pachetul S181 pe `CYBERDATE` („da”-ul lui Adrian) și proba de memorie la lot 12.
  Cu Coada fără rând liber de cod: P6-432 / punctele vii din „Deschise” (`TASKS.md`), sau „Nimic nou.”.
  Treapta 3A (stabilitate pe `os-658`) o pornește centrul; `os-665` (paznicul pe nucleu) e GATA DE TEST.
  **P6-432 b** în cod (11 dec); rămân textele pe stick (Kronos) și cheile `kronos.*` pentru drumul înapoi în Windows.
  Proba `paznic proba-nucleu` o pornește centrul pe **`os-665`** (GATA DE TEST din 11 dec 13:10).
- **C-189 (prioritatea a doua):** proba `telecomanda 30` o pornește centrul (cheia e pe stick); nu e cod de scris.
- **E10 (P6-413):** e în `os-647` (GATA DE TEST în hub). La primul E10 prins pe placă, în raport: `E10 recunoscut …` și
  `(E10 la prima incercare, reincercat o data: …)`. Abia după o reîncercare reușită poate centrul ridica limita SG-2
  (martor + 2 → martor + 4). Cauza din firmware (cuvintele LOGINIT) rămâne la Cyber-GPU.
- **De urmărit:** luni 14 dec (03:17 UTC) prima rulare `stress.yml` (`stress-procese` / `-smp`). Dacă `gh release create` primește `403`:
  la Blocaje, „aștept: setarea repo-ului Workflow permissions = Read and write” (doar Adrian).
- **P6-414 de urmărit:** prima rulare de noapte (00:41 UTC) trebuie să arate jobul `hotarare` cu `release=true`, 40 de
  părți + `stick` și Release-ul `os-NNN`; săptămânal (13 dec, 22:23 UTC) părțile `istoric-1..6`. Dacă una pică din cauza
  fișierului `ci.yml`: CI roșu = prioritatea (a). Mutări noi în `tests/istoric.txt` doar cu cele 4 condiții și motivul pe rând.
- Apoi restul **Cozii** din `docs/TASKS.md`: C191-6 gata (P6-424); C191-7 în lucru (treapta 1 așteaptă proba);
  C191-8 gata (D-018); **C191-10** continuă: punctele `kronos-sim` / `kronos-date` gata (P6-417, P6-418), în bucăți (P6-419), în lucrare (P6-420), văzute de agent (P6-421);
  B-007 are testul țintit (P6-422, nereprodus în 12 877 de procese); rămâne `i7-citit` (E10, reîncercarea P6-413 pe placă — așteaptă Release-ul și proba) — C191-9 așteaptă vizita lui Adrian. `--baza` se schimbă odată cu
  orice implicit nou al lanțului (`BASE_CHAIN` în `ciclu.rs`).
## Ce aștept de la alții
- **Adrian (3.3, P6-461) — aștept „da”:** cheia `/usb/hub/permite-windows-o-data` pe stick + sarcina programată
  `CyberInapoi` în Windows (comanda în `docs/BUCLA_AUTOMATA.md`); apoi centrul pune un rând `windows · <minute>` în coadă
  și urmărește o plecare și o întoarcere. Fără cheie nu se schimbă nimic.
- **Adrian (3.2, gata pe placă):** „da” pentru ștergerea modelelor vechi = cheia `/usb/hub/permite-rotire` (fără ea `antrenare roteste` doar arată). Reluarea după
  o pană reală cere ca mașina să pornească iar în OS (BIOS, 3.4).
- **Centrul → Cyber-GPU (2.4, P6-458):** proba `--ecran-ab` (~1 min de pași + pornirea) pe candidatul P6-458; rândurile `ecran in antrenare` copiate neschimbate, verdictul E1–E3 = Cyber-GPU (`c198_ecran::judge`).
- **Centrul:** proba treptei 1 (C191-7, P6-423) pe **`os-654`**: întâi `antrenare copiaza-date`, apoi rândul #513 de 4 000
  de pași (sus). Apoi, fiecare doar după cea dinainte curată, tot pe `os-654`: treapta 2 (P6-425, ~35 min), treapta 3
  (P6-426, ~2 h 15 min), treapta 4 (P6-427, o noapte; fereastra o hotărăște centrul — noaptea placa e a lui Kronos).
- **Centrul:** proba pe placă a rândurilor P6-410 (doar centrul le pornește). Proba paznicului reluată (C-195) pe o
  versiune cu `1bae05d` (`os-647` o are), din consola text sau din listă: întâi `paznic`
  (rândul SMI), apoi `paznic proba` — cu „da”-ul lui Adrian.
- **Cyber-GPU:** verdictul LL și cauza (C-192 nr. 2) pe rândurile `pas-lung` și `norme-grupuri` (în raport au în față `…: kronos --gpu: <eticheta>: `; cititorul taie de la `pas-lung ` / `norme-grupuri `).
- **Cyber-GPU (doar dacă vor):** E10 — cuvintele LOGINIT 0x70…0x123 din `gpu-jurnal-355` (aceleași în -470 / -491): ce unitate
  citește GSP-RM când primește `0xbadfffff`. Reîncercarea P6-413 ocolește, nu repară.
- **Adrian (P6-429):** „da” pentru paznicul pe nucleu pe placă = cheia `/usb/hub/permite-paznic-nucleu` pe stick + o probă
  de zi cu un test făcut să se blocheze (o pornește centrul). Fără „da” nu se schimbă nimic pe placă.
- **Laboratorul TUF:** Funnel + releul ca serviciu pe TUF (clientul OS e gata), pagina de telefon 2.6; `std` pașii 1–6 uniți; urmează documentele suitei office pe `std` (5.1–5.3).
- **Adrian / centrul (SG-9):** SSD-ul SATA e formatat (C-188 GATA, 17:54). Rămân: proba paznicului (reluată după C-195),
  ecranul la distanță ~30 min (C-189), `cpu proba-rezervare 500` (P6-388). Fusul pe workstation: `ceas placa local` + +2.

## Reguli de lucru care contează la fiecare sesiune
- Release-ul se numește după numărul rulării CI (`os-631` = rularea 631), nu după numărul sesiunii.
- **D-017 / P6-414:** un push NU face Release. Release `os-NNN` = rularea de noapte (dacă e cod nou) sau la cerere:
  `gh api -X POST repos/Adriancu91/cyber-universe/actions/workflows/ci.yml/dispatches -f ref=main -F 'inputs[release]=true'`.
  Un push nou anulează doar rularea de push în lucru. Commit-urile doar de documente: `[skip ci]`; o unire de ramură: ultimul
  commit fără `[skip ci]`. Detalii: `docs/NOTITE-TESTE.md` → „CI în trepte”.
- Un rând nou pentru placă se verifică întâi cu `tools/verifica-rand.py`; **un singur lucru nou pe Release și pe probă**
  (`REGULI.md` §6 din hub; pachetele de măsurători au regulile lor).
- `test-placa` are zeci de opțiuni în ordine fixă (`--baza` = lanțul martorului într-un cuvânt, P6-412); rândurile întregi de probă sunt în `docs/jurnal/2026-12.md`
  (sesiunile 8 dec 01:35 și 03:50) și în nota GATA DE TEST os-629 din hub.
- Mașinile GitHub sunt lente: CI întreg ~1–2,5 h. Nu rula toată suita local; doar scenariile sarcinii (bancul TUF și CI fac restul).
- Candidatul de probă (`cand-NNNx`) îl face bancul de pe TUF din commit-ul cu `[candidat]` în mesaj.
- Ce cere „da” separat al lui Adrian: scrieri pe discurile workstation-ului, lucruri noi la placă în afara pachetelor,
  BIOS, antrenare lungă în OS, praguri de siguranță, scrieri pe placa laptopului, ștergeri, chei, conturi, bani.

## Avertismente pentru sesiunea următoare
- Fiecare sesiune cloud nouă: `tools/env-check.sh --install` întâi.
- **Un push al cărui ULTIM commit are `[skip ci]` nu pornește CI-ul deloc** (nici pentru commit-urile de cod din el): împinge
  codul separat sau pornește CI-ul la cerere (`.../dispatches -f ref=main -f 'inputs[treapta]=oficiala' -F 'inputs[release]=false'`).
- Un rând nou `test-placa …` pentru placă se scrie **întreg, între backticks, în prima intrare din „Ultima sesiune”**:
  CI-ul și `tools/candidat.sh` îl verifică de acolo (`tools/verifica-rand.py --din docs/STATE.md --ultima-sesiune`, P6-256).
- Detaliile tehnice despre scenarii, servere de test, porturi, discul de test: `docs/NOTITE-TESTE.md`.
- Nu edita `tools/test.sh` cât rulează un test; nu rula două `tools/test.sh` deodată (porturi fixe).
- Hub-ul se clonează direct: `https://github.com/Adriancu91/Cyber-hub` (C mare).
