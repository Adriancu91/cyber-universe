Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-12 18:35 – 19:15 RO** — **P6-443** (`4d601df`), CI roșu pe `main` = prioritatea (a). CI 678 / 679 (`e27e2b3`)
  roșii pe două scenarii fără legătură cu P6-435:
  - `copii` (și pe TUF, `laborator-tuf/rosu-main.md` 11:11 și 18:25): **defect adevărat**. A doua copie dintr-o secundă e
    `…-HHMMSS-2.cc`, iar sortarea ca text pune `-2` înaintea lui `.cc` → cea mai veche copie a secundei nu era prima, iar
    rotația trimitea la coș alta. Acum `copii::age_key` = (ștampila, numărul din secundă); testul verifică ordinea mereu.
  - `video`: 1,957 s = exact un buffer de 8 KiB pierdut de `hda-output` din QEMU sub încărcare (la fel în CI 612).
    `after-video.sh` acceptă exact o astfel de pierdere (o spune pe rând); frecvența și nivelul rămân stricte.
    `use-timer=off` încercat: sub încărcare strică și el sunetul → lăsat deoparte.
  - QEMU `copii` și `video` TREC. CI 680 (`4d601df`) pornit la 18:47 — de verificat de sesiunea următoare.
- **2026-12-12 12:36 – 15:10 RO** — a doua sesiune OS a zilei (semnul din 08:36 trecuse de 3 h, dar sesiunea aceea încă
  lucra: a terminat P6-435 g la 13:20). Aici: `GATA DE TEST: os-673` + `RELEASES_PASTRATE.md` (`8b8e3f8`), apoi
  **P6-435 h** (după g, fără a-l dubla):
  - **Ceasul lui `--rata-kronos` fără punctele de control** (copia VRAM → RAM + scrierea scăzute din ceas): bucla Kronos
    (`cyberspace` `module/model_trepte.py`) nu salvează nimic în buget, deci rata și cele 152 min = ale rulării fără puncte
    (altfel ~4–8 min de antrenare pierdute la 14 puncte). Rândul `ceasul retetei fara punctele de control (P6-435 h)`.
  - **CI:** `-q8-adunare-punct` (g) are ~5 h pe GitHub, iar o parte CI se oprește la 100 min → CI 677 ar fi ieșit roșu.
    Mutat în `tests/lungi.txt` + `tools/test.sh --lungi` (de mână / TUF la cerere). În CI, `-q8-adunare-loturi` scrie
    punctul după pasul 2 (așteptările verificate pe jurnalul unei rulări de 4 pași cu aceleași opțiuni, TRECE local).
  - QEMU `kronos-gpu-antrenare-513-buget` (cu rândul ceasului) TRECE. Rândul K1 neschimbat (`verifica-rand` PRIMIT):
    `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 12 --pasi-513 26000 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi --ferestre-pachet`
- **2026-12-12 08:35 – 13:40 RO** — **P6-435 g** (`6828bca`): **punctele de control și cu adunarea** (`--pas-q8-adunare-2`,
  `--adunare-loturi`). Până acum erau oprite („nu cu adunarea gradientilor”), deși `--punct-513 M` era primit în rând.
  - Aflat (cyber-gpu `grad_accum.rs`, `e967e32`): micro-lotul 0 **scrie** gradientul direct în `acc`, nu adună peste el;
    deci `acc` nu duce nimic de la un pas la altul, iar starea rămâne w, m, v (+ numărul pasului). Semnătura punctului
    primește `; adunare 2` (o rulare cu adunarea ia doar un punct al unei rulări cu adunarea).
  - QEMU `kronos-gpu-antrenare-513-q8-adunare-punct` (nou, 26 de verificări, lot 2, 3 pași, puncte la fiecare pas):
    rularea întreagă → aceeași tăiată după pasul 2 (pe disc rămâne punctul 1) → reluată de la 1 = punctul final al
    rulării fără pană, **bit cu bit: DA** (sha256 `d1dc85352bef96be`). Durează **~2 h 30 min local** (prima încercare cu
    lot 4 depășea 3 h; `durate-ci.txt` 9000, timeout 21600). Nimic nou pe placă; fără `[candidat]`.
  - Rândul K1 de mai târziu poate purta acum și reluarea după o pană:
    `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 12 --pasi-513 26000 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi --ferestre-pachet`
    (de verificat la proba de memorie că punctul de control încape lângă `acc` la lot 12).
  - **ATENȚIE — două sesiuni OS în paralel:** semnul meu (08:38) a fost luat drept vechi (peste 3 h, testul QEMU a durat
    ~4 h cu prima încercare); o altă sesiune OS a pornit la 12:36 cu sarcina „GATA DE TEST os-673, apoi P6-435 g” și a
    anunțat os-673 (`8b8e3f8`). P6-435 g e gata de la mine (`6828bca`): sesiunea aceea NU trebuie să-l refacă.
  - CI: **676** (`0717e4f`) VERDE; **673** VERDE (după reluare) → `os-673` GATA DE TEST (anunțat de sesiunea paralelă).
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
- Sesiunile 12 dec 02:35 (P6-442), 04:35 (P6-435 c), 00:35 (P6-441), 11 dec 22:35 (P6-440), 18:35 (P6-438 + P6-439), 14:35 (P6-435 d + P6-437), 08:35 (P6-435 a), 12:35 (P6-435 b) și cele mai vechi: `docs/jurnal/2026-12.md`.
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
  **Sesiunea următoare:** CI 680 (`4d601df`, P6-443) — roșu → (a); verde → la Release-ul de noapte, `os-NNN` de anunțat. **P6-435 gata în cod (a–h; e nu mai
  trebuie)**: rândul K1 așteaptă pachetul S181 pe `CYBERDATE` („da”-ul lui Adrian) și proba de memorie la lot 12.
  Cu Coada fără rând liber de cod: P6-432 / punctele vii din „Deschise” (`TASKS.md`), sau „Nimic nou.”.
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
