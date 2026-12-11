Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-12 00:35 – 01:20 RO** — **P6-441** (C-197, nota centrului 11 dec 21:30, după „da”-ul lui Adrian din 21:25):
  regula C-197 de căldură (0x20 doar notat; oprire la 0x20 ținut 5 min, ceas < 50 %, fără temperatură; 85 °C și
  0x08 / 0x40 / 0x80 imediat) **pornită implicit pe rulările lungi** (`--pasi-513` peste 4 000); cu cheia
  `permite-0x20-notat` pe orice test; rândurile scurte (proba de memorie `os-668`, 200 de pași) ca azi. Raportul spune de
  ce e pornită. `13d5de2` `[candidat]`. **CI 670** roșu (`https-real` = internetul CI, `kronos-kgr-1` = limita 60 s;
  TUF verde pe același cod) → `kronos-kgr-1` cu 120 s; os-670 NU există. QEMU `ghpush`, `kronos-gpu-antrenare-513-tablou`,
  `kronos-kgr-1`, `boot` 4 / 4. **CI 673** (la cerere, `13d5de2`) = viitorul Release pentru treapta 3A bis; CI 672 (push).
- **2026-12-11 22:35 – 23:10 RO** — **P6-440**: predarea laboratorului P6-TUF-89 pasul 1 (`std`-ul Rust adevărat, D-018)
  unită în `main` (`ac502a7`; `std-cyber/`, `tools/std-cyber.sh`, `/bin/hello-std`, scenariul `std-hello`). Construirea
  instalează singură `nightly-2026-12-04` + `rust-src`. QEMU `std-hello`, `boot`, `kgb`, `fire` TREC. Nimic nou pe placă.
  `os-668` (noaptea, codul `d731519`) anunțat GATA DE TEST. CI 669 anulat de push; **CI 671** (`ac502a7`) = verificarea
  lui `cb145cf` + `std`; **CI 670** (la cerere, `cb145cf`) = viitorul `os-670` pentru treapta 3A bis.
- **2026-12-11 18:35 – 21:30 RO** — **P6-438** (nota centrului 15:30: treapta 3A oprită de ceasul termic la 0x24 / 60 °C;
  punctul de control ~98 s / 1,1 GB) + **P6-439** (nota 16:30: paznicul pe nucleu în rulările lungi).
  - **0x20:** Cyber-GPU (`e967e32`, sesiunea 449): 0x20 NU e dovedit fals (ține și memoria GDDR6X sub maxim, nevăzută în
    tablou). Dependența cyber-gpu `ab1478c` → `e967e32` (doar adăugiri). Regula lor `Watch::observe_c197` legată în
    `gpu_golden.rs`, **oprită implicit**: doar cu cheia nouă a lui Adrian `/usb/hub/permite-0x20-notat` (schimbarea
    regulii de oprire = „da”-ul lui; aștept). Raportul fiecărui test spune regula în vigoare (`ceasul termic: regula …`).
    QEMU `kronos-gpu-antrenare-513-tablou`: `c197_self_test` MERGE (pagina 3A cu cheia continuă, fără cheie oprește ca azi).
  - **Punctul de control:** AHCI 32 de cadre DMA = 128 KiB pe comandă (înainte 4 KiB); FAT32 `alloc_run` (clusterele noi
    dintr-odată, FAT pe sector, fără clusterul de zerouri), sectoarele vecine într-o scriere (≤ 4 MiB); `punct_control`
    bucăți de 16 MiB. Predicția pe placă: „scrierea” ~98 s → 10–30 s (sub 40 s = reparat). QEMU `ahci`, `fatwrite` și
    `fat-mare` (fsck.fat curat), `discuri`, `disc-propriu`, `pregateste-disc-sata`, `kronos-gpu-antrenare-513-punct`,
    `antrenare-punct-bucati`, `boot` TREC.
  - **P6-439:** paznicul pe nucleu era deja armat de fiecare test din listă când cheia există (P6-429; raportul 18:03 de
    pe `os-665`). Golul: firul de hrănire cere un rând de jurnal în ultimele 30 min; o rulare lungă tăcută ar fi fost
    repornită. Acum pașii (`auto::push_safety_clock`) sunt semn de viață (`log::mark_alive`). QEMU `boot`, `auto`,
    `auto-paznic-nucleu`, `auto-paznic-nucleu-citit`.
  - Rândul treptei 3A bis (neschimbat față de 3A; pe Release-ul nou, cerut la cerere):
    `test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 100000 --punct-513 10000`
