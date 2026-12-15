Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-15 02:35 – ~03:15 RO** — sesiune programată, fără Adrian. CI pe `44caa02` în lucru (nu roșu); predările legate;
  nicio comandă nouă. **C-198 4.6 = P6-475** (`05b40a3`): hub-ul din OS — `hub stari` (starea fiecărui proiect pe un
  ecran: „Actualizat” + primele 3 rânduri din „Acum”), `hub acum` (`ACUM.md`), `hub decizii` = „În vigoare acum” întreg +
  ultimele 15 decizii noi (fișierele vechi fără secțiune: ultimele 40 de rânduri, ca înainte), `hub nota <text>` = un fișier
  nou în hub `integrare/cyber-universe/note-os/AAAA-LL-ZZ_HHMMSS.md` (ceasul plăcii, UTC; niciodată peste altă notă;
  refuzat fără text, fără token, în modul musafir; cel mult 2 000 de octeți), `hub note` = ultimele 3 note. `gh-ia` citește
  tokenul o singură dată pe program (a doua cerere a seifului e refuzată: `hub stari` face mai multe cereri). QEMU `ghpush`
  (160 de verificări), `agent`, `urgenta` trecute. Nimic nou pentru placă, niciun `[candidat]`.
- **2026-12-15 00:35 – ~01:55 RO** — sesiune programată, fără Adrian. (a) **CI roșu pe `main`** (`a2cb3b9`, partea 8/40):
  `kronos-gpu-antrenare-513-buget` aștepta „punctele acestei porniri 1” și primea 2 — P6-471 punea rândul modelului de la
  capăt în aceeași listă cu punctele. **P6-474** (`7bc82db`): numărul ia doar rândurile `punct de control dupa pasul`;
  QEMU trecut. Apoi **P6-473** (`44caa02`, C-201 p.2 b): la fiecare punct de control al unei rulări lungi, rândul
  `pe parcurs: #513 pasul N: paznicul pe nucleu: ARMAT, termen ~300 s; hranit de K ori …` (sau `NEHRANIT` / `NEARMAT`);
  QEMU `paznic-nucleu`, `antrenare-model-513`. Nimic nou pentru placă, niciun `[candidat]`; proba punctului păzit rămâne pe
  `a2cb3b9` (bug-ul P6-474 schimbă doar un număr din raport). Predarea Cyber-GPU C-201 p.3 (`7b56d7e`) legată: e pentru
  listele centrului; OS-ul refuză deja înaintea pasului 1 un `--pasi-513` peste ferestrele pachetului.
  C-201 p.3, partea OS: lista 1.6 (K1 la 2 ore) = CERERE DE PROBĂ în hub pe `cand-708a`: `ceas 60`, `ore-max 4`,
  `antrenare punct-nou`, `antrenare punct-513`, `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 36446 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet`, `antrenare punct-513`.
- **2026-12-14 20:40 – ~23:10 RO** — (c) comanda **C-201** (revizia de seară), punctele 1 și 2 = **P6-471 + P6-472**
  (`a2cb3b9` [candidat]):
  - P6-471 (p.1) punctul de control nu mai e un singur loc: o rulare nu scrie peste punctul ALTEI rulări decât cu modelul
    lui scos (`model_513_pas_<pas>*.kgr` cu `sursa` lui) sau cu acordul `antrenare punct-nou` (o dată, exact acel punct);
    altfel `REFUZAT inainte de primul pas`. Probele (≤ 26 000 de pași) scriu în `punct-proba.ck`. Capătul oricărei rulări
    care contează (terminată / buget / urgență / `ore-max`) scrie singur `model_513_pas_<N>.kgr` (fără să scrie peste
    modelul altei rulări: `-2`, `-3` …). QEMU `antrenare-513-punct-pazit` (nou, 26 verificări), `kronos-gpu-antrenare-513-punct`.
  - P6-472 (p.2): excepțiile procesorului în nucleu, într-o listă, repornesc (înainte „SISTEM OPRIT” pe loc; QEMU
    `auto-exceptie` nou, `auto-panica`); fereastra limitelor luată la pornire; 3 runde de hub ratate la rând = rând
    `pe parcurs` (`urgenta`, `boot`). p.2 b (paznicul pe nucleu `pe parcurs`) = P6-473 în Coadă; armarea cere cheia lui Adrian.
  - CERERE DE PROBĂ în hub, după proba P6-470: `antrenare punct-513`, apoi `test-placa --baza --lot-513 6 --pasi-513 2000 --punct-513 1000`, apoi `antrenare punct-513` (același sha256 = `punct.ck` neatins).
