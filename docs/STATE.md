Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-09 22:35 – 23:30 RO** — **P6-424 = C191-6, unirea N2** (`017ea4c`, CI 650 pornit): `wip/tuf-navigator-n2` (`03bf0b4c`,
  PREDAREA laboratorului 9 dec 19:40) unită în `main` după CI 649 verde (P6-423), fără conflicte. Aduce navigatorul N2 (CSS,
  așezare, tabele, flex / grid) + scenariul `navigator-n2`; nimic nou pentru placă. QEMU local 9 / 9: `web`, `navigator`,
  `navigator-stil`, `navigator-n1`, `navigator-n2`, `net`, `layout-boot-usb`, `boot`, `antrenare-copiaza-date`
  (`navigator-public` cere internetul). Rândurile probei treptei 1 (P6-423), neschimbate, încă în așteptare:
  - `antrenare copiaza-date`
  - `test-placa --baza --date-reale --lot-513 6 --pasi-513 4000`
- **2026-12-09 20:38 – 21:40 RO** — **P6-423 = C191-7 treapta 1** (`7e61517` [candidat], CI 649 VERDE) (decizia lui Adrian 9 dec 19:04: antrenări tot mai lungi în OS,
  pe discul `CYBERDATE`; prima prioritate, înaintea unirii N2). Nou: `antrenare copiaza-date` (datele lui Kronos de pe stick pe
  `/disk/antrenare/date`, verificate ca la Kronos, sigur la orice tăietură, în lista automată) + `--pasi-513` până la 4 000
  (~5 min de placă). `--date-reale` citea deja întâi `/disk/antrenare/date`. QEMU: `antrenare-copiaza-date` TRECE (+ cele de
  mai jos). Commit `[candidat]` → bancul TUF face `cand-`; `CERERE DE PROBĂ` în hub. Rândurile probei (în ordine, o pornire):
  - `antrenare copiaza-date`
  - `test-placa --baza --date-reale --lot-513 6 --pasi-513 4000`
  Așteptat: copia ~2,68 GB (27 de bucăți) `GATA: /disk/antrenare/date trece verificarea lui Kronos`, aceeași amprentă ca pe
  stick; la #513 `datele reale ale lui Kronos din /disk/antrenare/date`, pașii 1–10 = os-630/631 bit cu bit (pierderea pasul 1
  1,010662), ~70 ms pe pas, 4 000 de rânduri `pas-lung`, fără NaN, fără oprirea termică. Treapta trece doar curată.
  Rândurile pachetului F7 (P6-410, neschimbate, încă în așteptare; pe `os-647` sau candidatul lui `fcd0e80`):
  - martorul: `test-placa --baza --date-reale --lot-513 6 --pasi-513 1000 --norme-grupuri`
  - F7: `test-placa --baza --pas-atentie-fa --date-reale --lot-513 6 --pasi-513 1000 --norme-grupuri`
  - F7 lot 12: `test-placa --baza --pas-atentie-fa --lot-513 12`
  Formele lungi (cele 31 de opțiuni scrise întreg): `docs/jurnal/2026-12.md`, sesiunea 9 dec 20:38. Atenție: clona era iar pe un
  HEAD detașat; `git checkout main && git pull` înainte de orice.

## Unde suntem (8 dec 2026)
- `main` se construiește; ultimul CI verde **649** (`7e61517`, P6-423), CI 650 (`017ea4c`, P6-424 unirea N2) în lucru; ultimul Release **`os-647`** (`ae4b728`, 43 / 43, 9 dec 17:18 RO; are E10 + paznicul + F7). Înainte: `os-631` (`91cdc64`). CI 632–637 anulate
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
- **Prima prioritate (Adrian 9 dec 19:04): C191-7 în trepte.** Treapta 1 (P6-423) așteaptă proba (CERERE în hub). Unirea N2
  e făcută (P6-424). **Următoarea: treapta 2** (30 min) — în cod, pe `wip/` sau `main` dacă trece: loturile trase pe rând (azi
  toate în RAM, ~25 KB pe pas la lot 6), punctele de control pe placă (`--punct-la` / `--reia`, ca în P6-417…P6-420), cererea de
  viteză reînnoită (fereastra e de 600 s). Se probează doar după o treaptă 1 curată. Întâi: CI 650 (`017ea4c`) verde? Dacă
  pică pe `navigator*` / `web`: nota la laborator (repară pe ramura lui); pe `net` / `layout-boot-usb` cu „temporizator”: o reluare.
