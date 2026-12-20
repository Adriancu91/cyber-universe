# punte — uneltele și gărzile punții Claude ↔ OS (C-202, P6-559)

- **Ce face:** hotărăște CE poate cere Claude în OS: `stare`, `listeaza`, `citeste`, `scrie`, `copiaza`, `lista-verifica`. Un singur drum: `Bridge::run(host, call)`
  → răspuns sau refuz, plus rândul de jurnal (unealta, calea, octeții, rezultatul; niciodată conținutul).
- **Protocolul:** `mcp::answer` primește o cerere HTTP deja despărțită și dă răspunsul MCP (2026-07-28 și 2025-11-25), plus rândul de jurnal.
- **Ce NU face:** nu are rețea sau cheie și **nu e legat de nimic în OS**. Nu există unealtă care șterge, formatează, dă drepturi, rulează o comandă sau pornește o listă.
- **Gărzile:** dosare permise (`src/cale.rs`); o cale cu `..`, `.`, `\`, `:`, caractere ascunse sau punct la sfârșit e refuzată, nu reparată; un secret arată exact ca un fișier
  care nu există; nu se scrie peste un fișier; fișierul nou se scrie alături (`.punte-nou`), se recitește (SHA-256), abia apoi primește numele; rămâne mereu 1 GiB liber; cel mult
  30 de cereri pe minut; cât lucrează placa, doar citire.
- **Depinde de:** `crypto/` (SHA-256) și `json/`. `no_std` + `alloc`. Calculatorul e văzut doar prin trăsătura `Host`, pe care o va scrie nucleul.
- **Cum se testează:** `cargo test --release` (18 probe, pe un sistem de fișiere de probă). Încă nu e în CI (vezi `docs/TASKS.md`, P6-559).
- **Surse:** planul nostru, `docs/plans/P6-523.md`; specificația publică MCP (paginile: `docs/plans/P6-559.md`). Cod propriu.
