Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.
# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-30 ~06:35 RO** — sesiune programată (pornită 05:36), fără Adrian (regula 5b). `am_treaba` = TREABA (PREDAREA `e25-revizie-os` trecerea 68: P6-683 / P6-684 sigure, 0 constatări —
  legată, nimic în cod; CI pe `main`: rulări anulate de concurență, niciuna roșie). **P6-685 `1361b62`, în `main`** (C-215 (A) p. 2): răspunsul tăiat la buget (fereastra, `--conversatie`) se oprește
  la ultima propoziție întreagă; `--test-taiere` 12 cazuri; QEMU `kronos-fereastra` 14 / 14, `kronos-kgr` 118 / 118. Nimic pentru placă, fără cerere de probă.
- **2026-12-30 ~04:58 RO** — sesiune programată (pornită 04:35), fără Adrian (regula 5b). `am_treaba` = TREABA (PREDAREA Navigator 85; PREDAREA Cyber-GPU 552 deja legată în P6-683;
  CI pe `main`: rulări anulate de concurență, niciuna roșie). **P6-684, în `main`:** Navigator 85 (hub `4ce1f5600`) la octet — 8 fișiere (`js/src/object.rs`, `vm.rs`, `compiler.rs`, `tests/eval.rs`,
  `js/PROGRES.md`, `PROVENIENTA.md`, `pagina/PROGRES.md`, `README.md`); `js` 67 de teste, `pagina` 252, test262 48 954 / 48 974 (267 s). RO67-1 (`js/src/value.rs`) nu e în ea: tot la Navigator.
- **2026-12-30 ~03:50 RO** — sesiune programată (pornită 02:35), fără Adrian (regula 5b). `am_treaba` = TREABA (PREDAREA Cyber-GPU 552: proba-24 a patra TRECE, P6-680 trebuie în
  candidatul nopții de 16 × 768 — un micro-lot al nopții trece de spațiul vechi 61 440 B de la 1 473 distincte; PREDAREA `e25-revizie-os` trecerea 67). **P6-683 `b976dc1` [candidat], în `main`:**
  RO67-2 — rândul de capăt al lui (A) numește „primul micro-lot 0-(n−3) (cu vecin dupa el)” = PRE-1 și separat „micro-lotul n−2 (fara vecin dupa el)”; QEMU `-513-q8-adunare-4` 119 / 119.
  RO67-1 (comentariul din `js/src/value.rs`) rămâne Navigatorului (`js/` la octet). CERERE DE PROBĂ în hub: lista `integrare/cyber-universe/C-216/LISTA-NOAPTE-P6-680.txt`, rândul martor I16:
  `test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 200 --rata-kronos --start-pachet --adunare-loturi-4 --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250 --rata-pe-pas`
- **2026-12-30 ~01:20 RO** — sesiune programată (pornită 23:36), fără Adrian (regula 5b). `am_treaba` = TREABA (predări `e25-revizie-os` trecerea 66, Navigator 84,
  Cyber-GPU 550 = R-4 TRECE, doar de citit). **P6-681 `94a6c4f`, în `main`:** RO66-1 — în rândul (A) al lui P6-680 „distincte” = lungimea listei `dst` a micro-lotului
  (pe bucăți fără bucata țintelor), ca regula Cyber-GPU a lui PRE-2; QEMU `-513-q8-adunare-4` 118 / 118 (~73 min). Nimic pentru placă, fără cerere (vine cu următorul candidat).
  **P6-682 `af1bf9f`, în `main`:** PREDAREA Navigator 84 (hub `bf9e257e1`) la octet: `js/` 66 de teste, `pagina/` 252, test262 48 954 / 48 974. Proba-24 a patra pe `e4c4413`: tot la centru.
- **2026-12-29 ~23:00 RO** — aceeași sesiune (pornită 20:35), a doua sarcină: PREDAREA Cyber-GPU 549 (C-216, proba-24 a treia oprită la lansarea 2868 = defect MMU).
  **P6-680 [candidat], în `main`:** (B) micro-loturile stau în RAM-ul de tranzit la `(j + 1) · a_stage`; `a_stage` era tranzitul primului lot (20.480 B la proba-24, rezervă 0),
  iar un micro-lot cu mai multe simboluri distincte își scria pierderile peste id-urile următorului. Acum `a_stage = staging_len_max(&plan0)` rotunjit (28.672 B la forma probei, CALCUL
  Cyber-GPU), oprire pe pas dacă un micro-lot trece de spațiul lui; rândul `tranzitul micro-loturilor (P6-680 …)`. (A) pe procesor, înaintea pasului 1: pașii 1–12, pe micro-lot
  distinctele / tranzitul / capătul pierderilor față de spațiul vechi + primul micro-lot peste el (PRE-1). Biblioteca `29fecfc`. QEMU `-513-q8-adunare-4` 118 / 118 (~73 min aici),
  `-513-refac-refuz` 8 / 8, `-513-oprire-unde` 27 / 27. CERERE DE PROBĂ în hub (proba-24 a patra, aceeași listă; o pornește centrul). Plan: `docs/plans/P6-680.md`.