- Sesiunile 14 dec 18:35 (P6-470) și mai vechi: `docs/jurnal/2026-12.md`.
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
  **Sesiunea următoare:** CI pe `05b40a3` (acoperă P6-458 … P6-475; un roșu = întâi aici). C-198 **4.6 gata** (P6-475;
  „gata când” = folosit de Adrian). Din „Pe sesiuni” nu mai e niciun pas OS liber: 4.5 cere 3.5, 3.5 cere ca centrul să
  închidă 3.1, 1.9 cere 1.6, 2.3 c forma releului, 5.4 modelul imprimantei (D4). Fără predare / comandă nouă = „Nimic nou.”.
  C-201 (punctele OS) gata. Noaptea lungă în OS:
  după proba P6-470 (CERERE DE PROBĂ în hub), decizia centrului. C-198 următorul: **4.5** (construiește și testează din OS; depinde și de 3.5) sau
  **4.6** (hub-ul din OS: stările, deciziile, o notă scrisă din OS — după 4.1, deci liber); **3.5** după 3.1 (centrul). P6-465 (scurgerea #513) gata în cod. **C-200 gata în cod** (P6-463 / P6-464;
  proba pe placă o pornește centrul). **C-199 unită** (P6-466, `js/` = hub `b1fbd7ee`); o predare nouă a Navigatorului
  (90 %) = aceeași copiere (`git archive <commit> navigator/js`, păstrezi `js/README.md`) + test262 o dată.
  C-198: 2.4, 3.2, 3.3 gata în cod,
  2.7 a + b gata. **2.3 c** doar după ce laboratorul confirmă forma releului (P6-455 §6). Următorul din „Pe sesiuni”:
  **3.5** (actualizarea din OS semnată: partea OS, cheia reală e a lui Adrian) sau **4.1** (Git cu rețea: clone / pull /
  push pe ramuri; `user/src/git.rs` are partea locală, P6-TUF-62 pașii 1–3) — 3.6 cere „da”, 3.7 așteaptă 1.7.
  1.9 așteaptă 1.6.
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
- **Adrian (3.3, P6-461) — aștept „da”:** cheia `/usb/hub/permite-windows-o-data` pe stick + sarcina programată
  `CyberInapoi` în Windows (comanda în `docs/BUCLA_AUTOMATA.md`); apoi centrul pune un rând `windows · <minute>` în coadă
  și urmărește o plecare și o întoarcere. Fără cheie nu se schimbă nimic.
- **Centrul + Adrian (3.2, P6-459):** proba pe placă a reluării (lista din „Ultima sesiune”, o oprire în mijlocul rândului,
  apoi pornirea din nou în OS). **Adrian:** „da” pentru ștergerea modelelor vechi = cheia `/usb/hub/permite-rotire`
  (fără ea `antrenare roteste` doar arată). Reluarea după o pană reală cere ca mașina să pornească iar în OS (BIOS, 3.4).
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
- **Laboratorul TUF:** confirmarea formei releului (P6-455 §6: `GET /os`, `ASTEPT` / `ping` / `PERECHE`), apoi releul și modul lui de probă local; `std`: nimic (N2 unit, P6-424; `std` pașii 1–2 uniți, P6-440 / P6-454). Pașii 3 (`fs` + `path`) și 4 (fire, `SYS_FUTEX` = noi) = următoarele.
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
