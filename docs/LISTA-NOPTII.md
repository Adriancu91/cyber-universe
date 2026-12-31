# LISTA-NOPTII — prima noapte de 16 straturi (C-210, nota centrului 28 dec 14:58 (2))

Scris de sesiunea OS, 28 dec 2026, pe `main` `1819610` (cu P6-645 T46-2, P6-647 T47-3, P6-648 ZERO-ACC, P6-652 P-A, P6-654 Z4-2,
P6-656 T51-1, P6-657). Pentru centru și cele două revizii. **Ce hotărăște Adrian pe 3 ianuarie:** varianta A (punctul 117.064 păstrat
întreg, deoparte) sau varianta B (doar acordul: m și v ale punctului 117.064 se pierd; modelul și copia 88.000 rămân). Cifrele
`ceas` / `ore-max` / `reia` le pune centrul (aici: exemplul).

Toate rândurile de mai jos: `tools/verifica-rand.py` → **PRIMIT** (codul lui `ciclu.rs` / `auto.rs` din `1819610`).

## 1. Rândul nopții (același în ambele variante, scris de DOUĂ ori: întâi faza pe bucăți, apoi faza pe simboluri)
```
test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250
```
Dacă pachetul liniei noi are deja 16 straturi (nu 12 crescut la 16), `--mareste-16` iese din rând (P6-656: verificarea lotului se face
atunci pe forma pachetului); restul rămâne.

## 2. Varianta A — punctul 117.064 pus întreg deoparte
```
ceas 30
ore-max 10
reia 2
antrenare punct-513
antrenare punct-deoparte
antrenare punct-nou 117064
<rândul nopții>
<rândul nopții>
antrenare punct-513
antrenare model-pe-stick
```
## 3. Varianta B — doar acordul
Aceeași listă fără `antrenare punct-deoparte`.

## 4. Ce rânduri se așteaptă (scrise înainte; din cererile de probă deja în `stare/cyber-universe.md`)
| Unde | Rândul așteptat | De la |
|---|---|---|
| `antrenare punct-513` (întâi) | `punct.ck`: pasul 117064, 12 straturi, semnătura nopții 2; `proba:` = `punct-proba.ck` al ultimei probe | P6-626 |
| `antrenare punct-deoparte` (doar A) | copia întreagă `/disk/antrenare/deoparte/punct-513-pas117064.ck`, aceeași sumă ca `punct.ck` | P6-627 |
| `antrenare punct-deoparte` spune `NU` (doar A; de ex. un `.nou` rămas de la o copie tăiată) | `antrenare punct-nou: REFUZAT (T54-1)`, apoi rândul nopții `REFUZAT … (T46-2)`, nimic trimis, `punct.ck` neatins — A nu mai devine B pe tăcute; după ce omul vede de ce, lista se pornește din nou | P6-661 (e25 T54-1) |
| `antrenare punct-nou 117064` | `ACORD scris … pasul 117064` | P6-623 / T47-3 |
| rândul 1, pornirea | `randul cere faza pe bucati …; acum: faza pe BUCATI`; `acordul listei (antrenare punct-nou) … folosit` (fără acord: `REFUZAT … (T46-2)`, nimic trimis) | P6-645 |
| rândul 1, poarta | `poarta pe ambele faze (P-A, P6-652)`: simboluri `INCAPE (marja 1035 ± 40 MiB)`, bucăți INCAPE, cea mai rea = simbolurile; liber după arenă pe bucăți 4.020 ± 10 MiB | P6-652 (Cyber-GPU 530) |
| rândul 1, lotul | `lot 6 x 128 … arena 2713 MiB … socotit pe forma marita, 16 straturi (T51-1)`; la trecere `lot 6 x 512 … arena 5986 MiB`, `incap` | P6-656 (e25) |
| rândul 1, punctele | la fiecare 4.000 de pași `punct de control dupa pasul … recitit`; niciun `Z4-2: pasii se opresc aici` | P6-654 |
| rândul 1, capătul | `capatul fazei pe bucati (P6-519 pasul 3): ultimul pas pe bucati K …` (K ≈ 62.850 la ceasul de azi), punctul `faza pe bucati incheiata` | P6-519 |
| rândul 2, pornirea | `acum: faza pe SIMBOLURI, din punctul fazei pe bucati`; `trecerea la simboluri (P6-519 pasul 4): faza pe bucati incheiata dupa pasul K …`; poarta P6-632 `6182 MiB -> INCAPE (marja 1.035 ± 40)` — **PF-4** (dacă nu a fost văzut înainte în proba P6-657) | Cyber-GPU 535 |
| rândul 2, capătul | `oprirea la buget (P6-435 f)` după ultimul pas din buget; modelul `model_513_pas_<N>.kgr` scris în `/disk/antrenare/punct-513/` | P6-435 |
| a doua pornire a listei (după `ore-max`) | `antrenare punct-nou 117064` → `REFUZAT: pasul numit 117064 nu e al punctului`; rândul își reia punctul (nu pornește de la 1) | T47-3 |
| `antrenare model-pe-stick` | modelele din `/disk/antrenare/punct-513` copiate pe stick în `/usb/kgr-din-os`, cu suma | P6-537 |

