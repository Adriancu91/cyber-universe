# web — motorul web propriu (P6-TUF-92, treapta N1 a navigatorului)

- **Ce face (până acum):**
  - **HTML5** exact ca în standardul WHATWG (versiunea din 2026, cu regulile noi pentru `select`):
    - `html::tokenizer`: toate cele 80 de stări, cele 2231 de entități cu nume, referințele numerice cu tabelul Windows-1252;
    - `html::tree`: construcția arborelui — toate modurile de inserare, stiva elementelor deschise, lista elementelor de
      formatare, „foster parenting” în tabele, algoritmul „adoption agency”, `template`, SVG / MathML, cazul fragment
      (`parse_fragment`, ca `innerHTML`), modul quirks din DOCTYPE, `selectedcontent`;
    - `dom`: arborele, toate nodurile într-un vector, legate prin indici.
  - **CSS** (`css/`):
    - `tokenizer`, `parser`: sintaxa CSS 3 (jetoane, valori, reguli, declarații, `!important`, blocuri);
    - `selectors`: selectorii de nivel 3 + `:not()` / `:is()` / `:where()` (listă „iertătoare”), `:nth-child(An+B of S)`,
      `:lang()`, `:checked` / `:disabled` / `:placeholder-shown` ..., pseudo-elementele, specificitatea;
      un filtru al strămoșilor (tabel Bloom cu numărători) care sare repede peste selectorii care nu se pot potrivi;
    - `color`: culorile CSS 3 / 4 (hex 3/4/6/8, cele 148 de nume, culorile de sistem, `rgb()` / `hsl()` / `hwb()`,
      sintaxa veche cu virgule și cea nouă cu `none` și `/ alfa`);
    - `values`, `props`: unitățile (`px em rem ex ch pt pc in cm mm q vw vh vmin vmax %`), ~75 de proprietăți
      și prescurtările lor (`margin`, `padding`, `border*`, `background`, `font`, `list-style`, `overflow`,
      `text-decoration`, `inset`, `border-spacing`, cele logice `margin-block` / `padding-inline` ...);
      `var()` vine la N2 (declarația e ignorată până atunci);
    - `media`: `@media` (tipuri, `and` / `or` / `not`, `min-` / `max-`, sintaxa cu intervale `600px < width <= 900px`,
      orientarea, `prefers-color-scheme` ...);
    - `sheet`: foaia gata pentru cascadă (`@media` păstrat ca să se reevalueze la redimensionare, `@supports`,
      `@layer`, lista `@import`);
    - `ua.css`: foaia implicită a navigatorului, scrisă de noi după secțiunea „Rendering” din standardul HTML.
  - **Cascada** (`style`): origine + `!important` + specificitate + ordine, atributul `style`, indiciile de prezentare
    din HTML (`bgcolor`, `width`, `align`, `border`, `cellpadding`, `<font>` ...), moștenirea, `inherit` / `initial` /
    `unset`, valorile calculate (em, rem, %, cuvintele cheie de mărime și grosime), corecturile din CSS 2.1 §9.7
    (float / absolut → bloc), propagarea decorațiilor de text, stilurile pentru `::before` / `::after` / `::marker`.
    Elementele cu aceleași reguli și același părinte împart același stil.

  Urmează: așezarea (layout), fonturile, pictarea — vezi `docs/plans/P6-TUF-92.md`.
- **Depinde de:** nimic (`no_std` + `alloc`). În teste: `cyber_json` (citește fișierele de test).
- **Cum se testează:** `cargo test --release`:
  - **html5lib-tests** (licență MIT, în `tests/html5lib/`, cu `LICENSE` și `SURSA.txt`):
    - tokenizatorul trece 7027 din 7027 (5 teste sărite: conțin surogate singure, pe care un text Rust nu le poate ține;
      testele `xmlViolation` sunt pentru ieșirea compatibilă XML, nu pentru un navigator);
    - arborele trece 1792 din 1792 de documente și fragmente, fiecare în ambele moduri (cu și fără scripting), adică
      3549 de rulări.
  - **css-parsing-tests** (Simon Sapin, CC0, în `tests/css-parsing-tests/`): sintaxa 149 / 149, An+B 128 / 128,
    culorile 1822 / 1822 (hex, nume, hsl, hwb). `color()` cu spații de culoare (display-p3 ...) nu e încă făcut.
  - testele noastre: `tests/selectors.rs` (selectori, specificitate), `tests/style.rs` (cascadă, moștenire, unități,
    prescurtări, `@media`, `@supports`, indicii HTML, pseudo-elemente, filtrul strămoșilor).
  - Viteza: `cargo run --release --example viteza -- pagina.html` (o pagină Wikipedia de 1,8 MB = 27 176 de noduri
    în ~30 ms pe TUF); `cargo run --release --example stil -- pagina.html foaie.css ...` (aceeași pagină cu cele
    două foi ale ei, 223 KB: CSS ~13 ms, cascada pentru 13 861 de elemente ~30 ms, 3 493 de stiluri distincte = 2,2 MiB).
- **Tabele generate:** `src/html/entities.rs` (`tools/entitati.py`, din `namedEntities.test`);
  `src/css/named_colors.rs` (`tools/culori.py`, din `color_keywords_*.json`).
- **Surse:** standardul HTML (WHATWG): „Tokenization”, „Tree construction”, „Rendering”; CSS Syntax 3, Selectors 3 / 4,
  CSS Color 4, CSS Values 4, CSS Cascade 4, Media Queries 4, CSS 2.1 (W3C). Filtrul strămoșilor e tehnica cunoscută
  a filtrului Bloom, scrisă de noi. Cod propriu; niciun rând luat din alt navigator (Servo, WebKit, Blink, Gecko,
  Ladybird), din html5lib sau din tinycss2 / rust-cssparser.
