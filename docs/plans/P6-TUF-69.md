# P6-TUF-69 — `test-unelte`: un singur rând care arată ce unelte pornesc pe hardware adevărat (coada #68 a laboratorului TUF)

## Scop
Aproape toate uneltele (#2–#63) sunt testate doar în QEMU. Centrul vrea să afle, la un test de placă obișnuit pe
workstation, **ce unelte pornesc pe hardware adevărat**, fără nimic în plus de făcut: un rând `test-unelte` în
`auto/teste.txt`, doar citire, fără placa video, iar rezultatul în raportul listei (`auto/raport-<data>.txt`), care
ajunge oricum în hub.

## Ce face rândul `test-unelte`
1. **Pentru fiecare unealtă cu fereastră din lista fixă** (mai jos): o pornește fără argumente, așteaptă cel mult
   5 s să-i apară fereastra deasupra (`ui::top_window`), o fotografiază **în memorie** (`ui::capture`, nimic pe disc),
   verifică că nu e goală (cel puțin 4 culori diferite, nu tot ecranul de o culoare), apoi o închide (Esc; dacă nu
   se închide în 2 s, `kill`). Notează: fereastra a apărut sau nu, în cât timp, câte culori, cum s-a terminat
   (cod, oprită, căzută cu page fault).
2. **Verificări de hardware doar citite**, cele pe care QEMU nu le poate arăta: `despre` (procesor, memorie, plăci),
   `dispozitive` (PCI / USB / drivere), `discuri` (partiții, SMART dacă discul răspunde), sunetul (`audio_info`: ce
   placă și ce ieșiri găsește — **fără să pornească sunetul**), ceasul (RTC), rețeaua (adresă, DNS), monitorul (un
   eșantion de procesor / memorie / temperatură).
3. **Raportul**: câte un rând pe unealtă, `unelte: <nume>: OK fereastra in 420 ms, 37 culori` sau
   `unelte: <nume>: PICA nu apare fereastra in 5 s`, apoi rezumatul `unelte: 41 din 44 pornesc; pica: …` și
   rândurile de hardware. În total ~3 minute (ceasul de siguranță al listei rămâne cel stabilit de centru).
4. **Panoul** (#70) citește rândurile `unelte:` din ultimul raport de pe workstation și le pune în fila „Aplicații”
   ca „testată pe hardware: da / pică / încă nu”.

## Lista uneltelor (pornite fără argumente; nu scriu nimic la pornire)
`files`, `editor`, `terminal`, `settings`, `lansator`, `cauta`, `monitor`, `jurnale`, `despre`, `harta`, `discuri`,
`dispozitive`, `imagini`, `foto`, `prezentare`, `pdf`, `player`, `video`, `arhive`, `calculator`, `captura`, `notite`,
`ceas`, `agenda`*, `documente`, `tabele`, `diferente`, `planificate`, `ajutor`, `confidentialitate`, `putere`,
`magazin`, `modules`, `copii`, `navigator`, `web`, `network`, `inregistrare`**.
- *`agenda` fără seif deschis arată doar „seiful e închis” — e tot o pornire reușită.
- **`inregistrare` doar deschide fereastra, **nu înregistrează** (nicio tastă trimisă).

**Lăsate afară, cu motiv:** `prima-pornire` (scrie setările), `blocare` (blochează ecranul), `seif` (cere parola),
`actualizeaza` (rețea + scriere pe stick), `kronos` / `kronos-chat` / `claude-app` (modele mari / rețea / cheie),
`desktop` (rulează deja), `demo`, `hello`, `mod_*`, `gh-*`, `git` (fără depozit pe stick).

## Siguranță
- Pe lista albă a modului automat ca „doar citire” (`shell/auto.rs::allowed`), ca `hw` sau `raport`. Nu atinge placa
  video, nu scrie nimic în afară de rândurile din raportul listei, nu pornește rețeaua dacă nu era pornită.
- Se refuză în timpul unui `test-placa` din aceeași listă? **Nu e nevoie**: rândurile listei rulează unul după altul;
  centrul îl pune înainte sau după testul de placă (întrebarea 2).
- O unealtă care se blochează nu blochează lista: limita de 5 s + `kill`; o cădere e notată și se trece mai departe.

## Test (când se face)
Scenariul QEMU `test-unelte` (modul automat de test, `/disk/auto/teste.txt` cu `test-unelte`): toate uneltele din
listă `OK` în QEMU, rândurile de hardware prezente, nicio scriere în afară de raport (dosarul comparat înainte /
după), lista redenumită ca de obicei. Plus o unealtă stricată intenționat (un ELF de test care cade) → `PICA … cazut`
și lista merge mai departe.

## Întrebări pentru centru
1. **Lista de mai sus** (38 de unelte) e bună? Vreți vreuna în plus sau în minus?
2. **Unde îl puneți în `teste.txt`**: înainte de `test-placa` (dacă o unealtă strică ceva, se vede înainte de testul
   de placă) sau după? Propun **înainte**.
3. **Capturile ferestrelor pe hardware**: le salvez și pe stick (`auto/unelte-<data>/<nume>.png`, ~3–5 MB în total,
   trimise cu raportul), sau doar rândurile text? Propun **doar text** în v1, capturile la cerere (`test-unelte
   --capturi`).

## Riscuri
- Pe hardware adevărat o unealtă poate aștepta un dispozitiv care nu răspunde (sunet, disc): limita de 5 s per
  unealtă și `kill` o opresc; rândul spune „oprită după 5 s”.
- Ecranul workstation-ului are altă rezoluție decât QEMU: verificarea „nu e goală” nu depinde de mărime.

## Fișiere (când se face)
`kernel/src/shell/unelte_hw.rs` (nou), `kernel/src/shell/auto.rs` (lista albă), `kernel/src/main.rs` (testul),
`tests/scenarios.txt`, `tests/disk/test-unelte/auto/teste.txt`, `tools/panou/panou.py` (#70 citește rândurile).

## Surse
Ideea de „smoke test” pe hardware (pornește fiecare program și vezi că apare) e o practică obișnuită de testare.
Cod propriu.

## Răspunsurile centrului (5 dec, 19:52)
1. Lista de 38: da.
2. **După** rândurile de placă (ultimul rând), ca o cădere să nu strice măsurătorile de viteză; sau într-o pornire
   scurtă doar a lui. Rândul trece prin `tools/verifica-rand.py` (pus pe lista lui).
3. Doar text în v1; capturile doar cu `--capturi`.

## Stare: FĂCUT (ramura `wip/tuf-test-unelte`)
- `kernel/src/shell/unelte_hw.rs`: comanda `test-unelte [--capturi]`; în lista albă a modului automat
  (`auto.rs::allowed`, și în autotestul ei); `ui::top_owner()` (fereastra din față), `hda::state()` (starea plăcii de
  sunet fără s-o pornească).
- **Schimbări față de plan, aflate la prima rulare:** 6 unelte cer un fișier și ieșeau fără fereastră; primesc acum
  câte o mostră mică din initrd (`/probe/proba.{pdf,wav,avi,zip,csv}`, ~58 KiB, făcute de testele noastre), iar `foto`
  o poză din ajutor. `web` a ieșit de pe listă: e navigatorul text al terminalului (fără fereastră, cere rețea);
  `navigator` e cel cu fereastră. Rămân **37** de unelte.
- `--capturi`: fiecare fereastră ca PNG, prin `captura fereastra <fișier>` (codul nostru de PNG), în
  `auto/unelte-<data>/` de pe stick (~0,4 MB în total în QEMU). Nimic altceva nu se scrie.
- **Defect găsit și reparat:** nucleul primește cel mult 64 KiB la un `write`; `cyber_user::write` trimitea tot odată,
  așa că orice fișier mai mare de 64 KiB scris de 8 programe (captura, foto, arhive, documente, agenda, tabele, pdf,
  inregistrare, plus kronos / gh-trimite / cauta) se oprea cu „argument invalid”. Acum biblioteca scrie în bucăți de
  64 KiB.
- `tools/verifica-rand.py "test-unelte"` → PRIMIT (verifică și `test-unelte` cu lista albă copiată din `auto.rs`).

## Test
Scenariul `test-unelte` (`tests/disk/test-unelte/auto/teste.txt`: `test-unelte --capturi`, `uptime`): 37 din 39 pornesc,
pică doar cele două stricate intenționat (`hello` fără fereastră, `lipsa-test` lipsă din /bin) și lista merge mai departe;
`tools/after-test-unelte.sh`: 37 de capturi citite de Pillow, fiecare cu cel puțin 4 culori, câte una pentru fiecare
unealtă OK din raport. Trec și: captura, arhive, foto, documente, agenda, tabele, pdf, cauta, inregistrare.
