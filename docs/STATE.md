Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.
# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2027-01-01 ~19:55 RO** — sesiune programată (pornită 19:35), fără Adrian (regula 5b). `am_treaba` = TREABA: nota C-220 19:16 (chatul pe stație — pentru Kronos), pasul din semn (CI pe `e1ed212`, în lucru, niciun roșu). **P6-756 `9cd1cda` (RO55-1, `e25-revizie-os` trecerea 55):** `antrenare punct-nou` într-o listă cu `antrenare punct-deoparte` scrie acordul doar dacă copia punctului e pe disc întreagă (`aside_on_disk` = `kept_aside`: aceeași mărime și SHA-256), nu doar după semnul NU din memorie pe care o repornire îl uită. QEMU `auto-lista-punct-nou-disc` (nou; PICĂ fără reparație), `auto-lista-noaptea-1`, `-fara-loc`, `auto-lista-noaptea-2-copie-nu`, `auto-lista-ordine` TREC. Pe stație: ~40 s de recitire o dată pe listă. Nimic pentru placă.
- **2027-01-01 ~18:55 RO** — sesiune programată (pornită 18:35), fără Adrian (regula 5b). `am_treaba` = TREABA: nota C-220 17:54 (pentru laborator și Kronos), rândul PB-1 din `stare/cyber-gpu.md` (570, hârtie, cod OS la comanda PB), pasul din semn (CI pe `51fc3c5`, în coadă). **R31-1** din Coadă era deja făcut de P6-623 → bifat. **P6-755 `e1ed212`, în `main` (mărunt B din trecerea 86):** fișierul îndreptat de ieri nu mai primește un rând gol în plus după hotărâri pe ieri și pe azi în aceeași discuție (`DayFiles.seen` = toate fișierele discuției); `kronos --test-zile`; QEMU `kronos-fereastra` TRECE (75), cu regula veche PICĂ. CI `51fc3c5` anulat de push (`e1ed212` îl acoperă). Nimic pentru placă.
- **2027-01-01 ~17:55 RO** — sesiune programată (pornită 17:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA `e25-revizie-os` trecerea 88 (P6-751 / P6-752 / P6-739 / P6-753 sigure; **RO88-1** lent, probabil). CI: `f7f0ef2` / `5522dd2` anulate de push-ul următor (niciun roșu). **P6-754 `51fc3c5` [candidat] (RO88-1):** `antrenare verifica-pachet` dintr-o listă e REFUZAT înainte de acord când `--reteta` (implicit 1) nu se potrivește cu rândurile nopții (rețeta 0 + `--faza-bucati`, sau rețeta 1 + `--ferestre-pachet` fără `--faza-bucati`); rândurile pachetului NU A RULAT, `punct-nou` fără acord. 6 cazuri în `auto::self_test`; QEMU `auto-lista-noaptea-1-reteta` (nou), `auto-lista-noaptea-1`, `-alt-pachet`, `auto-lista-pachet-bucati`, `auto-lista-ordine`, `auto-lista-noaptea-2-copie-nu` TREC; `verifica-rand.py` se compilează. Nimic pentru placă acum (contează la noaptea 3, varianta B).
- **2027-01-01 ~17:05 RO** — sesiune programată (pornită 16:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA Navigator 95, PREDAREA `cyber-gpu` C-221 D (lista vitezei, doar hârtie; PR-2 / PB-1 la comanda centrului, nimic înaintea antrenării a doua), notele C-220 / C-221 15:45 (pentru laborator și Kronos). CI: `5522dd2` în lucru, niciun roșu nou.
  **P6-753 `f7f0ef2`, în `main`:** `cyber_js` la octet (hub `5b5771839`, sesiunea 98: corpurile săgeților citite leneș), 9 fișiere; `js` 83 + `pagina` 260 verzi, test262 48 954 / 48 974 (375 s), construirea pentru nucleu merge, `tools/build.sh` 0, QEMU `web` TRECE (86). Nimic pentru placă.
- **2027-01-01 ~16:15 RO** — sesiune programată (pornită 15:35), fără Adrian (regula 5b). `am_treaba` = TREABA (pasul din semn: CI). Decizia 15:35: Adrian plecat până pe 5 ian (nimeni nu atinge TUF / stația; pe stick doar `cc24ac5`). **CI roșu pe `807e2da`** (rularea 53140567964, `stick`: `verifica-rand.py` nu mai compila copia lui `allowed`, lipsea `antrenare_pe_stick::is_last`) → **P6-752 `6fe92be`** (copiază și `is_last` + `LAST_MODEL`; pasul CI rulat aici trece). **P6-739 `5522dd2`:** `antrenare verifica-pachet … --reteta 0` primește rețeta 0 (fără bucăți, K 1 în rețetă și în antet) pentru rândul nopții fără `--faza-bucati`, cu `--adunare-fara-acc`; fără opțiune tot rețeta 1; antet K 4 la rețeta 0 = refuz limpede. QEMU `verifica-pachet` (38), `auto-lista-noaptea-1`, `aduna-pachet` TREC. Nimic pentru placă.
- **2027-01-01 ~14:50 RO** — sesiune programată (pornită 14:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA `e25-revizie-os` trecerea 87 (RO87-1, mărunt, sigur). CI: `3080416` încă în lucru, niciun roșu nou. **P6-751 `807e2da` [candidat] (RO87-1):** `ultimul` / `ultimul-513` nu mai iau punctul oprit la capătul fazei pe bucăți drept rulare terminată (`last_model` întreabă `run_end`, ca `punct-nou`) → „nu e terminata (…; oprit: faza pe bucati incheiata)”, nimic pe stick, fără sfatul `antrenare model-513`. Diff-ul revizorului neschimbat; proba lui pe `a938bad2`: azi 1 greșit din 6, reparat 0. QEMU `antrenare-model-pe-stick-ultimul-faza` (nou), `-ultimul`, `antrenare-model-pe-stick` TREC.
- **2027-01-01 ~13:48 RO** — sesiune programată (pornită 13:35), fără Adrian (regula 5b). `am_treaba` = TREABA (nota C-221 12:58 e pentru laborator; pasul din semn: CI pe `a938bad`, încă în coadă → nu e de lucru). **P6-750 `3080416` (RO84-5):** în fereastra de chat, Ctrl+L în mijlocul unei îndreptări nu mai deschide lista (alt model închidea fereastra și pierdea textul): „întâi termină îndreptarea”; la închidere un rând cu câte răspunsuri au rămas nehotărâte. QEMU `kronos-fereastra` TRECE (73). Nimic pentru placă (fără `[candidat]`).
- **2027-01-01 ~12:58 RO** — sesiune programată (pornită 12:35), fără Adrian (regula 5b). `am_treaba` = TREABA: pasul din semn (CI pe `4fcdc9a`). CI: **roșu pe `4553a97`** (rularea 53107955028, `teste-19`, `telecomanda-cec3`), `4fcdc9a` în lucru.
  **P6-749 `28a89ec`:** cauza = cursă în probă: clientul trimitea `gata` și închidea imediat, cu cadre necitite → resetare, iar OS-ul vedea uneori trimiterea căzută înainte să citească `gata` („clientul nu mai primeste”; textele se caută în ordine, 4 din 15 lipsă). Acum proba citește până închide OS-ul; nucleul neschimbat; QEMU `telecomanda-cec3` TRECE ×2. **P6-737 `a938bad` [candidat]:** `antrenare model-pe-stick ultimul` (sau `ultimul-513`) copiază doar modelul ultimei rulări terminate (după semnătura punctului), și din lista automată; QEMU `antrenare-model-pe-stick-ultimul` (nou), `antrenare-model-pe-stick`, `auto-agent-scurt` TREC.
- **2027-01-01 ~11:55 RO** — sesiune programată (pornită 11:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA `e25-revizie-os` trecerea 86 (P6-743…747 sigure; **RO86-1 blocaj**). CI: fără roșu (`3f136f0` în lucru).
  **P6-748 `4fcdc9a` [candidat], în `main` (RO86-1):** de la P6-746 un stick cu rest greșit în CSW nu se mai putea citi deloc, iar un pachet scurt cu CSW 0 trecea nevăzut. Acum verdictul `READ(10)` / `WRITE(10)` se ia după octeții mutați de controler (TRB Transfer Length): etapă căzută / scurtă = eroare; tot mutat dar rest spus de stick = date întregi, un rând în jurnal pe pornire. Diff-ul revizorului neschimbat. QEMU `usb-disk` (9 cazuri), `fat-mare`, `antrenare-model-pe-stick` TREC. CERERE DE PROBĂ în hub.
- **2027-01-01 ~09:58 RO** — sesiune programată (pornită 09:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA Navigator 94 (`stare/navigator.md`, sesiunea 97), nota C-205 09:21 (WINDOWS OCUPAT: proba noaptea-2 pe `cand-908k` — nu ating stația), pasul din semn (P6-741, așteaptă cifra de pe stație). CI: `c4f908a` anulat, `4553a97` / `3fd472b` în coadă.
  **P6-747 `3fd472b`, în `main`:** predările Navigator 92–94 (nu fuseseră aduse; hub `e491c629d`) — `cyber_js` la octet, 12 fișiere (`split` ține minte bucățile, regex, `Closure` cu nume); construire nucleu, `js` 81 + `pagina` 260 verzi, test262 48 954 / 48 974 (270 s); `tools/build.sh` 0, QEMU `web` TRECE (86). Nimic pentru placă.
- **2027-01-01 ~09:10 RO** — sesiune programată (pornită 08:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA `e25-revizie-os` trecerea 85 (P6-740 / P6-742 sigure; RO85-1; RO84-1/2/3 se aplică pe `8cdea601`), nota C-221 08:03 (studiul lui Adrian, de citit), PREDAREA `cyber-gpu` C-221 D (P-1, doar citire). CI: rulările se anulează una pe alta (concurența); `c4f908a` în lucru.
  **P6-743 `f10a641` [candidat]** (RO84-2): după un NU al lui `punct-deoparte`, rândul care citește pachetul nu rulează cât timp e un `punct.ck` pe disc; QEMU `auto-lista-noaptea-2-copie-nu` (nou, PICĂ fără reparație), `auto-lista-noaptea-1`, `-fara-loc` TREC. **P6-744 `28bdcec`** (RO84-1 + RO84-3): hotărârile din fereastra de chat merg lângă originalul lor (și după miezul nopții), „scoate” scrie `Răspuns:` gol; `kronos-fereastra` TRECE (71). **P6-746 `c4f908a` [candidat]** (RO85-1): restul din CSW la `READ(10)` / `WRITE(10)` = eroare; `usb-disk`, `fat-mare`, `antrenare-model-pe-stick` TREC. Nimic pentru placă. P6-745 (P-1, `pcie_sizes`) în coadă.
- **2027-01-01 ~07:58 RO** — sesiune programată (pornită 07:35), fără Adrian (regula 5b). `am_treaba` = TREABA: pasul din semn (P6-742). CI: `c2050f7` anulat (înlocuit de rularea lui `88e72e5`); ultima verde `3e33d25`.
  **P6-742 `88e72e5` [candidat], în `main` (C-221 (B), restul):** cauza tăcerii 04:19–05:21 = `agent veghe` pornea doar înaintea unui `test-placa` / `lucrare` / `run kronos`, iar lista scurtă (`punct-513`, `model-pe-stick 193803`, `punct-513`, `ore-max 1`) nu avea niciunul. Acum pornește de la primul rând al oricărei liste cu `ore-max`. `model-pe-stick` scrie rânduri `pe parcurs` (începutul fiecărui model, la 64 MiB scriși / recitiți, viteza, „îl compar” la un model deja pe stick). QEMU: `auto-agent-scurt` (nou), `antrenare-model-pe-stick(-mare)`, `auto-agent`, `auto-lista-noaptea-1` TREC. CERERE DE PROBĂ în hub.
- **2027-01-01 ~07:05 RO** — sesiune programată (pornită 06:35), fără Adrian (regula 5b). `am_treaba` = TREABA: notele C-221 05:47 (pentru `cyber-gpu`) și C-216 06:32 (pentru Kronos), PREDAREA `cyber-gpu` C-221 (D) (hârtie, pentru centru), pasul din semn: C-221 (B). CI verde pe `3e33d25`.
  **P6-740 `c2050f7` [candidat], în `main` (C-221 (B)):** cauza celor 137 KB/s = fiecare WRITE(10) ducea 4 KiB (~132.000 de comenzi × ~28 ms pentru 505 MiB = ~3.700 s, exact cifra). `usb scriere mare|mica` (64 KiB pe comandă, **oprită implicit**, D-013), `model-pe-stick` câte 4 MiB cu viteza scrierii / recitirii și comenzile în rând, `usb timp` cu KiB și viteză, `usb …` pe lista albă. QEMU: 4 MiB = 1.048 → 88 de comenzi, aceiași octeți (și în Linux); `fat-mare`, `antrenare-model-pe-stick`, `antrenare-model-pe-stick-mare` (nou), `usb-disk`, `stick-complet`, `auto-lista-noaptea-1` TREC. CERERE DE PROBĂ în hub (după noaptea 2). Restul lui (B): P6-741 (discul), P6-742 (turele live).
- **2027-01-01 ~06:05 RO** — sesiune programată (pornită 05:35), fără Adrian (regula 5b). `am_treaba` = TREABA: predarea `e25-revizie-motor` (RETETA-N2), RO84 (`e25-revizie-os`), notele C-205 / C-216 05:26, C-221 nouă. CI verde pe `3e33d25`.
  **P6-738 (doar documente):** greșeala mea din P6-736 — varianta B (rețeta 0 + fără `acc`) e REFUZATĂ pe `cc24ac5` (`noapte.rs` r. 484, K r. 475); `sim-n2` rulat din nou, identic. Lista bună: **A-scurt** (rețeta 1, `minute_bucati` > 0, K 4), hub `LISTA-NOAPTEA-2-CONTINUARE.txt` `cd0e7b02…251c` (PRIMIT), proba 200 opțională `746a7461…`, `model-pe-stick` după noapte cu `ore-max 2`. Nimic pentru placă.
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
- **Acum (1 ian 19:55):** P6-756 (RO55-1) gata. De urmărit: CI pe `9cd1cda` (acoperă `e1ed212`). Adrian plecat până pe 5 ian: nimic pe stație / TUF. Apoi P6-741 (discul: cifra de pe stație, după 5 ian), noaptea 3 (varianta B pe un candidat cu P6-739 + P6-754); din lista revizorului rămân RO55-2 (probabil), RO77-2, RO79-3, RO83-1.
- **Acum (1 ian 18:55):** P6-755 (mărunt B) gata; R31-1 bifat. De urmărit: CI pe `e1ed212` (acoperă tot de la `807e2da`). Adrian plecat până pe 5 ian: nimic pe stație / TUF. Apoi P6-741 (discul: cifra de pe stație, după 5 ian), noaptea 3 (varianta B pe un candidat cu P6-739 + P6-754); din lista revizorului rămân RO55-1 / RO55-2 (probabil), RO77-2, RO79-3, RO83-1 (RO84-4 e reparat în `main`).
- **Acum (1 ian 17:55):** P6-754 (RO88-1) gata. De urmărit: CI pe `51fc3c5` (acoperă tot de la `807e2da`). Adrian plecat până pe 5 ian: nimic pe stație / TUF. Apoi P6-741 (discul: cifra de pe stație, după 5 ian), noaptea 3 (varianta B: `verifica-pachet … --reteta 0` + rândul fără `--faza-bucati` cu `--adunare-fara-acc`, pe un candidat cu P6-739 și P6-754); din lista revizorului rămân RO84-4 / RO55-1 / RO55-2 (probabil), RO77-2, RO79-3, mărunt B din T86, RO83-1.
- **Acum (1 ian 16:15):** P6-752 (CI) și P6-739 gata. De urmărit: CI pe `5522dd2` (acoperă și `807e2da`). Adrian plecat până pe 5 ian: nimic pe stație / TUF. Apoi P6-741 (discul: cifra de pe stație, după 5 ian), noaptea 3 (varianta B: `verifica-pachet … --reteta 0` + rândul fără `--faza-bucati` cu `--adunare-fara-acc`, pe un candidat cu P6-739); din lista revizorului rămân RO84-4 / RO55-1 / RO55-2 (probabil), RO77-2, RO79-3; R31-1 (`punct-nou` pe un punct neterminat).
- **Acum (1 ian 14:50):** P6-751 (RO87-1) gata. De urmărit: CI pe `3080416` și `807e2da`, `cand-…` pe TUF; noaptea 2 rulează până ~22:10 (nu ating stația). Apoi P6-741 (discul: cifra de pe stație întâi, după noaptea 2), P6-739 (noaptea 3); din lista revizorului rămân RO84-4 / RO55-1 / RO55-2 (probabil), RO77-2, RO79-3.
- **Acum (1 ian 13:48):** P6-750 (RO84-5) gata. De urmărit: CI pe `a938bad` și `3080416`, `cand-…` pe TUF; noaptea 2 rulează până ~22:10 (nu ating stația). Apoi P6-741 (discul: cifra de pe stație întâi, după noaptea 2), P6-739 (noaptea 3); din lista revizorului rămân RO84-4 / RO55-1 / RO55-2 (probabil), RO77-2, RO79-3.
- **Acum (1 ian 12:58):** P6-749 (CI) și P6-737 gata. De urmărit: CI pe `a938bad` (acoperă `28a89ec` / `4fcdc9a`), `cand-…` pe TUF; noaptea 2 rulează (nu ating stația). Apoi P6-741 (discul: cifra de pe stație întâi), P6-739 (noaptea 3), RO84-5.
- **Acum (1 ian 11:05):** P6-745 gata. De urmărit: CI pe `3f136f0`, `cand-…` pe TUF; noaptea 2 rulează (nu ating stația). Apoi P6-741 (discul: cifra de pe stație întâi), P6-737, P6-739 (noaptea 3), RO84-5.
- **Acum (1 ian 09:58):** P6-747 gata. De urmărit: CI pe `3fd472b`, `cand-…` pe TUF; noaptea 2 rulează (C-205, WINDOWS OCUPAT). Apoi P6-745 (P-1 `pcie_sizes`, cere `gpu-pci` `9478559`), P6-741 (discul: cifra de pe stație întâi), P6-737, P6-739 (noaptea 3), RO84-5.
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
- Probele paginii telecomenzii (`telecomanda/simulator/proba_*.py --os <repo>`) cer un `tools/build.sh` simplu după `tools/test.sh`: un scenariu lasă în `build/disk.img` discul lui (cu `/kronos`) și `mmd ::/kronos` pică.
- Fiecare sesiune cloud nouă: `tools/env-check.sh --install` întâi.
- **Un push al cărui ULTIM commit are `[skip ci]` nu pornește CI-ul deloc** (nici pentru commit-urile de cod din el): împinge
  codul separat sau pornește CI-ul la cerere (`.../dispatches -f ref=main -f 'inputs[treapta]=oficiala' -F 'inputs[release]=false'`).
- Un rând nou `test-placa …` pentru placă se scrie **întreg, între backticks, în prima intrare din „Ultima sesiune”**:
  CI-ul și `tools/candidat.sh` îl verifică de acolo (`tools/verifica-rand.py --din docs/STATE.md --ultima-sesiune`, P6-256).
- Detaliile tehnice despre scenarii, servere de test, porturi, discul de test: `docs/NOTITE-TESTE.md`.
- Nu edita `tools/test.sh` cât rulează un test; nu rula două `tools/test.sh` deodată (porturi fixe).
- Hub-ul se clonează direct: `https://github.com/Adriancu91/Cyber-hub` (C mare).
