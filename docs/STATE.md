Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-13 12:35 – ~13:20 RO** — (a) **CI 683 roșu** (Release la cerere pe `3b9b701`, `os-683` NU există) = **P6-448** (`a717f79`).
  - `wifi-pornire`: PANIC în autotestul de pornire `tco::pure_test` (P6-439) = cursă în test: ora ultimului rând citită
    după ceas, iar alt fir scria între ele (+ limita de 1 ms). Reparat: rândul citit înaintea ceasului, tăcerea ≤ 1 s;
    ora ultimului rând în jurnal cu `fetch_max` (nu mai dă înapoi când scriu două nuclee deodată).
  - `-513-q8-fa-adunare` oprit la 5400 s: mașina GitHub ~1,5× mai lentă (verde în 48–75 min în CI 676–680). Limita 7200 s
    și pentru `-q8-fa`, `-q8-adunare` (ca frații `-q8-adunare-4`, `-ferestre`). QEMU: `wifi-pornire`, `tco`, `cpu`,
    `tco-viu`, `paznic-nucleu` 5 / 5.
  - **Release la cerere CI 688** pe `a717f79` (rularea de push 687 anulată, ca să nu dubleze cele 40 de părți) →
    `os-688` = `0253da9` + `420ad82` + reparațiile; `GATA DE TEST` când e verde.
  - **PREDAREA Cyber-GPU C-198 1.4** (`d6902b1`) legată în hub: o copie a zonelor lanțului are 372,5 MiB la lot 6 (nu
    260) → 3 copii, ~6,4 GiB, încape; pasul prezis 271 ms; regula R1–R3 a lor. Rândul probei neschimbat (codul aloca
    după mărimile reale, doar predicția mea era greșită):
    `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --adunare-loturi-4`
- **2026-12-13 10:35 – 11:50 RO** — C-198 (`PLAN-OS.md`) preluat; pasul OS 1.4 = **P6-447** (`0253da9` [candidat]).
  - Lot 12 nu încape pe placă (nota centrului 11 dec 18:20: lipsesc ~665 MiB) → **lot 6 × adunare 4** = aceleași 24 de
    ferestre pe pasul optimizatorului ca Kronos (lot 12 × 2). Cuvântul nou `--adunare-loturi-4` (în locul lui
    `--adunare-loturi`): 4 loturi diferite pe pas, lanțurile A0 (g = acc), A1, A2 (g, apoi `acc = acc + g`) și G
    (`g = acc + g` + optimizatorul pe S · 4) într-o singură trimitere (Cyber-GPU `Accum::micro_mixed`). `ferestre.bin` al
    pachetului S181 (lot 12 × 2) se citește și ca 4 × 6, în aceeași ordine. QEMU `kronos-gpu-antrenare-513-q8-adunare-4`
    (placa = oracolul pe lotul de 8), `ghpush`.
  - Proba pe placă (PLAN-OS 1.4, 200 de pași, un singur lucru nou):
    `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --adunare-loturi-4`
    Predicția: arena ~5,0 GiB + zonele lanțurilor ~1,0 GiB ≈ 6,1 GiB < 7474 MiB → încape; ~270–300 ms pe pas; 200 / 200,
    numere finite. Rândul K1 de mai târziu (după 1.3): același, cu `--pasi-513 N --punct-513 M --rata-kronos --start-pachet
    --adunare-loturi-4 --ferestre-pachet`.
- **2026-12-13 08:35 – ~09:45 RO** — (a) CI 681 roșu pe `61c14bd` + nota centrului 13 dec 08:25.
  - **P6-446 (`3b9b701`):** CI 681 = limite de timp, nu cod: `-513-punct` oprit la 4200 s în a treia rulare (primele
    două corecte), `teste-2` tăiată la 100 min după ce `-513-ferestre` trecuse în 96 min. Față de CI 679, scenariile #513
    au mers de 1,3–2,3 ori mai încet, și cele neatinse de P6-444 (`mm-tc-v8r`, `-v9` ~1,8×). Limitele: `-513-punct`
    6600 s, partea CI 150 min (ca P6-382). Indiciul din heap nu schimbă lista liberă (doar căutarea la eliberare).
  - **Release la cerere CI 683** pe `3b9b701` (= `61c14bd` + limitele) → `os-683` pentru noaptea repetată 13→14
    (termen 17:00); `GATA DE TEST` în hub când e verde.
  - **P6-445 (`420ad82`, nu e în `os-683`):** `antrenare copiaza-pachet` (și în lista automată) = pachetul Kronos de pe
    stick `/usb/antrenare/pachet` (cele 5 fișiere direct acolo) pe `/disk/antrenare/pachet`: fiecare fișier din
    `SHA256SUMS` prin `.tmp` cu SHA-256 verificat, `SHA256SUMS` scris ultimul, apoi verificarea întreagă
    `antrenare pachet` (recitit de pe disc); o copie tăiată = fără `SHA256SUMS` = `--start-pachet` refuză.
    `antrenare pachet --proba` lasă acum pachetul bun în dosar. QEMU `antrenare-copiaza-pachet`, `antrenare-pachet`,
    `auto`, `antrenare-copiaza-date`. CI 684 pe `420ad82`.
  - Textele de validare: fără cod nou; pe stick în `/usb/antrenare/validare/1..3/validare_curata.txt`, citite cu
    `run kronos --model <m.kgr> --examen … --examen … --examen …` (P6-432 b; rândul scrie SHA-256 al fiecăruia).
- **2026-12-13 04:35 – ~06:30 RO** — **P6-444** (`61c14bd`): treapta 4 tăcută la capăt = eliberarea a 800 000 de blocuri
  mici dintr-o listă parcursă de la cap (~8·10¹⁰ noduri, întreruperile oprite); reparat (indiciul în heap, verdictul
  `Cow`); `antrenare punct-513`; rânduri `pe parcurs`. Rândul nopții (neschimbat):
  `test-placa --baza --date-reale --viteza-513 --lot-513 6 --pasi-513 400000 --punct-513 20000`
- Sesiunile 12 dec 18:35 (P6-443) și mai vechi: `docs/jurnal/2026-12.md`.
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
  **Sesiunea următoare:** CI 688 (Release la cerere `os-688`, P6-448): un roșu = întâi aici (dacă `-q8-fa-adunare` pică
  și la 7200 s, încetinirea e în cod: planul P6-448, Riscuri); verde → `GATA DE TEST: os-688` + `docs/RELEASES_PASTRATE.md`
  (el are și `antrenare copiaza-pachet` și `--adunare-loturi-4`). Apoi C-198 în ordinea din `TASKS.md`: 1.5 după 1.3
  (pachetul + textele pe disc, centrul); **3.1 = P6-351** (coada din hub) = sarcina independentă de luat acum.
  **P6-435 gata în cod (a–h)**: rândul K1 așteaptă pachetul S181 pe `CYBERDATE` („da”-ul lui Adrian) și proba de memorie la lot 12.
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
