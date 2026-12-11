Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-11 02:35 – 03:45 RO** — **P6-432 b, partea OS** (`23b2014`; C-197, nota 22:10: setul (2) = româna lui Kronos).
  `run kronos --examen` se poate da **de mai multe ori**: un rând pe text (cu `fisierul: N octeti, SHA-256 …` = fișierul
  întreg) și rândul de grup **`kronos: EXAMEN: bpb X pe grupul de N texte (suma bitilor B / suma octetilor O, ca
  bpb_romana_curat la Kronos)`** = media pe octeți a lui Kronos (`unelte/examen_validari_ws.py`). Un text lipsă refuză
  grupul (fără notă pe mai puține texte). Validările Kronos au zeci de MB: citite în bucăți, în memorie doar începutul.
  Tăierea = `inceput_de_text` al lui Kronos (comparat în Python). QEMU `kronos-kgr`, `kronos-kgr-1` TREC (grupul 4,8828 =
  suma ÷ suma, același text de 2 ori = nota lui, „\r\n”, textul lipsă refuzat); `antrenare-model-513` TRECE (16 verificări, ~16 min).
  Nimic nou pentru placă. Rămân: cele trei `validare_curata.txt` pe stick (Kronos, după „da”-ul centrului), apoi proba:
  `antrenare model-513`, apoi `run kronos --model /disk/antrenare/punct-513/model_513_pas_<N>.kgr --examen <wikipedia>
  --examen <web> --examen <carti>`. CI 661 (`0837a8f`) a stat „queued” pe GitHub ~2 h; CI-ul commit-ului nou o înlocuiește.
