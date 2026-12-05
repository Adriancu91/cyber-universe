# P6-TUF-69 — `test-unelte`: un singur rând care arată ce unelte pornesc pe hardware adevărat (coada #68 a laboratorului TUF) — PLAN, de citit de centru înainte de cod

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
