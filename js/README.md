# js — motorul JavaScript propriu `cyber_js` (treapta N3a a navigatorului, C-199)

- **De unde vine:** îl scrie agentul **Navigator** în hub (`Adriancu91/Cyber-hub`, dosarul `navigator/js/`), de la zero,
  după standardul ECMA-262. Sesiunea OS îl copiază aici la fiecare PREDARE, **neschimbat** (afară de acest README).
  Copia de acum: hub `ef78cd953` (a șaizeci și șaptea predare; `js/`, `pagina/` și `media/` nou), unită în P6-617 (25 dec 2026), cuprinde predările 43–66;
  înainte: `e665c9ccb` (a patruzeci și doua: doar `pagina/`), P6-586; `f3eeb608f`, P6-576; `f3a4583fa` (a douăzeci și patra), P6-548; `4e749c7c4` (a douăzeci și treia), P6-543; `98f147f15` (a douăzeci și doua), P6-539; `0740a9141` (a douăzeci și una), P6-535; `3051f16f6` (a douăzecea), P6-533; `1d7480820` (a nouăsprezecea), P6-530; `b32e7415a` (a optsprezecea), P6-529; `c00feb815` (a șaptesprezecea), P6-527; `a162568b9` (a cincisprezecea), P6-515; `ebab16237` (a paisprezecea), P6-511; `b312797f3` (a treisprezecea), P6-508; `53490b2c4` (a unsprezecea), P6-503; `1da6f8b0b` (a zecea), P6-502; `293b2b52c` (a noua), P6-493; `6019439d4` (a opta), P6-490; `971b3e0b` (a șaptea), P6-489; `f213ab94` (a șasea), P6-487; `6d532877` (a cincea), P6-483; `271017eb` (a patra), P6-479; `08268f4e` (a treia, J5), P6-467; `b1fbd7ee` (a doua, J4), P6-466.
  Nu se modifică aici: o reparație se cere agentului Navigator (în hub, la C-199), ca predarea următoare să o aducă.
- **Ce face:** parserul (scripturi și module), compilatorul la cod intermediar și mașina cu cadre explicite (buget de
  pași, limită de adâncime, limită de memorie: un script stricat nu poate opri gazda), obiectele de bază ale limbajului
  (clase, generatoare, `async`, `Promise`, `Map` / `Set`, `JSON`, `RegExp` cu tabele Unicode 17, `Date`, `Math`,
  tablourile tipate, `BigInt`, `Proxy`, modulele cu `import()` / `import defer`, `ShadowRealm`, `Temporal` și `Date` cu fusurile orare reale (IANA 2026f),
  `normalize`, `SharedArrayBuffer` cu `Atomics.wait`, `WebAssembly` …). Detaliile: `docs/ARHITECTURA.md`; progresul pe test262: `PROGRES.md`.
- **De ce depinde:** de nimic (`[dependencies]` gol); `no_std` + `alloc`, Rust nightly, ținta `x86_64-unknown-none`.
  Gazda (ceasul, numerele la întâmplare, modulele, `print`, obiectele DOM la N3b) se leagă prin trăsătura `Host`.
- **Încă nelegat** de navigatorul din OS (`web/`) și de nucleu: legarea de pagină e N3b, la nota centrului.
- **De știut la legare (N3b):** `HostValue` are varianta `Shared` (un `match` fără ramură generală trebuie completat);
  `import()` evaluează modulul abia când gazda cheamă `run_jobs`; `Atomics.wait` dă `TypeError` dacă gazda nu spune
  `can_block`; cât `Engine::has_waits` e adevărat, gazda mai cheamă `run_jobs` mai târziu. `Host` are două funcții
  opționale noi: `time_zone` (gazda dă `Europe/Bucharest`, ora de vară merge singură; după o schimbare cheamă
  `Engine::time_zone_changed`) și `load_module_source`. Tabelele de fusuri adaugă ~200 KB (după nota Navigatorului).
  Planul legării: `docs/PLAN-N3b.md` (propus de Navigator).
- **Crate-ul vecin `pagina/` (`cyber_pagina`)** = pagina văzută din JavaScript (DOM, evenimente, `fetch`, cookie-uri, stocare),
  tot de la Navigator, copiat neschimbat din `navigator/pagina/` (același commit ca motorul); depinde de `js/` și de `media/`.
- **Crate-ul vecin `media/` (`cyber_media`, de la predarea 67)** = sunetele, filmele și pozele (JPEG de bază și progresiv, decodor + codor) din octeți în
  eșantioane și cadre, `no_std` + `alloc`, fără dependențe; copiat neschimbat din `navigator/media/`. Teste: `cd media && cargo test --release` (și în CI). Interfața: `media/INTERFATA.md`. Îl leagă de
  `web/` laboratorul (trăsătura `Pagina`, `pagina/README.md`); până atunci nu intră în OS.
- **Cum se testează:**
  - testele proprii: `cd js && cargo test --release` (și în CI, pasul „Motorul JavaScript cyber_js”);
  - construirea pentru nucleu: `cargo build --release --lib --target x86_64-unknown-none` (tot în CI);
  - test262 (commit-ul fixat `e4a5a93b`, ~7 min pe 2 nuclee): `cargo run --release --example test262 -- <copia test262>`;
  - viteza, setul fix de 10 scripturi din `bench/`: `cargo run --release --example bench`;
  - bara navigatorului: `python3 tools/navigator-progres.py <copia WPT> <copia test262>` ia cifra JavaScript de aici.
- **Clean-room:** sursele de inspirație și licențele lor sunt notate în `PROVENIENTA.md` (doar idei / algoritmi publicați /
  date Unicode generate cu scripturile din `tools/`). Codul e proprietar, ca restul OS-ului (`LICENSE` din rădăcină).
