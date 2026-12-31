Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.
# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-31 ~16:00 RO** — sesiune programată (pornită 15:35), fără Adrian (regula 5b). `am_treaba` = TREABA: notele C-205 (WINDOWS OCUPAT 14:47, noaptea 1 pornită pe `cc24ac5` cu `ore-max` 13) și C-216 (toate patru închise) — doar de știut; de lucru: PREDAREA telecomenzii T1-h. CI fără roșu (rulări anulate de concurență; `ec4321f` în coadă).
  **P6-728 `ec4321f`, în `main`:** `T1h-mutare.diff` (336af558…) aplicat neschimbat — fereastra trasă vine la telecomandă ca o mutare (`SHOWN` în `ui/server.rs`, `moved()` în `telecomanda_cadre.rs`); un cadru al trasului ~900 o. în loc de ~9.600. QEMU `telecomanda-intrari` (14, pas nou „fereastra trasa vine ca o mutare”), `telecomanda-cec3` (15), `windows` (6) TREC; `proba_t1h.py --mutare`: Y1–Y4, Y7, X6 DA (mediana 898 / 469 o.). Nimic pentru placă.
- **2026-12-31 ~15:00 RO** — sesiune programată (pornită 14:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDĂRILE `e25-revizie-os` (RO79-2, RO79-3) și `e25-revizie-motor` (R79-1, `LISTA-N1-5a8c6d76.md` §3). CI fără roșu (`c7e78b4` în lucru).
  **P6-727 `2f91dd1` (doar documente, niciun cod):** hub `LISTA-NOAPTEA-1-PACHET-NOU.md` §4 (b) are acum tabelul panelor: o pană în rândul 1 înaintea primului punct NU se reia → din nou lista nopții 1 (nu (c), care ar fi REFUZAT fără acord); R79-1 (`.nou` rămas după o pană în copie → noaptea oprită până la o ștergere cu „da”-ul lui Adrian); acordul nefolosit; RO79-3; `ore-max` 12 / 13 lăsat centrului. Citit în cod pe `cc24ac5`. Lista `.txt` neschimbată (`5a8c6d76…`). `docs/LISTA-NOPTII.md` §8: paragraful P6-727.
- **2026-12-31 ~14:25 RO** — sesiune pornită de centru (Adrian 13:49 „Da pornește acum”, doar pentru listă), fără Adrian în sesiune (regula 5b). `am_treaba` = TREABA: C-216 nota 13:44 (2). CI fără roșu (`c7e78b4` în coadă).
  **P6-726 (doar documente, niciun cod):** hub `integrare/cyber-universe/C-216/LISTA-NOAPTEA-1-PACHET-NOU.txt` (795 o., `5a8c6d76…d201`, pe `cc24ac5`) + `.md`: copia 117.064 = `antrenare punct-deoparte` → `/disk/antrenare/deoparte/punct-513-pas117064.ck`, verificată prin suma `20a67755…1c8c` la `punct-513` și la `GATA`; noaptea a doua: buget atins → notele; pană → `reia 2`; tăiere `ore-max` → `LISTA-NOAPTEA-2-RELUARE.txt` (743 o., `f9f48844…bcbd`, fără `punct-deoparte` / `punct-nou`).
  `verifica-rand.py` 7 / 7 PRIMIT (cc24ac5 și main); QEMU `auto-lista-noaptea-1` (21), `auto-lista-pachet-bucati` (10) TREC.
- **2026-12-31 ~13:05 RO** — sesiune programată (pornită 12:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA `e25-revizie-motor` sesiunea 78 (`P200-RAPORT.md`: R78-1, R78-3, §1). CI fără roșu (rulări anulate de concurență / în coadă).
  **P6-725 `c7e78b4`, în `main`:** `docs/LISTA-NOPTII.md` §8 — exemplul listei nopții 1 cu `--pasi-513 196607` (= `ferestre.pasi`; cu 170000 noaptea s-ar opri la ~478 min din 625, cu rata la ~94 % din vârf, fără nicio eroare) și `ore-max 12` (625 min + ~50 min de puncte + ~15 min); cele două refuzuri diferite din 31 dec explicate; R78-3 (paza „pași pe oră” nu vede rândurile listei) în document și ca notă la `watch_limits` (doar comentariu). `verifica-rand.py` PRIMIT; construire; QEMU `auto-lista-noaptea-1` TRECE (21). Nimic pentru placă.
  **Fișierele lui Kronos** (`integrare/kronos/C-216/pachet_linia_noua/`, `reteta.json` `2e86d0a4…` + `index.json` `e54b86c8…`): BUN, 0 refuzuri pe ambele citiri ale OS-ului (proba `sim-p78` a revizorului refăcută pe `main`, ieșirea la octet); scris în hub `CAMPURI-RETETA.md` §4.
  `avertizare/` (T2-c) NU legat: predarea spune „nu înaintea C-205 / C-210” (amândouă deschise) și `stare/telecomanda.md` așteaptă centrul pentru cine leagă (OS sau `e25-integrator`).
- **2026-12-31 ~12:40 RO** — sesiune programată (pornită 11:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA `e25-revizie-os` T78 (RO78-1) și PREDĂRILE telecomenzii T2-g / T3-c. CI fără roșu (rulări anulate de concurență / în coadă).
  **P6-721 `f62e7ea` [candidat], în `main`:** RO78-1 — un câmp lipsă din `argumente` nu mai e numit de două ori în `verifica-pachet` (biblioteca scrie doar cheia, `lipseste straturi`); diff-ul revizorului neschimbat + pachet de test `fara-straturi` (`REFUZAT: 3 motive`, fără reparație 4). QEMU `verifica-pachet` (30), `aduna-pachet` TREC. Nimic nou pentru placă; poate ține locul lui `a50ee5f`.
  **P6-722 `7d2dce0`:** `T2g-asteptare.diff` — `ui::wait_event` nu mai pierde trezirea când lacătul ferestrelor e luat. **P6-723 `343cc7a`:** `T2g-rotita.diff` — rotița de la telecomandă (`r` → `push_wheel`, `SAL ` spune `rotita`). **P6-724 `027f6cf`:** `T3c-meniu.diff` — meniul Start peste ferestre (Esc închide meniul), bara până la marginea de jos, `taskbar` op 2. QEMU `telecomanda-intrari`, `telecomanda-cec3`, `kronos-fereastra`, `desktop`, `windows`, `appwindow`, `lansator` TREC; `proba_t2g.py` și `proba_t3c.py --meniu` OK. Nimic pentru placă.
  Rămase de la telecomandă: `avertizare/` (T2-c, nota `T2c-` / `T2d-cyber-universe.md`), `schimb/` T1-d, `legari/`, `plafon/` — nelegate.
- **2026-12-31 ~11:20 RO** — sesiune programată (pornită 10:35), fără Adrian (regula 5b). `am_treaba` = TREABA: nota centrului la C-216 din 31 dec 09:54 (2) (proba de 200 de pași pe pachetul nou n-a rulat: `reteta.json` al lui Kronos fără `argumente` / `comanda_windows`), PREDAREA Navigator 90. CI fără roșu (rulări în coadă).
  **P6-719 `a50ee5f` [candidat], în `main`:** `verifica-pachet` (și `aduna-pachet`) numește TOATE câmpurile lipsă din `reteta.json` deodată (`RECIPE_FIELDS`; un obiect lipsă o dată, cu cheile lui; apoi un rând cu toate) — biblioteca se oprea la primul. Verdictul neschimbat; `pachet_kronos/` neatins. QEMU `verifica-pachet` (pas nou `fara-campuri`: 3 câmpuri + rândul, `REFUZAT: 4 motive`), `aduna-pachet`, `auto-lista-noaptea-1` TREC.
  **Hub `integrare/cyber-universe/C-216/CAMPURI-RETETA.md`:** lista întreagă (lista Kronos S264 §2 = întreagă), regulile de valori (fără `\`, fără spații în valori, cuvintele primite), cifrele pentru `linia_noua_16x768`, răspunsul despre ceas (secunde reale + ale punctului, fără scrierea punctelor). Fișierele lui Kronos (`integrare/kronos/C-216/pachet_linia_noua/`) încă nu sunt în hub → verificarea lor: sesiunea care le găsește.
  **P6-720 `6cf3668`, în `main`:** PREDAREA Navigator 90 — `cyber_pagina` la octet (16 fișiere); construire nucleu, 260 de teste verzi.
- **2026-12-31 ~09:10 RO** — sesiune programată (pornită 08:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDĂRILE `e25-revizie-os` T77 (RO77-1) și `e25-revizie-motor` P717 (R77-1; P6-717 „sigur”). CI fără roșu (`cc24ac5` în lucru).
  **P6-718 `82ebfc8` [candidat], în `main`:** o copie de pachet a listei care nu se încheie cu `GATA` / `DEJA PE DISC` (sau un rând de copie refuzat de listă) oprește rândurile care citesc pachetul și acordul `punct-nou`, ca un `verifica-pachet` refuzat (diff-ul revizorului + refuzul listei albe). QEMU nou `auto-lista-copie-refuzata` (prima variantă a arătat chiar pericolul: rândul plăcii a rulat pe pachetul vechi și acordul s-a scris), `auto-lista-pachet-bucati`, `auto-lista-noaptea-1`, `-alt-pachet`, `auto-lista-ordine`, `antrenare-copiaza-pachet` TREC. `LISTA-NOPTII.md` §8: blocul cu nume (R77-1). Nimic pentru placă. `82ebfc8` = `cc24ac5` + P6-718: poate ține locul lui `cc24ac5` la proba de 200 de pași (centrul alege).
- **2026-12-31 ~08:45 RO** — sesiune programată (pornită 07:35), fără Adrian (regula 5b). `am_treaba` = TREABA: nota centrului la C-216 din 31 dec 07:17 (2). CI fără roșu (rulări în coadă / anulate de concurență).
  **P6-717 `cc24ac5` [candidat], în `main`:** `copiaza-pachet` primește bucățile șirului trecute și în `SHA256SUMS` (forma pe care o cere `verifica-pachet`; înainte REFUZAT „are numele unui fisier al pachetului”). QEMU nou `auto-lista-pachet-bucati` (PICĂ fără reparație), `antrenare-copiaza-pachet`, `auto-lista-noaptea-1`, `verifica-pachet` TREC.
  **Lista finală a probei de 200 de pași:** hub `integrare/cyber-universe/C-216/LISTA-PROBA-200-PACHET-NOU.txt` (`54262ede…fb54`): `copiaza-pachet linia_noua_16x768` + `verifica-pachet linia_noua_16x768 --forma 16x768` (pe stick: pe `/disk/antrenare/pachet` stă `bucata_00027.bin` de la S218 → acolo REFUZ). Cere un candidat cu P6-717. W2 de pe disc ≠ `wikipedia-ro-w2` al rețetei → toate bucățile (și cele 5 W2) vin cu pachetul; ~1,41 GiB. `FORMAT.md` rămâne în sume (copia îl cere). Următorul pas: candidatul lui `cc24ac5`; `LISTA-NOPTII.md` §8 are paragraful P6-717 pentru noaptea 1.
- **2026-12-31 ~06:00 RO** — sesiune programată (pornită 05:35), fără Adrian (regula 5b). `am_treaba` = TREABA: PREDAREA `e25-revizie-os` T76 (P6-713 = T75, P6-714 „sigur”; RO76-1 reparat, RO76-2 de știut). CI fără roșu.
  **P6-716 `ea66529`, în `main`:** RO76-1 — rotița USB nu se mai oprește după 64 de trepte la o derulare lungă cu mouse-ul nemișcat (diff-ul revizorului neschimbat; fantoma tot se oprește). QEMU `usb-mouse`, `mouse`, `usb-hotplug` TREC. Atinge `drivers/` doar la mouse; nimic pentru placă. Numele pachetului de la Kronos tot lipsește.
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
- **Acum (31 dec 16:00):** P6-728 (T1-h) gata în `main`. Noaptea 1 rulează (centrul, de la 14:47, `cc24ac5`); nimic de făcut pentru ea aici. Următorul: textul „ATENTIE … 12 x 768” din `verifica-pachet` (de găsit rândul: hub `CAMPURI-RETETA.md` §4); `--mareste-20` (+ R73) după candidatul de 5 ian; `avertizare/` (T2-c).
- **Acum (31 dec 15:00):** P6-727 (RO79-2 / R79-1 în §4 al listei nopții 1) gata; lista `.txt` neschimbată. Aștept tot centrul: reviziile pe listă, `ore-max` 12 sau 13, „da”-ul pornirii. Următorul: predarea telecomenzii T1-h; textul „ATENTIE … 12 x 768” din `verifica-pachet` după pornire; `--mareste-20` (+ R73) după candidatul de 5 ian.
- **Acum (31 dec 14:25):** P6-726 (lista nopții 1 + reluarea) gata; așteaptă reviziile, verdictul Cyber-GPU, Kronos și „da”-ul lui Adrian. Următorul: predarea telecomenzii T1-h (`T1h-mutare.diff`); textul vechi „ATENTIE … 12 x 768” din `verifica-pachet` DUPĂ pornire; `--mareste-20` (+ R73) după candidatul de 5 ian.
- **Acum (31 dec 13:05):** P6-725 (R78-1 / R78-2 / R78-3 în `LISTA-NOPTII.md` §8) gata. Următorul: repetarea probei pe pachetul nou (centrul alege candidatul; fișierele lui Kronos dau BUN pe procesor, revizorul §2); `avertizare/` (T2-c) după C-205 / C-210 și răspunsul centrului „cine leagă”; `--mareste-20` (+ R73) după candidatul de 5 ian.
- **Acum (31 dec 12:40):** P6-721 … P6-724 gata. Următorul: verificarea `reteta.json` + `index.json` ale lui Kronos când apar în hub `integrare/kronos/C-216/pachet_linia_noua/` (`CAMPURI-RETETA.md` §4); predarea telecomenzii `avertizare/` (T2-c); `--mareste-20` (+ R73) după candidatul de 5 ian.
- **Acum (31 dec 06:00):** P6-716 (RO76-1) gata. Următorul: numele pachetului de la Kronos (nota 20:31 (4)) → lista finală (+ `copiaza-pachet` înaintea verificării, suma nouă); `--mareste-20` (+ R73) după candidatul de 5 ian.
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
