Istoria până la 2026-12-08: `docs/arhiva/2026-12-08/BLOCKERS.md` (copia întreagă, cu blocajele rezolvate B-001, B-002, B-004, B-005).

# Blocaje

> Probleme pe care Claude Code nu le-a rezolvat după 3 încercări diferite, sau care au nevoie de Adrian.
> Când o problemă se rezolvă, mută intrarea la secțiunea „Rezolvate” cu data și soluția.

## Active

### B-003 · P5-07 · 2026-10-20
- **Problema:** suita office ca modul în Cyber Universe cere codul suitei, care e doar pe laptop (decizia din hub
  2026-10-20: suita se termină și se testează de oameni întâi; codul rămâne pe laptop până decide Adrian).
- **Am încercat:** am citit în hub `stare/suita-office.md` (Electron + React + TypeScript, ținta în 1–2 săptămâni).
  Portarea ar însemna rescrierea în Rust pentru biblioteca grafică proprie — de planificat după ce suita e gata.
- **Eroarea exactă:** —
- **Ce ar debloca:** suita își atinge ținta, iar Adrian decide cum ajunge codul (sau doar formatul fișierelor) la OS.
- **Nevoie de Adrian:** mai târziu, nu acum.
- **2026-12-08 (SG-12):** P5-07 / P5-08 redefinite ca „office în OS pe drumul K.G.B.” (vezi `TASKS.md`); blocajul rămâne până se face planul nou.

### B-006 · testul temporizatorului cu `-smp 4` (scenariul `kronos-calcul`) · 2026-11-04
- **Problema:** testul de pornire numără întreruperile ceasului într-o secundă; cu 4 procesoare emulate pe o gazdă încărcată
  (CI, cloud) procesorul principal pierde bătăi: 84–87 (3 nov), [74, 75, 74] în CI pe 4 nov (run 41891180062) și [72, 72, 73] local.
  Nu are legătură cu codul schimbat (pică înainte să pornească vreun program).
- **Am încercat:** 1) 3 măsurători în loc de una (P6-43); 2) pragul de jos 80 cu mai multe procesoare (P6-43); 3) reparația lacătului
  `try_lock` (P6-43, altă cauză a aceluiași scenariu); 4) acum pragul 60 cu mai multe procesoare (P6-47) — tot departe de un ceas
  stricat (0 bătăi, sau 50 = calibrare pe jumătate). Scenariile cu un procesor păstrează 90–110.
- **2026-11-05 (P6-56):** și cu un singur procesor, pe o gazdă ocupată: [87, 87, 87] în CI (run 41978086750, 16 scenarii picate la pornire)
  și [85, 85, 85] local → pragul de jos 80 și cu un procesor (tot departe de 50 sau 0).
- **2026-12-15 (P6-480), cauza principală găsită:** trei cifre mici aproape egale nu erau bătăi pierdute, ci ceasul calibrat greșit
  la pornire (o singură măsurătoare de 10 ms, prinsă de o întârziere a gazdei): 1 114 548 de impulsuri pe perioadă în loc de
  625 000 → [54, 59, 54]. Reparat (`apic::best_window`), pragurile neatinse. Sub încărcare de peste 3 ori cât duc nucleele:
  1 din 6 scenarii trecute înainte, 16 din 22 după; restul = bătăi chiar pierdute de gazdă, cu ceasul corect.
- **Eroarea exactă:** `PANIC: temporizator: [74, 75, 74] intreruperi intr-o secunda la 3 masuratori (asteptat 100)`
- **Ce ar debloca:** dacă pică și sub 60: măsurarea ceasului față de TSC în loc de PIT, sau testul cu `-smp 4` pe o gazdă mai liberă.
- **Nevoie de Adrian:** nu.

### B-007 · testul de stres (5 min) a picat o dată în CI · 2026-11-16 · **REZOLVAT 2026-12-30 (P6-690)**
- **Problema:** rularea săptămânală 43855385956 (16 nov, `main` = `50b4476`, nightly 2026-11-13) a picat la 201 s: procesul 217
  (`/bin/cat`) a primit `page fault la adresa 0x400000 (pagina lipsa, citire, mod utilizator)` la `RIP=0x400000` — chiar prima
  instrucțiune a programului; pagina de cod nu era în tabelele active. Primele 216 procese au mers.
- **Am verificat:** aceeași versiune local de 2 ori (TRECUT, 300 s) și rularea la cerere în CI 43870282772 (verde) → eroare rară,
  nereprodusă. Rulările 1–6 (21 oct – 9 nov) au fost verzi. Codul pentru procese/memorie nu s-a schimbat de la 12 nov.
  Citit (fără schimbări): `proc::start`/`on_exit`, `AddressSpace::drop`, `paging::free_lower_half`, `sched::use_kernel_tables`.