- **2026-12-29 ~20:55 RO** — sesiune programată (pornită 20:35), fără Adrian (regula 5b). `am_treaba` = TREABA (PREDAREA `e25-revizie-os`, trecerea 65: 0 căderi,
  trei mărunte de afișare). **P6-679 `6f49adb`, în `main`:** RO65-1 cât Kronos răspunde rândul de scris e gol (întrebarea doar ca bulă „TU”); RO65-2 „(in folosinta)”
  încape în panou la orice cale (coada căii ≤ 93 de caractere la modelul în folosință); RO65-3 `ui::place`: fereastra nouă tot mutată 30 px pe fereastră deschisă,
  dar oprită la marginea din dreapta / de jos cât încape întreagă (Kronos 960 px pe 1024 × 768: „Trimite” rămâne pe ecran). QEMU `windows` 5 / 5 (test nou al locului),
  `kronos-fereastra` 12 / 12 (verificare pe ecran cât Kronos scrie), `desktop` TRECE. Nimic pentru placă. Plan: `docs/plans/P6-679.md`.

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
- **Acum (30 dec 06:35):** P6-685 gata; din C-215 (A) rămân (3) derularea istoricului (mediu), (5) lățimea, (6) răspunsul cuvânt cu cuvânt, chatul pe paleta temei; din C-215 (B) „Rezumă” / „Antrenare” în meniu. **(30 dec 04:58):** P6-684 (Navigator 85) legat, nimic pentru placă; **(30 dec 03:50):** (0000000) P6-683 `b976dc1` [candidat] gata: CERERE DE PROBĂ pentru candidatul nopții de 16 × 768 (I16, N-1 … N-3); RO67-1 = Navigatorul; **Acum (29 dec 20:16):** (000000) P6-660 unit + P6-678 (categoria Kronos) gata; din C-215 (B) rămân „Rezumă” / „Antrenare” în meniu și etichetele pe bară (mărimile în `docs/plans/P6-678.md`; Antrenare = „da” separat); (00000) P6-677 `10e4396` [candidat] gata: CERERE DE PROBĂ în hub pentru proba a doua R-4 (lista Cyber-GPU `b32bd62a…`, neschimbată), pe candidatul lui `10e4396`; dacă Cyber-GPU cere numele programului pe lansare în rândul de oprire (nota 18:30), aceea e următoarea; (0000) P6-674 `032deed` gata: CERERE DE PROBĂ în hub (proba-24 lămuritoare, aceeași listă `5d1531d6…`, înlocuiește `0d3c0ef` / `1446555`; cere „sigur” × 2); după probă: zona adresei din rândul nou, cu Cyber-GPU; (000) P6-672 gata; (00) P6-671 gata (Navigator 82; rândul „fără `acc`” al nopții: REFUZAT azi, aștept alegerea (a) / (b) din `docs/LISTA-NOPTII.md` §7); (0) P6-670 `579ea67` (R-4) gata, CERERE DE PROBĂ în hub (V-R4 și V-LN, rânduri separate); (1) proba-24 pe `951105d`
  și reluarea „fără `acc`” cu `--rata-pe-pas` așteaptă reviziile și centrul; (2) [gata 29 dec: P6-660 unit, P6-678];
  (3) C-217 (C) după „fără acc” și unirea designului; A5 cu primul model de 16 straturi.