## 5. După noapte, listă separată (A5)
```
run kronos --model /disk/antrenare/punct-513/model_513_pas_<N>.kgr --note-kronos /usb/antrenare
```
(N = pasul din numele modelului scris; doar procesor.) Așteptat (QEMU P6-642): rândul `16 straturi, 12 capete, n_emb 768, context 512,
vocabular 16384`, cele 7 note, cod 0; durata ~4/3 din cea la 12 straturi (~98 min) — informativ.

## 6. Repetiția în QEMU (ce e probat și ce nu)
Bucățile listei sunt probate fiecare în QEMU, în SIMULARE pe modelul mic: `-bucati-mareste` (rândul `--faza-bucati` + `--mareste-16`,
ambele faze), `antrenare-513-punct-pazit` (acordul, T46-2 / T47-3), `-513-punct-esec` (Z4-2), `-513-lot-marit` (T51-1), `-513-bucati-garda`
(cheile pazei), `kronos-note-mare-16` (A5). **Nu e rulată încă lista întreagă de mai sus într-o singură pornire QEMU** (cu A și B):
în SIMULARE ar ține ~5–8 h fără KVM. Rămâne în coadă (`docs/TASKS.md`), de pus pe bancul TUF.
**30 dec (P6-699):** lista întreagă (varianta A) e acum rulată într-o pornire QEMU, cu rândurile plăcii prin `test-placa-sim` (lanțul
prefăcut, fără placă) — vezi §8. Antrenarea în SIMULARE a listei întregi (~5–8 h) rămâne pentru bancul TUF.

## 7. Rândul cu economia „fără `acc`” (C-216, nota centrului 29 dec 12:10) — PREGĂTIT, NU intră fără hotărârea lui Adrian (~3 ian)
Proba la bit a trecut (reluarea cu rata pe pas, `cand-886c`: M16 = V16 la bit, +434 MiB liberi). Adăugat la rândul din §1:
```
test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 170000 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --zone-comune --greutati-o-data --mareste-16 --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250 --adunare-fara-acc
```
**`verifica-rand.py` → REFUZAT** (P6-671, codul din `579ea67`): `--adunare-fara-acc` stă „fără `--faza-bucati`” (P6-663, regula Cyber-GPU C-2:
adunarea fără `acc` doar pe faza pe simboluri). Mai e o piedică: semnătura punctului primește `; fara acc`, deci rândul 2 cu cuvântul nu ar
lua punctul fazei pe bucăți scris fără el. **Azi rândul nu se poate pune în listă.** Variantele (alege centrul cu Cyber-GPU; codul abia după):
- **(a)** cuvântul primit și lângă `--faza-bucati`, dar lucrează **doar pe faza pe simboluri** (pe bucăți rămâne `acc`); la trecere,
  semnătura fazei pe bucăți fără `; fara acc` e primită de rândul cu cuvântul (`acc` nu duce nimic de la un pas la altul: micro-lotul 0 îl
  scrie întreg la fiecare pas, comentariul P6-435 g). Cere cod (`ciclu.rs` + verificarea semnăturii la trecere) + scenariu QEMU nou.
