Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-12 06:35 – 08:05 RO** — **P6-435 f** (`0717e4f`): **oprirea la buget**, ca Kronos (`gpu-compute::run_loop`:
  înaintea unui pas, oprire când ceasul ≥ bugetul rețetei). Cu `--rata-kronos` e implicită: `N` din `--pasi-513 N` = cel mult.
  - Decizia pentru pasul următor se ia unde s-ar pregăti (același moment cu rata lui; cu două locuri în timpul pasului
    dinainte); un pas pregătit rulează mereu. Punctul final = după pasul la care s-a oprit, cu cheia `oprit = buget`
    (același rând pornit din nou îl ia drept rulare terminată → de la pasul 1). Verdictul: `B / B pasi (oprita la bugetul
    retetei dupa pasul B din N)`; rândul `oprirea la buget …` (sau „bugetul NU a fost atins”, dacă rândul cere prea puțini pași).
  - QEMU `kronos-gpu-antrenare-513-buget` (nou; `gpu buget513-sim 3` pe 4 pași, două locuri, puncte la 4: pașii 1–3, punctul
    final după 3, a doua rulare a aceluiași rând pornește de la 1) și `kronos-gpu-antrenare-513-rata` TREC. Nimic nou pe
    placă până la rândul K1 (fără `--rata-kronos` nu se schimbă nimic); fără `[candidat]`.
  - Rândul K1 de mai târziu (pachetul `S181_R0_t152_s1163_start` pe `CYBERDATE` = „da”-ul lui Adrian; după proba de memorie
    la lot 12; acum se oprește singur la 152 min):
    `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 12 --pasi-513 26000 --rata-kronos --start-pachet --adunare-loturi --ferestre-pachet`
  - CI: **676** (`0717e4f`) = verificarea lui P6-442 + P6-435 c + f (675 anulat de push sau terminat); **673** (Release la
    cerere, `13d5de2`): părțile reluate încă rulau la 07:54 (restul verzi).
- **2026-12-12 04:35 – 05:52 RO** — **P6-435 c** (`0731e52`): răspunsul Kronos la întrebarea W2 era deja în hub (jurnalul
  Kronos 11 dec 17:15, `stare/kronos.md`): datele în care arată `ferestre.bin` = cele de pe `CYBERDATE` dacă `index.json`
  are SHA-256 `792e69dd…be29`. Sesiunea trecută îl crezuse lipsă.
  - `--ferestre-pachet` (ultimul cuvânt; pe o rulare lungă; nu cu `--date-reale` / `--norme-grupuri`) = loturile din
    `ferestre.bin` al pachetului de pe `CYBERDATE`, în ordinea buclei din Windows. Pe placă: `SHA256SUMS`, rețeta fără
    faza pe bucăți (K = 1), antetul = rețeta și rularea (lot, adunare, context), datele = W2, fiecare fereastră în șir.
  - QEMU `kronos-gpu-antrenare-513-ferestre` (nou, 116 verificări: lista refuzată la altă formă / K 4 / prea puțini pași /
    fereastră după capăt; loturile = ferestrele listei bit cu bit; pașii 1–2 = oracolul, 3,2e-5 / 1,7e-5), `ghpush`,
    `auto` TREC. Nimic nou pe placă acum (pachetul S181 nu e pe disc); fără `[candidat]`.
  - Rândul de mai târziu (pachetul `S181_R0_t152_s1163_start` pe `CYBERDATE` = „da”-ul lui Adrian; după proba de memorie
    la lot 12): `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 12 --pasi-513 26000 --rata-kronos --start-pachet --adunare-loturi --ferestre-pachet`
  - CI 674 (P6-442) anulat de push-ul meu; **CI 675** (`0731e52`) = verificarea lui P6-442 + P6-435 c. **CI 673** (Release
    la cerere, `13d5de2`) ROȘU din mediu: 3 scenarii SIMULARE lungi (`-q8-wq`, `-q8-wqa`, `-punct`) tăiate de limita de timp
    (serialul la ~855 s după 3 600 s: mașina GitHub foarte lentă); același cod verde întreg pe TUF (`49b512c`, 375 de
    scenarii) → părțile picate reluate la 05:47 (`rerun-failed-jobs`). Verde → `GATA DE TEST: os-673`.
