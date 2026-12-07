# web — motorul web propriu (P6-TUF-92, treapta N1 a navigatorului)

- **Ce face (până acum):** tokenizatorul HTML5 exact ca în standardul WHATWG (toate cele 80 de stări, toate cele
  2231 de entități cu nume, referințele numerice cu tabelul Windows-1252). Urmează: construcția arborelui (DOM), CSS,
  așezarea (layout), fonturile, pictarea — vezi `docs/plans/P6-TUF-92.md`.
- **Depinde de:** nimic (`no_std` + `alloc`). În teste: `cyber_json` (citește fișierele de test).
- **Cum se testează:** `cargo test --release` — suita publică **html5lib-tests** (licență MIT, în `tests/html5lib/`,
  cu `LICENSE` și `SURSA.txt`): tokenizatorul trece 7027 din 7027 (5 teste sărite: conțin surogate singure, pe care un
  text Rust nu le poate ține; testele `xmlViolation` sunt pentru ieșirea compatibilă XML, nu pentru un navigator).
- **Tabelul entităților:** `src/html/entities.rs`, făcut de `tools/entitati.py` din `namedEntities.test`.
- **Surse:** standardul HTML (WHATWG), secțiunea „Tokenization”. Cod propriu; niciun rând luat din alt navigator
  (Servo, WebKit, Blink, Gecko, Ladybird) sau din html5lib.