- **C-189 (prioritatea a doua):** proba `telecomanda 30` o pornește centrul (cheia e pe stick); nu e cod de scris.
- Proba pe placă a celor 3 rânduri de mai sus: `CERERE DE PROBĂ` în hub (o pornește doar centrul, după candidatul verde al
  commit-ului P6-410). Predicția: martorul pașii 1–10 = os-630/631 bit cu bit (pierderea pasul 1 1,010662 ± toleranța S141);
  ~70 ms pe pas pe placă → 1 000 de pași ≈ 70–90 s + ~10 × 1–3 s pentru copiile gradientului; F7 ~64 ms pe pas;
  10 rânduri `norme-grupuri` pe fiecare din primele două rânduri, verificarea față de `res[0]` ≤ 1e-4 (MERGE);
  verdictele (LL și cauza) le scrie Cyber-GPU cu `f7_long` (predicțiile lor §30.4: cauza Atenție 60 % / AltGrup 25 % / Nimic 15 %).
- **E10 (P6-413):** e în `os-647` (GATA DE TEST în hub). La primul E10 prins pe placă, în raport: `E10 recunoscut …` și
  `(E10 la prima incercare, reincercat o data: …)`. Abia după o reîncercare reușită poate centrul ridica limita SG-2
  (martor + 2 → martor + 4). Cauza din firmware (cuvintele LOGINIT) rămâne la Cyber-GPU.
- **De urmărit (a):** CI 648 (P6-422) VERDE; Release `os-647` anunțat. Rularea de noapte din 10 dec face Release doar dacă e cod nou după `ae4b728` (da: P6-422, doar testul de stres).
  Luni 14 dec (03:17 UTC) prima rulare `stress.yml` cu `stress-procese` / `-smp` (+~5 min; limita jobului 25 min). Rularea de noapte (`schedule`) din 10 dec a pornit și a făcut Release-ul? (cea din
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
- **Centrul:** proba treptei 1 (C191-7, P6-423): întâi `antrenare copiaza-date`, apoi rândul #513 de 4 000 de pași (sus).
- **Centrul:** proba pe placă a rândurilor P6-410 (doar centrul le pornește). Proba paznicului reluată (C-195) pe o
  versiune cu `1bae05d` (`os-647` o are), din consola text sau din listă: întâi `paznic`
  (rândul SMI), apoi `paznic proba` — cu „da”-ul lui Adrian.
- **Cyber-GPU:** verdictul LL și cauza (C-192 nr. 2) pe rândurile `pas-lung` și `norme-grupuri` (în raport au în față `…: kronos --gpu: <eticheta>: `; cititorul taie de la `pas-lung ` / `norme-grupuri `).
- **Cyber-GPU (doar dacă vor):** E10 — cuvintele LOGINIT 0x70…0x123 din `gpu-jurnal-355` (aceleași în -470 / -491): ce unitate
  citește GSP-RM când primește `0xbadfffff`. Reîncercarea P6-413 ocolește, nu repară.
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
- Un rând nou `test-placa …` pentru placă se scrie **întreg, între backticks, în prima intrare din „Ultima sesiune”**:
  CI-ul și `tools/candidat.sh` îl verifică de acolo (`tools/verifica-rand.py --din docs/STATE.md --ultima-sesiune`, P6-256).
- Detaliile tehnice despre scenarii, servere de test, porturi, discul de test: `docs/NOTITE-TESTE.md`.
- Nu edita `tools/test.sh` cât rulează un test; nu rula două `tools/test.sh` deodată (porturi fixe).
- Hub-ul se clonează direct: `https://github.com/Adriancu91/Cyber-hub` (C mare).