- **2026-12-12 02:35 – 03:50 RO** — **P6-442** (C-197, nota centrului 12 dec 01:25: treapta 3A bis TRECE, 100 000 / 100 000;
  punctul de control ~65 s, peste pragul de 60 s → „caută restul”; scrie cererea treptei 4).
  - **Restul găsit** (placa: 1,1 GB < `CHUNK_MAX` → un fișier, `write_safe`): `Fat32::write` lega din nou fiecare cluster
    nou cu `set_fat` (deși `alloc_run` îl legase) și `free_chain` elibera vechiul fișier cluster cu cluster: ~4 + 4 comenzi
    de un sector pe cluster = **~290 000 de comenzi mici** pe punct; plus o trecere SHA-256 în plus (~5 s; SHA-ul nostru
    ~230 MB/s). Acum: doar legătura vechi → nou; eliberarea pe sector de FAT (și la scurtare); SHA-ul din codor.
  - Rândul plăcii spune unde se duce timpul: `scrierea N ms (inceputul A, datele B, golirea C, recitirea D, indexul si
    stergerea vechiului E ms)` (`Saved.ms`, `bucati::write_safe_parts`). Contorul `ahci::COMMANDS`.
  - QEMU `fatwrite` (2 048 de clustere: **467** de comenzi la scriere, **95** la ștergere, 102 la scurtare; fsck.fat curat,
    `mare.bin` corect în Linux), `ahci`, `fat-mare`, `disc-propriu`, `antrenare-punct-bucati`, `boot`, `antrenare-control`,
    `kronos-gpu-antrenare-513-punct` TREC. Predicția pe placă: ~65 s → 15–35 s (sub 40 = reparat).
  - **Treapta 4** pe codul dovedit la 3A bis (`13d5de2` = `cand-668a`, sau `os-673`), nu pe P6-442 (un lucru nou pe probă):
    `test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 400000 --punct-513 20000` (~8 h 15 min).
  - Proba P6-442 (ziua, pe candidatul commit-ului P6-442, ~25 min, 4 puncte, de la al doilea cu ștergerea vechiului):
    `test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 20000 --punct-513 5000`
- **2026-12-12 00:35 – 01:20 RO** — **P6-441** (C-197, nota centrului 11 dec 21:30, după „da”-ul lui Adrian din 21:25):
  regula C-197 de căldură (0x20 doar notat; oprire la 0x20 ținut 5 min, ceas < 50 %, fără temperatură; 85 °C și
  0x08 / 0x40 / 0x80 imediat) **pornită implicit pe rulările lungi** (`--pasi-513` peste 4 000); cu cheia
  `permite-0x20-notat` pe orice test; rândurile scurte (proba de memorie `os-668`, 200 de pași) ca azi. Raportul spune de
  ce e pornită. `13d5de2` `[candidat]`. **CI 670** roșu (`https-real` = internetul CI, `kronos-kgr-1` = limita 60 s;
  TUF verde pe același cod) → `kronos-kgr-1` cu 120 s; os-670 NU există. QEMU `ghpush`, `kronos-gpu-antrenare-513-tablou`,
  `kronos-kgr-1`, `boot` 4 / 4. **CI 673** (la cerere, `13d5de2`) = viitorul Release pentru treapta 3A bis; CI 672 (push).
- Sesiunile 11 dec 22:35 (P6-440), 18:35 (P6-438 + P6-439), 14:35 (P6-435 d + P6-437), 08:35 (P6-435 a), 12:35 (P6-435 b) și cele mai vechi: `docs/jurnal/2026-12.md`.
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
  **Sesiunea următoare:** CI 673 (la cerere, `13d5de2`, părțile reluate) și CI 676 (`0717e4f`) — roșu → (a) (un roșu pe
  `std-hello` / la construirea std = al laboratorului; `https-real` = internetul CI, se reia partea); verde 673 →
  `GATA DE TEST: os-673` în hub + `RELEASES_PASTRATE.md` (treapta 4 pe el, P6-442 NU e în el). Apoi **P6-435 g**: punctele
  de control cu adunarea (`--pas-q8-adunare-2`: acum `--punct-513` e primit, dar nu scrie nimic → o rulare de 2 h la lot
  12 × 2 nu se poate relua după o pană; de salvat și `acc`? nu: `acc` se golește la fiecare pas — de verificat; m, v, w ca
  azi). **P6-435 c și f gata (12 dec)**; e nu mai trebuie (referința C = S181, fără bucăți).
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