- **Eroarea exactă:** `ERR proces oprit: page fault (#PF) la RIP=0x400000` → `PANIC: stres: procesul a iesit cu -1` (src/tests/stress.rs:76).
- **Ce ar debloca:** la următoarea apariție, mai multe date: la un #PF în mod utilizator, scrise în jurnal CR3 față de rădăcina firului
  și ce găsește `translate` pentru adresă (diagnostic mic, sarcină separată când coada se deschide). Ipoteze de verificat: un cadru
  folosit de două ori (eliberat și realocat cât încă e folosit), sau CR3 greșit la comutarea firului.
- **2026-11-23 (P6-154):** diagnosticul e în nucleu: la orice #PF în mod utilizator, rândul `diagnostic #PF (B-007): CR3=…,
  radacina firului=… (aceeasi/DIFERITA), adresa in tabelele active -> …, in tabelele firului -> …`. La următoarea apariție:
  „DIFERITA” = CR3 greșit la comutare; „aceeasi” + `None` = pagina lipsește chiar din tabelele procesului (cadru refolosit
  sau tabelă eliberată prea devreme).
- **2026-12-09 (P6-422):** testul țintit `stress-procese` (un proces după fiecare 0–47 runde, 120 s; în `tests/stress.txt`,
  rulat și de CI-ul săptămânal): local, în QEMU, **12 877 de procese fără nicio cădere** (1 nucleu: 5 294 și 5 612; 4 nuclee:
  1 971) — de ~14 ori mai multe decât toate rulările săptămânale de după 16 nov la un loc. Eroarea rămâne nereprodusă; acum
  fiecare rulare de luni are ~25 de șanse în loc de una. Dacă apare: rândul `diagnostic #PF (B-007)` din ieșire decide (vezi mai sus).
- **2026-12-30 (P6-689, sesiunea 08:35): B-007 SE REPRODUCE, de fiecare dată.** Cu `kronos.rs` din `wip/P6-689` (doar codul ferestrei
  de chat schimbat; nucleul neschimbat), QEMU `kronos-kgr` pică **3 din 3** la `kronos --test-fire 6` (`src/tests/kgr.rs:91`), la
  ~97–100 s: imediat după `proces: firul 60 a iesit cu codul 0` (procesul `--verifica … --fire 4`), procesul nou primește
  `page fault la adresa 0x4063c8 (pagina lipsa, citire, mod utilizator)` la `RIP=0x4063c8` = **`_start` al lui `kronos`** (prima
  instrucțiune), cu `diagnostic #PF (B-007): CR3=0xa000, radacina firului=0x0 (DIFERITA), … -> None`. Pe `main` `72f9ec5`
  (fără schimbare) același scenariu TRECE 118 / 118. Deci: firul principal al unui proces nou ajunge în ring 3 cu
  **`root = 0`** (tabelele nucleului) — „CR3 greșit”, nu „cadru refolosit”. Singurul loc care pune `root = 0` e
  `sched::use_kernel_tables` (chemat din `proc::on_exit` și `proc::thread_exited`); `spawn_in` primește rădăcina nenulă.
  Ce ar debloca: binarul `kronos` din `wip/P6-689` + `tools/test.sh kronos-kgr` = proba care pică sigur; de urmărit cine
  scrie `root = 0` pe firul nou (de ex. un `println!` cu id-ul firului și `percpu::index()` în `use_kernel_tables`, sau
  un `assert!` în `start_user` că rădăcina firului e cea a procesului). Până atunci P6-689 nu intră în `main` (CI ar pica).
- **2026-12-30, aceeași sesiune — CAUZA și REPARAȚIA (P6-690):** diagnosticul temporar din `start_user` a arătat `root proces 0x0`:
  chiar spațiul de adrese avea rădăcina 0. Harta Limine dă `0x0–0x1000` ca „bootloader (recuperabila)”; `reclaim_bootloader`
  elibera cadrul 0 (pe care `frame::init` îl ținea ocupat), alocatorul îl dădea mai târziu ca rădăcină, iar planificatorul
  citește rădăcina 0 ca „tabelele nucleului”. Reparat în `kernel/src/mem/frame.rs` (cadrul 0 nu se recuperează; `free_frame(0)`
  refuzat, cu cine a cerut-o). `kronos-kgr` 118 / 118, `boot` 16 / 16. Rămâne de văzut doar că rularea săptămânală de stres rămâne verde.
- **Nevoie de Adrian:** nu.

<!-- Șablon:
### B-001 · P0-01 · 2026-10-27
- **Problema:** ...
- **Am încercat:** 1) ... 2) ... 3) ...
- **Eroarea exactă:** ```...```
- **Ce ar debloca:** ...
- **Nevoie de Adrian:** da/nu — ce anume, în cuvinte simple
-->


## Rezolvate

Cele rezolvate până la 8 dec 2026 sunt în arhivă (vezi primul rând). Una nouă rezolvată se mută aici, cu data și soluția.