- **(b)** fără schimbare de cod: lanțul nopții rămâne ca în §1, iar economia intră abia la o linie nouă pornită direct pe simboluri.
Economia se vede doar pe placa de 8 GB ca loc liber (+434 MiB); numerele învățării sunt aceleași la bit.

## 8. Lista nopții 1 a liniei noi (P6-699; C-216 nota centrului 30 dec 15:28; hotărârile lui Adrian 30 dec 15:27)
Hotărârile care o privesc: **(7) varianta A** (punctul 117.064 copiat deoparte înainte de scriere); **16 straturi din prima** (rândul
fără `--mareste-16`, dacă pachetul liniei noi are 16 straturi; cu un pachet de 12 rămâne `--mareste-16`, ca în §1); (2) economiile și
paza de la primul pas (în rând: `--zone-comune --greutati-o-data --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250`).
Cifrele `ceas` / `ore-max` / `reia` și `--pasi-513` le pune centrul cu Kronos (§8 al ciornei lui); aici exemplul din §2.
```
ceas 30
ore-max 12
reia 2
antrenare copiaza-pachet linia_noua_16x768
antrenare verifica-pachet linia_noua_16x768 --forma 16x768
antrenare punct-513
antrenare punct-deoparte
antrenare punct-nou 117064
test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 196607 --punct-513 4000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet --faza-bucati --zone-comune --greutati-o-data --fara-zone-moarte --p-impaturit --garda-scara --garda-creste 250
<același rând>
antrenare punct-513
antrenare model-pe-stick
```
**P6-725 (PREDAREA `e25-revizie-motor` sesiunea 78, hub `echipa-25/e25-revizie-motor/P200-RAPORT.md`) — două cifre ale exemplului, schimbate:**
- **`--pasi-513 196607`, nu 170000 (R78-1; cod sigur, cifrele CALCUL ale revizorului).** 196.607 = `ferestre.pasi` al rețetei noi (625 min). Cu 170.000
  rândul se oprește la pasul 170.000, pe la minutul ~478 din 625, cu rata la ~94 % din vârf (răcirea începe la 468,75 min) — modelul ar ieși practic fără
  răcire, **și nimic nu arată greșeala**: lista GATA, doar rândul opririi spune „bugetul NU a fost atins, toti cei … pasi ceruti au rulat … randul cere mai
  multi pasi”. Un `--pasi-513` peste 196.607 e REFUZAT înainte de primul pas. La citirea raportului nopții, rândul opririi trebuie să spună „oprita la
  bugetul retetei dupa pasul …” (afară de cazul plăcii mai iuți decât ceasul, când se oprește curat după ultimul pas, cu rata aproape de 0).
  Listele de test din `tests/disk/auto-lista-noaptea-1*` păstrează 170000: acolo lanțul e prefăcut și punctul e cel al nopții 2.
- **`ore-max 12`, nu 10 (R78-2; probabil).** `ore-max` se numără de la începutul listei, iar ceasul rețetei nu numără scrierea punctelor: 625 min + ~50 min
  de puncte (~49 × ~61 s la 16 × 768) + ~15 min (copia, verificarea, rândurile `punct-*`, pornirile, `model-pe-stick`) ≈ 690 min ≈ 11,5 h. Cu 10, oprirea
  de urgență ar veni în mijlocul răcirii. Cifra finală o pun centrul și Kronos (12 sau 13).
- **De ce copia și verificarea au numit câmpuri diferite la proba din 31 dec 09:35 (§1 al raportului):** copia se încheie cu verificarea lui
  `antrenare pachet`, care caută întâi `comanda_windows`; `verifica-pachet` citește întâi `argumente`. Fiecare se oprea la primul câmp lipsă; din P6-719
  `verifica-pachet` le numește pe toate. Când cad amândouă rândurile, poarta listei (RO72-1) oprește rândul plăcii înainte să citească pachetul (pe
  `82ebfc8` / `a50ee5f` se adaugă și rândul RO77-1); nimic trimis, punctul neatins.
- **De știut (R78-3, nimic de făcut pentru noaptea 1):** paza „pași pe oră sub jumătate” (C-201 b) **nu supraveghează rândurile listei** (`board_busy`
  se ia doar pe drumul comenzii din `shell/mod.rs`); oprirea de urgență din hub merge. Dacă cineva o face să vadă lista, trebuie să-și reia socoteala la
  trecerea bucăți → simboluri (pașii pe oră scad de ~3 ori), altfel ar opri o noapte bună la ~45 min după trecere. Nota stă și în cod, la `watch_limits`
  (`shell/urgenta.rs`).
