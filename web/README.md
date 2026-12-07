# web — motorul web propriu (P6-TUF-92, treapta N1 a navigatorului)

- **Ce face (până acum):** parserul HTML5 exact ca în standardul WHATWG (versiunea din 2026, cu regulile noi pentru `select`):
  - `html::tokenizer`: toate cele 80 de stări, cele 2231 de entități cu nume, referințele numerice cu tabelul Windows-1252;
  - `html::tree`: construcția arborelui — toate modurile de inserare, stiva elementelor deschise, lista elementelor de
    formatare, „foster parenting” în tabele, algoritmul „adoption agency”, `template`, SVG / MathML, cazul fragment
    (`parse_fragment`, ca `innerHTML`), modul quirks din DOCTYPE, `selectedcontent`;
  - `dom`: arborele, toate nodurile într-un vector, legate prin indici.

  Urmează: CSS, așezarea (layout), fonturile, pictarea — vezi `docs/plans/P6-TUF-92.md`.
- **Depinde de:** nimic (`no_std` + `alloc`). În teste: `cyber_json` (citește fișierele de test).
- **Cum se testează:** `cargo test --release` — suita publică **html5lib-tests** (licență MIT, în `tests/html5lib/`,
  cu `LICENSE` și `SURSA.txt`):
  - tokenizatorul trece 7027 din 7027 (5 teste sărite: conțin surogate singure, pe care un text Rust nu le poate ține;
    testele `xmlViolation` sunt pentru ieșirea compatibilă XML, nu pentru un navigator);
  - arborele trece 1792 din 1792 de documente și fragmente, fiecare în ambele moduri (cu și fără scripting), adică
    3549 de rulări.
  - Viteza: `cargo run --release --example viteza -- pagina.html` (o pagină Wikipedia de 1,8 MB = 27 176 de noduri
    în ~30 ms pe TUF).
- **Tabelul entităților:** `src/html/entities.rs`, făcut de `tools/entitati.py` din `namedEntities.test`.
- **Surse:** standardul HTML (WHATWG), secțiunea „Tokenization”. Cod propriu; niciun rând luat din alt navigator
  (Servo, WebKit, Blink, Gecko, Ladybird) sau din html5lib.