- **Prima prioritate (Adrian 9 dec 19:04; C-197 pasul 1): C191-7 în trepte.** Toate cele 4 trepte sunt în cod și în
  **`os-654`** (GATA DE TEST); probele le pornește centrul, pe rând, fiecare doar după cea dinainte curată. **În „Coada”
  C-191 nu mai e niciun rând liber de cod**: C191-9 așteaptă vizita lui Adrian, C191-10 proba E10 pe placă.
  **Sesiunea următoare:** (0000000000000) **R4-2 / Z9-1 / Z9-2 / Z7-3 gata (P6-609)**; următoarele: `wip/tuf-z7-4`, `--note-ec1`, legările `e25-integrator`, restul „Primele 10”. (000000000000) **M-1 / M-2 cu `pe parcurs` (P6-604), L2 + L5 (P6-605), banda pe ecran (P6-606) gata**; următoarele: R4-2 / Z9-1 / Z9-2 / Z7-3, `wip/tuf-z7-4`, legările `e25-integrator` (nota 13:32), restul „Primele 10”, TEREN §4. (00000000000) **brațul B: 8 micro-loturi (P6-602) + R4-1 (P6-603)**. (0000000000) **drumul DP brațul (b) legat (P6-601)**. (000000000) **K2 / K5 legate (P6-599)**; următoarele: VITEZA nr. 4 (`05cd07d`), drumul DP (`6fd4dce`), restul „Primele 10”. (00000000) **ramurile Laboratorului unite (P6-598)**; următoarele: restul „Primele 10” `e25-revizie-os`, drumul DP (`6fd4dce`). (000000) **M-1 reluat: P6-596 [candidat]** (cererea de probă înlocuiește `d662d34`). (00000) **K1 reparat: P6-593 `36dee32` [candidat]** = candidatul pentru noaptea cu brațele A / B (centrul); **P6-595 `3b0dce6` [candidat]** = același + Z4-1 … Z5-2 (pierderea de date; centrul alege); apoi cele 4 ramuri ale Laboratorului (`wip/tuf-sdoc`, `-foi`, `-docx`, `-pdf-adnotari`), drumul DP (`6fd4dce`, cu `micro_mixed_shared_all` = K4). (0000) unirile laboratorului și FAT32 (P6-592) gata 23 dec 16:10. (000) **C-210 M-1 p. 2 = P6-589 gata în cod** (2a + 2b, `d662d34` [candidat]; proba ~20–25 min o pune centrul); **următoarea: drumul de mărire DP** (PREDARE Cyber-GPU `6fd4dce`); `--pierderi-ferestre` gata (P6-587); Q-17 răspuns (P6-588). (00) **C-206 e tot în cod** (p. 4 = P6-584); p. 1–6 așteaptă probele pe stick; **C-209 e-mailul: P6-585 `email proba` gata**, proba pe workstation așteaptă contul + parola de aplicație ale lui Adrian pe stick (STARTTLS / 587 doar dacă îl cere contul lui); fără să le întârzie (p. 3 cere cheia `permite-punte-lista` de la Adrian); K-C1 (P6-581) așteaptă centrul; (0) CI-ul lui P6-574 (după CI 802, `4807f65`) și primul Release semnat: dacă Release-ul pică la „semnatura nu se potriveste”, secretul nu e perechea cheii — scrie-o la Blocaje pentru Adrian / laborator; (1) rezultatul listei P6-572 (Kingston cu `cand-795b` + Kronos) în raportul din `rezultate/os-automat/`; (2) 1.9 a trecut întreg (română 1,2441); (3) P6-570 GATA (23 dec 08:55, unit; pe workstation doar `citeste`) — fost: așteaptă
  „da” pentru proba în PowerShell sau proba centrului; (4) C-205 p. 2: P6-574 gata; dacă Kronos alege șirul amestecat (W2 + conversație), sarcina OS = indexul datelor trecut în `SHA256SUMS` al pachetului (P6-574 „Răspunsul”); altfel nimic liber.
  C-203 p. 1, 2, 4 și 5 dovedite pe placă; p. 3: cheia e în OS din 22 dec (P6-573), așteaptă BIOS-ul și prima versiune semnată; **p. 6 (C-202)**: releul e pornit, versiunea cu semnul există (`cand-795a`), așteaptă fișierele
  puse de Adrian; p. 7 e la laborator și la centru. Un cuvânt nou în coadă trece abia când **rulează** versiunea care îl știe.
  Bancuri: `tools/banc-actualizare.sh [--kingston]`, `tools/banc-ssd.sh`, `tools/pornitor.sh --test`.
  **1.9 (P6-519 + P6-564)** are „da”: așteaptă probele pe placă. `…-trecere` ține 72 de minute în CI: nu o rula local.
  Scenariile ei: `kronos-gpu-antrenare-513-bucati`, `-bucati-fereastra`, `-bucati-capat`, `-trecere` (30–70 min fiecare).
  O predare Navigator = `git archive <commit> navigator` din hub: `js/` (păstrezi `js/README.md`) și `pagina/`, apoi test262 o dată.
  C-198 **4.6 gata** (P6-475;
  „gata când” = folosit de Adrian). Din „Pe sesiuni” nu e nimic liber: 1.9 așteaptă probele, 4.5 cere 3.5, 3.5 cere ca centrul să
  închidă 3.1, proba 2.3 cere Funnel și un candidat, 5.4 modelul imprimantei (D4). Fără predare / comandă nouă = „Nimic nou.”.
  C-201 (punctele OS) gata. Noaptea lungă în OS:
  după proba P6-470 (CERERE DE PROBĂ în hub), decizia centrului. C-198 următorul: **4.5** (construiește și testează din OS; depinde și de 3.5) sau
  **4.6** (hub-ul din OS: stările, deciziile, o notă scrisă din OS — după 4.1, deci liber); **3.5** după 3.1 (centrul). P6-465 (scurgerea #513) gata în cod. **C-200 gata în cod** (P6-463 / P6-464;
  proba pe placă o pornește centrul). **C-199 unită** (P6-576, `js/` + `pagina/` = hub `f3eeb608f`; fiecare `PREDARE → cyber-universe` din `stare/navigator.md` se ia la prima sesiune); o predare nouă a Navigatorului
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
- **Adrian (C-206 p. 3, P6-580) — aștept „da”:** cheia `/usb/hub/permite-punte-lista` pe stick (fără ea `lista-porneste` doar refuză); apoi proba din claude.ai (planul P6-580, „Pe placă”).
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