- **2026-12-11 14:35 – 17:45 RO** — **P6-435 d** (C-197, nota 10:55 (B)) + **P6-437** (CI 666 roșu).
  - **P6-437 (a):** CI 666 (`7b5fb2f`) roșu doar la `ghpush`: assertul P6-435 b „motivul refuzului numește
    `--start-pachet`” pica (motivul numea `--pasi-513`). `board_refusal_hint` numește acum întâi un cuvânt de sfârșit
    (`--start-pachet`, `--adunare-loturi`) găsit mai devreme. QEMU `ghpush` + `auto` TREC. Plan: `docs/plans/P6-437.md`.
  - **P6-435 d:** `--adunare-loturi` (ultimul cuvânt; doar cu `--pas-q8-adunare-2`, pe o rulare lungă) = cele două
    micro-loturi ale adunării sunt **loturi diferite**, trase unul după altul (lot 12 → 24 de ferestre pe pasul
    optimizatorului, ca Kronos `--lot 12 --adunare 2`). Micro-lotul 0 (lanțul A, `g = acc`) are zona lui de lot (una pe loc,
    în arenă după `acc`), lotul urcat la fel (prin RAM: tranzitul lui după al lotului G) și o copie proprie a pierderilor
    înapoi în RAM; pierderea pasului = media pe ambele loturi; S141 / Q3 nu judecă; semnătura punctului „loturi diferite
    în adunare 2”; simbolurile pe secundă × 2. Reparat tot acum: paginile de înregistrări ale adunării cu două locuri
    (pasul are ~2 × lansări: 8 părți față de 6 pagini; pe placă ar fi oprit rândul cu „mai multe parti decat zone”).
  - QEMU `kronos-gpu-antrenare-513-q8-adunare-loturi` (configurația plăcii: lot prin RAM + două locuri, 2 pași lungi):
    TRECE, 111 verificări — pasul 1 pierderea 9,7308 = oracolul pe lotul dublu (abaterea 2,4e-6), pasul 2 4,2e-5;
    236 de lansări în 8 părți. `ghpush`, `auto` TREC. Plan: `docs/plans/P6-435.md` („Pași (d)”).
  - Proba de memorie la lot 12 (CERERE DE PROBĂ în hub, commit-ul cu `[candidat]`; fără pachet, fără `--date-reale`):
    `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 12 --pasi-513 200 --adunare-loturi`
- Sesiunile 11 dec 08:35 (P6-435 a, `--rata-kronos`), 12:35 (P6-435 b, `--start-pachet`) și cele mai vechi: `docs/jurnal/2026-12.md`.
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
  **Sesiunea următoare:** CI 673 (la cerere, `13d5de2`, P6-441 + P6-438 / P6-439 + `std`) și CI 672 (push)
  — roșu → (a) (un roșu pe `std-hello` / la construirea std = al laboratorului; `https-real` = internetul CI, se reia
  partea); verde 673 → `GATA DE TEST: os-673` în hub + `RELEASES_PASTRATE.md` (treapta 3A bis). Apoi **P6-435 c** (ferestrele din
  `ferestre.bin`: pozițiile din șirul W2) DOAR după răspunsul Kronos (S181 pasul 0: datele W2 = cele de pe `CYBERDATE`?);
  fără răspuns, c așteaptă pe altcineva. d e gata (`--adunare-loturi`); e nu mai trebuie cu referința C (S181).
  Treapta 3A (stabilitate pe `os-658`) o pornește centrul; `os-665` (paznicul pe nucleu) e GATA DE TEST.
  **P6-432 b** în cod (11 dec); rămân textele pe stick (Kronos) și cheile `kronos.*` pentru drumul înapoi în Windows.
  Proba `paznic proba-nucleu` o pornește centrul pe **`os-665`** (GATA DE TEST din 11 dec 13:10).
- **C-189 (prioritatea a doua):** proba `telecomanda 30` o pornește centrul (cheia e pe stick); nu e cod de scris.
- Proba pe placă a celor 3 rânduri de mai sus: `CERERE DE PROBĂ` în hub (o pornește doar centrul, după candidatul verde al
  commit-ului P6-410). Predicția: martorul pașii 1–10 = os-630/631 bit cu bit (pierderea pasul 1 1,019073 pe 8 biți, P6-431);
  ~70 ms pe pas pe placă → 1 000 de pași ≈ 70–90 s + ~10 × 1–3 s pentru copiile gradientului; F7 ~64 ms pe pas;
  10 rânduri `norme-grupuri` pe fiecare din primele două rânduri, verificarea față de `res[0]` ≤ 1e-4 (MERGE);
  verdictele (LL și cauza) le scrie Cyber-GPU cu `f7_long` (predicțiile lor §30.4: cauza Atenție 60 % / AltGrup 25 % / Nimic 15 %).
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
- **Laboratorul TUF:** nimic (N2 unit, P6-424; `std` pasul 1 unit, P6-440). Pasul 2 (`time`, `stdin`, garda stivei) = predarea următoare.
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
