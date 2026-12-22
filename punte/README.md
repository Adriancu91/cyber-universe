# punte — uneltele și gărzile punții Claude ↔ OS (C-202, P6-559)

- **Ce face:** hotărăște CE poate cere Claude în OS: `stare`, `listeaza`, `citeste`, `scrie`, `copiaza`, `lista-verifica`; de la P6-578 (C-206 p. 2)
  și `reporneste` (`unde` = `os` sau `windows` + `minute`) și `opreste-calculatorul` — niciodată cât lucrează placa; aici doar se cer, nucleul le face după răspuns. De la P6-580 (C-206 p. 3): `lista-porneste` (exact textul verificat cu `lista-verifica`, cu SHA-256-ul lui; toate rândurile PRIMIT; cheia lui Adrian `permite-punte-lista`), `coada-opreste`, `coada-porneste`. De la P6-582 (C-206 p. 6): `opreste-urgent` (`nivel` = `opreste` sau `opreste-acum`, `motiv`) = oprirea de urgență din hub (C-200, nivelurile 1 și 2), singura unealtă care schimbă ceva și merge și cât lucrează placa; la capăt calculatorul repornește. Un singur drum: `Bridge::run(host, call)`
  → răspuns sau refuz, plus rândul de jurnal (unealta, calea, octeții, rezultatul; niciodată conținutul).
- **Protocolul:** `mcp::answer` primește o cerere HTTP deja despărțită și dă răspunsul MCP (2026-07-28 și 2025-11-25), plus rândul de jurnal.
- **Legătura:** `legatura` taie octeții releului în ce a spus el, face și verifică dovezile cheii, desparte antetele (forma e scrisă în capul fișierului).
- **Ce NU face:** nu are rețea; o dă nucleul (`kernel/src/net/punte.rs`, oprită implicit). Nu există unealtă care șterge, formatează, dă drepturi sau rulează o comandă liberă; o listă pornește doar verificată, cu cheia lui Adrian. Repornirea / oprirea au `destructiveHint` (claude.ai cere acordul omului).
- **Gărzile:** dosare permise (`src/cale.rs`); o cale cu `..`, `.`, `\`, `:`, caractere ascunse sau punct la sfârșit e refuzată, nu reparată; un secret arată exact ca un fișier
  care nu există; nu se scrie peste un fișier; fișierul nou se scrie alături (`.punte-nou`), se recitește (SHA-256), abia apoi primește numele; rămâne mereu 1 GiB liber; cel mult
  30 de cereri pe minut; cât lucrează placa, doar citire (și `coada-opreste`).
- **Depinde de:** `crypto/` (SHA-256) și `json/`. `no_std` + `alloc`. Calculatorul e văzut doar prin trăsătura `Host`, scrisă de nucleu.
- **Cum se testează:** `cargo test --release` (31 de probe, pe un sistem de fișiere de probă); în OS, scenariile QEMU `punte`, `punte-tine`, `punte-reporneste`, `punte-opreste`. Cele de pe gazdă rulează și în CI (partea `stick`).
- **Surse:** planul nostru, `docs/plans/P6-523.md`; specificația publică MCP (paginile: `docs/plans/P6-559.md`). Cod propriu.