- **2026-12-11 00:35 – 02:00 RO** — **P6-432 a** (`0837a8f`; C-197, notele centrului 10 dec 19:40 b + 22:10: validarea pe procesor,
  setul (2) = româna lui Kronos). Aflat: **nucleul e compilat fără registre vectoriale** (soft-float) → #513 pe un lot în
  nucleu = ore; dar programul `kronos` are deja **examenul lui Kronos pe procesor** (`--examen`, P6-148: AVX2 + FMA, toate
  nucleele) cu **tokenizerul #513** din `kronos_513_q8_0.kgr`. Lipsea puntea → comanda nouă **`antrenare model-513
  [<punct.ck>] [--referinta]`**: greutățile ultimului punct de control #513 → `model_513_pas_<N>.kgr` (KGR1 F32, cu
  tokenizerul) lângă punct, prin `.part` + redenumire, recitit; `--referinta` (doar modele mici) = KREF din oracolul F32
  al Cyber-GPU pentru `run kronos --verifica`. QEMU `antrenare-model-513`: export ACEIASI OCTETI / ACELEASI BITI, motorul
  programului = oracolul (0 din 278 528 logit-uri în afara toleranței, abaterea max 2e-7), `--examen` merge; plus `auto`,
  `boot`. În lista automată: `antrenare model-513`. Nimic nou pentru placă (doar procesor + disc, după un rând cu
  `--punct-513`). P6-432 b: cele trei texte de validare ale lui Kronos pe stick (întrebare în hub). CI 658 verde →
  **`os-658` = GATA DE TEST** (treapta 2) în hub și în `RELEASES_PASTRATE.md`; CI 661 (`0837a8f`) = verificarea.
- **2026-12-10 22:35 – 23:00 RO** — **P6-433 = nota centrului la C-197 (10 dec 22:15; „da”-ul lui Adrian 22:08)**
  (`739ba45` [candidat]): **proba de zi a paznicului pe nucleu** = comanda nouă `paznic proba-nucleu` (doar cu cheia
  `/usb/hub/permite-paznic-nucleu`; și în lista automată): pasul 1 armat (~10 s) + hrănit 25 s = nicio repornire; pasul 2
  oprit 15 s = nicio repornire; pasul 3 armat din nou, apoi nucleul 0 înghețat cu întreruperile oprite → nucleul de pază
  repornește prin `0xCF9` în ~10 s (înghețarea are capăt: 60 s, apoi verdictul `NU a repornit`). Pașii se scriu pe stick
  (`/usb/auto/paznic-nucleu-proba.txt`) înaintea pasului următor; la pornirea de după, raportul vechi (INTRERUPT) primește
  pașii și `PAZNICUL PE NUCLEU MERGE pe aceasta placa …`. Listele probei (și a reluării `paznic proba`, C-195) sunt în hub.
  QEMU: `auto-paznic-nucleu`, `auto-paznic-nucleu-citit` (noi), `paznic-nucleu`, `paznic-proba`, `auto`, `auto-ceas`,
  `auto-intrerupt`, `boot`. P6-432: alegerea centrului (22:10) trecută în plan; ordinea (1) apoi (2); întrebare în hub
  (textul de validare tokenizat de Kronos în Windows?). CI 658 (os-658) rula la 22:50.
- **2026-12-10 20:35 – 22:15 RO** — **P6-431 = nota centrului la C-197 (10 dec 19:40), după treapta 1 pe `os-654`**
  (`f43825c`): treapta 1 a rulat curat pe placă (4000 / 4000 de pași, ~70,7 ms pe pas, fără NaN), dar raportul a scris
  „lantul nu a dat un rezultat”. Cauza: două plafoane de 1 MiB tăiau **sfârșitul** ieșirii (răspunsul nucleului către
  `kronos`, P6-311, și copia raportului), iar cele 4000 de rânduri `procesorul in pasul N` le umpleau. Acum: (a) ambele
  păstrează începutul + sfârșitul (cu un rând care spune ce lipsește din mijloc), iar verdictul `TRECE (…)` are coada
  `; rularea lunga (--pasi-513 N, P6-431): N / N pasi, toate pierderile si normele numere: DA; pierderea medie pe ferestre
  de W: prima …, ultima …` (o rulare lungă trece doar cu toți pașii și toate numerele); (b) rândul nou `pierderea medie pe
  ferestre de 100 / 500 pasi (P6-431, C-197 b)` (100 până la 2000 de pași, 500 peste; 4000 → 8 ferestre); (c) `procesorul
  in pasul N` doar la pașii 1–10, din 100 în 100 și ultimul. **Pasul 1 = 1,0191 e corect**: `--baza` are `--pas-q8` (8
  biți), ca martorul `os-630` (1,019073, 8 dec); 1,010662 = S141 F32, scris greșit în anunțul nostru os-654. Evaluarea pe
  setul de validare: **P6-432**, doar plan (întrebarea în hub: ce validare, pe placă sau pe procesor). Nimic nou pentru
  placă. QEMU: `kronos-gpu-antrenare-513-pasi` (25 de verificări, cu verificările noi), `-norme`, `boot`. Release la cerere (CI 658, `b91c514`)
  pornit (vezi hub); `os-656` (P6-429, din rularea programată 656) există, neanunțat separat.
  Rândul treptei 2 (neschimbat, pe Release-ul nou):
  - `test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 26000`
- **2026-12-10 18:35 – 19:35 RO** — **P6-430 = CI roșu (a)** (`9fe7f77`): **CI 656** (rularea programată, `d13ee1f` = codul
  `b1cc36b`) a picat doar la `calculator` din `teste-20`: toate textele pe serial, dar captura „ecran uniform”. Local
  `calculator` TRECE 3 / 3. Cauza: `tools/qemutest.py` citea captura QEMU cât încă se scria (aștepta doar „mărime > 0” +
  0,2 s). Acum așteaptă fișierul întreg (≤ 10 s) și, dacă e tăiat, spune „captura nu s-a putut citi intreaga”. QEMU 5 / 5
  cu captură (`calculator`, `captura`, `despre`, `sah`, `boot`). Partea picată din 656 reluată → toate testele 656 VERZI; jobul `release` al lui 656 și CI 657 așteptau o mașină GitHub la 19:35 — sesiunea următoare: dacă apare Release-ul `os-656`, îl anunță (d) (P6-429 e în el); dacă 657 pică, (a).
  Nimic nou pentru placă.
- **2026-12-10 12:35 – 13:15 RO** — **P6-429** paznicul pe nucleu propriu (`b1cc36b`): repornire prin `0xCF9` la tăcerea
  ciclului; oprit implicit, doar cu cheia `/usb/hub/permite-paznic-nucleu`. Detalii: `docs/jurnal/2026-12.md`, `docs/plans/P6-429.md`.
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
  **Sesiunea următoare:** CI-ul commit-ului P6-432 b (înlocuiește 661) — roșu → (a). Treapta 2 pe `os-658` o pornește centrul.
  **P6-432 b** în cod (11 dec); rămân textele pe stick (Kronos) și cheile `kronos.*` pentru drumul înapoi în Windows.
  Proba `paznic proba-nucleu` o pornește centrul pe candidatul `cand-…` al lui `739ba45` (sau pe Release-ul următor).
- **C-189 (prioritatea a doua):** proba `telecomanda 30` o pornește centrul (cheia e pe stick); nu e cod de scris.
- Proba pe placă a celor 3 rânduri de mai sus: `CERERE DE PROBĂ` în hub (o pornește doar centrul, după candidatul verde al
  commit-ului P6-410). Predicția: martorul pașii 1–10 = os-630/631 bit cu bit (pierderea pasul 1 1,019073 pe 8 biți, P6-431);
  ~70 ms pe pas pe placă → 1 000 de pași ≈ 70–90 s + ~10 × 1–3 s pentru copiile gradientului; F7 ~64 ms pe pas;
  10 rânduri `norme-grupuri` pe fiecare din primele două rânduri, verificarea față de `res[0]` ≤ 1e-4 (MERGE);
  verdictele (LL și cauza) le scrie Cyber-GPU cu `f7_long` (predicțiile lor §30.4: cauza Atenție 60 % / AltGrup 25 % / Nimic 15 %).
- **E10 (P6-413):** e în `os-647` (GATA DE TEST în hub). La primul E10 prins pe placă, în raport: `E10 recunoscut …` și
  `(E10 la prima incercare, reincercat o data: …)`. Abia după o reîncercare reușită poate centrul ridica limita SG-2
  (martor + 2 → martor + 4). Cauza din firmware (cuvintele LOGINIT) rămâne la Cyber-GPU.
- **De urmărit (a):** CI 648 (P6-422) VERDE; Release `os-647` anunțat. Rularea de noapte din 10 dec face Release doar dacă e cod nou după `ae4b728` (da: P6-422, doar testul de stres).
  Luni 14 dec (03:17 UTC) prima rulare `stress.yml` cu `stress-procese` / `-smp` (+~5 min; limita jobului 25 min). Rularea de noapte (`schedule`) din 10 dec **nu a pornit nici ea** (lista rulărilor, 10 dec 08:40: nicio rulare `schedule` după CI 647); Release-ul vine deocamdată la cerere (cea din
  9 dec nu a pornit deloc: în lista rulărilor `event=schedule` ultima e din 7 dec, cea săptămânală veche). Dacă și ea primește `403` la
  `gh release create`: la Blocaje, „aștept: setarea repo-ului Workflow permissions = Read and write” (doar Adrian).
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
- **Laboratorul TUF:** nimic (N2 unit în `main`, P6-424; CI 650 = verificarea).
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
