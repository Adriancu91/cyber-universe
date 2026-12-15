# js — motorul JavaScript propriu `cyber_js` (treapta N3a a navigatorului, C-199)

- **De unde vine:** îl scrie agentul **Navigator** în hub (`Adriancu91/Cyber-hub`, dosarul `navigator/js/`), de la zero,
  după standardul ECMA-262. Sesiunea OS îl copiază aici la fiecare PREDARE, **neschimbat** (afară de acest README).
  Copia de acum: hub `271017eb` (a patra predare, test262 99,9 %), unită în P6-479 (15 dec 2026);
  înainte: `08268f4e` (a treia, J5), P6-467; `b1fbd7ee` (a doua, J4), P6-466.
  Nu se modifică aici: o reparație se cere agentului Navigator (în hub, la C-199), ca predarea următoare să o aducă.
- **Ce face:** parserul (scripturi și module), compilatorul la cod intermediar și mașina cu cadre explicite (buget de
  pași, limită de adâncime, limită de memorie: un script stricat nu poate opri gazda), obiectele de bază ale limbajului
  (clase, generatoare, `async`, `Promise`, `Map` / `Set`, `JSON`, `RegExp` cu tabele Unicode 17, `Date`, `Math`,
  tablourile tipate, `BigInt`, `Proxy`, modulele cu `import()` / `import defer`, `ShadowRealm`, `Temporal` cu UTC și decalaje fixe,
  `normalize`, `SharedArrayBuffer` cu `Atomics.wait` …). Detaliile: `docs/ARHITECTURA.md`; progresul pe test262: `PROGRES.md`.
- **De ce depinde:** de nimic (`[dependencies]` gol); `no_std` + `alloc`, Rust nightly, ținta `x86_64-unknown-none`.
  Gazda (ceasul, numerele la întâmplare, modulele, `print`, obiectele DOM la N3b) se leagă prin trăsătura `Host`.
- **Încă nelegat** de navigatorul din OS (`web/`) și de nucleu: legarea de pagină e N3b, la nota centrului.
- **De știut la legare (N3b):** `HostValue` are varianta `Shared` (un `match` fără ramură generală trebuie completat);
  `import()` evaluează modulul abia când gazda cheamă `run_jobs`; `Atomics.wait` dă `TypeError` dacă gazda nu spune
  `can_block`; cât `Engine::has_waits` e adevărat, gazda mai cheamă `run_jobs` mai târziu. Fusurile orare reale
  (`Europe/Bucharest`) lipsesc: cer o bază de fusuri, pe care OS-ul nu o are.
- **Cum se testează:**
  - testele proprii: `cd js && cargo test --release` (și în CI, pasul „Motorul JavaScript cyber_js”);
  - construirea pentru nucleu: `cargo build --release --lib --target x86_64-unknown-none` (tot în CI);
  - test262 (commit-ul fixat `e4a5a93b`, ~7 min pe 2 nuclee): `cargo run --release --example test262 -- <copia test262>`;
  - bara navigatorului: `python3 tools/navigator-progres.py <copia WPT> <copia test262>` ia cifra JavaScript de aici.
- **Clean-room:** sursele de inspirație și licențele lor sunt notate în `PROVENIENTA.md` (doar idei / algoritmi publicați /
  date Unicode generate cu scripturile din `tools/`). Codul e proprietar, ca restul OS-ului (`LICENSE` din rădăcină).