**Primul rând (P6-703; C-216 nota 30 dec 17:35 (3), RO72-1):** `antrenare verifica-pachet --forma 16x768` verifică pachetul de pe
`/disk/antrenare/pachet` (sumele, ferestrele, rețeta, startul, forma 16 × 768, vocabularul 16.384), doar pe procesor. Dacă nu spune `BUN`
(de ex. pachetul e tot de 12 straturi), rândurile listei care citesc pachetul **nu rulează** (`antrenare #513 pe placa: NU A RULAT:
pachetul noptii REFUZAT …; nimic trimis`), `punct-nou` nu scrie acordul și lista se încheie ESUAT; motivele stau în raport, rând cu
rând (`REFUZ  reteta.json: modelul e 12 x 768, noaptea cere 16 x 768`). Așteptat în primul minut: `…: BUN: pachetul se poate folosi
pentru noapte`. QEMU: `auto-lista-noaptea-1` (BUN, 8 / 8) și `auto-lista-noaptea-1-alt-pachet` (alt pachet → cele două rânduri
NU A RULAT, niciun acord, punctul neatins). „Fără `acc`”: pentru noaptea 1 rămâne (b), lista fără cuvânt (aceeași notă).
**Ordinea (P6-705, RO73-3):** `antrenare punct-nou` stă **după** `verifica-pachet`; pus înaintea lui, nucleul îl REFUZĂ (acordul s-ar scrie înaintea
verdictului și ar rămâne pe disc după un pachet refuzat), nimic scris, lista ESUAT (QEMU `auto-lista-ordine`). Un rând refuzat pentru pachet nu mai
arată întâi „PLACA VIDEO LUCREAZĂ” și `in lucru (inceput)` (RO73-2). Lista probei de 200 de pași pe pachetul nou: hub, `integrare/cyber-universe/C-216/LISTA-PROBA-200-PACHET-NOU.txt`.

**P6-717 (C-216 nota centrului 31 dec 07:17 (2)) — pachetul liniei noi vine prin listă:** primele rânduri devin `antrenare copiaza-pachet linia_noua_16x768`
și `antrenare verifica-pachet linia_noua_16x768 --forma 16x768` (verificarea dosarului **de pe stick**, după nume), apoi `punct-513`, `punct-deoparte`, `punct-nou 117064` …
Motivul: pe `/disk/antrenare/pachet` stă `bucata_00027.bin` de la S218 (copia nu șterge nimic) și biblioteca cere ca orice fișier din dosar să fie în
`SHA256SUMS` → pe disc verificarea ar spune REFUZ. Copia trece doar cu sumele aceluiași `SHA256SUMS`, deci octeții sunt aceiași. Pachetul are toate
bucățile șirului lângă el, toate în `SHA256SUMS` (și cele 5 W2: `wikipedia-ro-w2` al rețetei nu e W2-ul vechi din `/disk/antrenare/date`); din P6-717
`copiaza-pachet` le primește (înainte: REFUZAT). QEMU `auto-lista-pachet-bucati`.
**P6-718 (R77-1 / RO77-1, revizorii T77 / P717):** blocul de mai sus are acum forma cu nume (`copiaza-pachet` + `verifica-pachet <nume>`); forma fără nume
(pe disc) spune REFUZ cât timp stă acolo restul vechi. O copie care nu se încheie cu `GATA` sau `DEJA PE DISC` (sau un rând de copie refuzat de listă)
închide și ea rândurile pachetului: `auto: copia pachetului NU s-a incheiat (RO77-1)`, rândurile plăcii `NU A RULAT`, `punct-nou` fără acord — altfel, la o
dublă cădere (pachetul vechi cu `SHA256SUMS` lui rămas pe disc), ele ar fi rulat pe pachetul vechi de 12 straturi. QEMU `auto-lista-copie-refuzata`. Lista probei: hub `integrare/cyber-universe/C-216/LISTA-PROBA-200-PACHET-NOU.txt` (`54262ede…fb54`).

