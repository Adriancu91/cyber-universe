Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/STATE.md` (copia întreagă, 3 547 de rânduri); sesiunile, pe luni: `docs/jurnal/`.

# Starea proiectului

> Se rescrie la finalul FIECĂREI sesiuni, **cel mult 150 de rânduri**. Ce s-a făcut în sesiune se adaugă în
> `docs/jurnal/AAAA-LL.md` (cele mai noi sus), nu aici. Notițele despre teste și mediu: `docs/NOTITE-TESTE.md`.

## Ultima sesiune
- **2026-12-08 12:35 – ~13:45 RO** — prima sesiune după repornirea din ședința C-190 (`REPORNIT: cyber-universe` 12:05).
  Făcută **doar curățenia C-191** (nimic nu s-a șters, fără cod, fără Release): copiile întregi în `docs/arhiva/2026-12-08/`,
  `STATE.md` scurt, istoria în `docs/jurnal/2026-10|11|12.md`, `TASKS.md` = „Coada” + deschise + tabelul fazelor,
  `BLOCKERS.md` doar cele active, `CLAUDE.md` și `SCHEDULE.md` la zi, `docs/RAMURI.md` (inventarul ramurilor),
  `docs/NOTITE-TESTE.md`. În hub: `stare/cyber-universe.md` scurt, F2 / F4 și jurnalul din oct–nov în arhivă.
- **Oprire după curățenie (C-191):** sesiunile următoare **nu iau coada** până nu scrie centrul `verificat` la C-191 în
  `COMENZI.md` din hub. Până atunci: doar CI roșu pe `main` (dacă apare) sau o comandă nouă pentru `cyber-universe`.

## Unde suntem (8 dec 2026)
- `main` se construiește; **CI 631 verde** (42 / 42 joburi); ultimul Release **`os-631`** (`91cdc64`).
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
  `wip/tuf-navigator-n2` a laboratorului TUF (o unim după `PREDARE → cyber-universe`). Inventarul tuturor: `docs/RAMURI.md`.

## Următoarea sarcină
- **Acum: nimic** — aștept `verificat` de la centru la C-191.
- După `verificat`: **Coada** din `docs/TASKS.md`, de sus în jos. Prima e **Q-2 `--pasi-513 N`**: rândul `--date-reale`
  are azi fix 10 pași (oracolul S141; `real_batches_513` refuză altceva); cu `--pasi-513 N` (martor față de F7 în același
  rând, aceleași poziții pentru pașii 1–10) se pot 500–2 000 de pași pe variantă (~70 ms pe pas, în fereastra de 600 s,
  1 800 s cu `--viteza-1800`). Apoi rândurile pachetului F7 (proba de cauză, proba lungă, lot 12). ~1 sesiune + 1 CI.

## Ce aștept de la alții
- **Centrul:** `verificat` la C-191; proba pe placă a rândurilor (doar centrul le pornește).
- **Cyber-GPU:** cauza abaterii F7 (C-192 nr. 2) → PREDARE dacă schimbă ceva.
- **Laboratorul TUF:** `PREDARE → cyber-universe` pentru N2 (C-193 nr. 2).
- **Adrian (la vizita de diseară, 8 dec 18–19, SG-9):** formatarea SSD-ului SATA (C-188), proba paznicului (P6-351),
  ecranul la distanță ~30 min (C-189), `cpu proba-rezervare 500` (P6-388). Le pornește centrul, cu el de față.

## Reguli de lucru care contează la fiecare sesiune
- Release-ul se numește după numărul rulării CI (`os-631` = rularea 631), nu după numărul sesiunii.
- Un push nou în `main` anulează CI-ul în lucru (concurență) — nu împinge pe `main` cât aștepți un Release, decât dacă vrei
  Release-ul nou în locul lui. Commit-urile doar de documente: `[skip ci]`; o unire de ramură: ultimul commit fără `[skip ci]`.
- Un rând nou pentru placă se verifică întâi cu `tools/verifica-rand.py`; **un singur lucru nou pe Release și pe probă**
  (`REGULI.md` §6 din hub; pachetele de măsurători au regulile lor).
- `test-placa` are zeci de opțiuni în ordine fixă; rândurile întregi de probă sunt în `docs/jurnal/2026-12.md`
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
