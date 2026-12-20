# punte — uneltele și gărzile punții Claude ↔ OS (C-202, P6-559)

- **Ce face:** hotărăște CE poate cere Claude în OS: `stare`, `listeaza`, `citeste`, `scrie`, `copiaza`, `lista-verifica`. Un singur drum: `Bridge::run(host, call)`
  → răspuns sau refuz, plus rândul de jurnal (unealta, calea, octeții, rezultatul; niciodată conținutul).
- **Protocolul:** `mcp::answer` primește o cerere HTTP deja despărțită și dă răspunsul MCP (2026-07-28 și 2025-11-25), plus rândul de jurnal.
- **Legătura:** `legatura` taie octeții releului în ce a spus el, face și verifică dovezile cheii, desparte antetele (forma e scrisă în capul fișierului).
- **Ce NU face:** nu are rețea; o dă nucleul (`kernel/src/net/punte.rs`, oprită implicit). Nu există unealtă care șterge, formatează, dă drepturi, rulează o comandă sau pornește o listă.
- **Gărzile:** dosare permise (`src/cale.rs`); o cale cu `..`, `.`, `\`, `:`, caractere ascunse sau punct la sfârșit e refuzată, nu reparată; un secret arată exact ca un fișier
  care nu există; nu se scrie peste un fișier; fișierul nou se scrie alături (`.punte-nou`), se recitește (SHA-256), abia apoi primește numele; rămâne mereu 1 GiB liber; cel mult
  30 de cereri pe minut; cât lucrează placa, doar citire.
- **Depinde de:** `crypto/` (SHA-256) și `json/`. `no_std` + `alloc`. Calculatorul e văzut doar prin trăsătura `Host`, scrisă de nucleu.
- **Cum se testează:** `cargo test --release` (26 de probe, pe un sistem de fișiere de probă); în OS, scenariul QEMU `punte`. Probele de pe gazdă nu sunt încă în CI (vezi `docs/TASKS.md`, P6-559).
- **Surse:** planul nostru, `docs/plans/P6-523.md`; specificația publică MCP (paginile: `docs/plans/P6-559.md`). Cod propriu.