`tools/verifica-rand.py` pe `main` de azi: rândul fără `--mareste-16` **PRIMIT**, cel cu `--mareste-16` **PRIMIT**; același rând cu
`--adunare-fara-acc` la capăt **REFUZAT** („fără `--faza-bucati`”, P6-671). 

**Repetiția în QEMU (`auto-lista-noaptea-1`, ~25 s):** pe un disc de 160 MiB cu un `punct.ck` de forma nopții 2 (pasul 117.064 din
170.000, 12 straturi, oprit la buget; doar antetul): `punct-513` îl citește; `punct-deoparte` = GATA, copia la octet (aceeași SHA-256);
`punct-nou 117064` = ACORD pentru acest punct; cele două rânduri trec prin lista automată (lanțul prefăcut); `punct-513` de la capăt
vede copia întreagă și acordul; `model-pe-stick` = REFUZAT (în test nu e niciun model pe disc; pe stație e `model_513_pas_117064.kgr`).
`tools/after-auto-lista-noaptea-1.sh` citește discul: copia = punctul, acordul = pasul 117.064, punctul neatins, 8 / 8 rânduri o dată (cu `verifica-pachet` BUN pe pachetul de test de 2 × 16).
**Fără loc pentru copie (`auto-lista-noaptea-1-fara-loc`, discul de 38 MiB):** `punct-deoparte` = NU, `punct-nou` = REFUZAT (T54-1),
niciun acord, punctul neatins — A nu devine B pe tăcute. Pe stație copia cere ~1,1 GiB (punctul de 12 straturi, ca al lui 88.000) + 64 MiB liberi (RO72, `e25-revizie-os`).

**Ce NU arată repetiția:** pașii (lanțul e prefăcut; antrenarea în SIMULARE e probată pe bucăți în scenariile `--lungi` din §6) și
refuzul T46-2 al rândului de 16 straturi peste punctul de 12 fără acord (acela e în driver, la pornirea rândului adevărat; e în
testele de pornire, `gpu_i14.rs`).

**Întrebare (închisă de nota centrului 30 dec 17:35 (3): noaptea 1 = (b); (a) după pornire, pentru 20 de straturi):** hotărârea (2) spune „fără `acc`” de la primul pas, dar rândul nopții cu
`--faza-bucati` + `--adunare-fara-acc` e REFUZAT azi (adunarea fără `acc` doar pe faza pe simboluri, regula Cyber-GPU C-2). Variantele
din §7: (a) cod nou — cuvântul primit lângă `--faza-bucati`, lucrează doar pe faza pe simboluri (~o sesiune + QEMU); (b) noaptea 1 fără
cuvânt (economia intră la o linie pornită direct pe simboluri). Până la răspuns lista rămâne fără cuvânt (varianta mai strictă).

**P6-726 (C-216 nota centrului 31 dec 13:44 (2)) — lista de pe stick, ca fișier:** hub `integrare/cyber-universe/C-216/LISTA-NOAPTEA-1-PACHET-NOU.txt`
(795 o., `5a8c6d76…d201`) = blocul de mai sus, pe `cc24ac5`; lângă ea `.md` (copia 117.064: comanda, locul, verificarea cu suma `20a67755…1c8c`) și lista
nopții a doua după o tăiere `ore-max`: `LISTA-NOAPTEA-2-RELUARE.txt` (743 o., `f9f48844…bcbd`) = aceeași fără `punct-deoparte` și fără `punct-nou`
(un acord ar porni o rulare nouă de la pasul 1, peste punctul nopții 1). Pană în timpul rândului: `reia 2`, fără listă nouă. Noapte terminată la buget: notele (§5).
**P6-727 (RO79-2, R79-1):** o pană în rândul 1 **înaintea primului lui punct** nu se reia (pe disc e tot punctul 117.064, al altui rând) → se pune
**din nou lista nopții 1, neschimbată** (copia spune „deja deoparte … aceeasi suma”, acordul se scrie iar), nu lista de reluare (fără acord, ambele rânduri
REFUZAT, T46-2). O pană chiar în copie lasă `punct-513-pas117064.ck.nou`: noaptea nu pornește până ce un om îl șterge (cu „da”). Tabelul: hub `.md` §4 (b).
