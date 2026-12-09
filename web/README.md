# web — motorul web propriu (P6-TUF-92, treapta N1 a navigatorului)

- **Ce face (până acum):**
  - **HTML5** exact ca în standardul WHATWG (versiunea din 2026, cu regulile noi pentru `select`):
    - `html::tokenizer`: toate cele 80 de stări, cele 2231 de entități cu nume, referințele numerice cu tabelul Windows-1252;
    - `html::tree`: construcția arborelui — toate modurile de inserare, stiva elementelor deschise, lista elementelor de
      formatare, „foster parenting” în tabele, algoritmul „adoption agency”, `template`, SVG / MathML, cazul fragment
      (`parse_fragment`, ca `innerHTML`), modul quirks din DOCTYPE, `selectedcontent`;
    - `html::image_url`: adresa pe care o arată un `<img>` (sursa aleasă din `<picture>`, apoi `srcset`, apoi `src`);
    - `dom`: arborele, toate nodurile într-un vector, legate prin indici.
  - **CSS** (`css/`):
    - `tokenizer`, `parser`: sintaxa CSS 3 (jetoane, valori, reguli, declarații, `!important`, blocuri);
    - `selectors`: selectorii de nivel 3 + `:not()` / `:is()` / `:where()` (listă „iertătoare”), `:nth-child(An+B of S)`,
      `:lang()`, `:checked` / `:disabled` / `:placeholder-shown` ..., pseudo-elementele, specificitatea;
      un filtru al strămoșilor (tabel Bloom cu numărători) care sare repede peste selectorii care nu se pot potrivi;
    - `color`: culorile CSS 3 / 4 (hex 3/4/6/8, cele 148 de nume, culorile de sistem, `rgb()` / `hsl()` / `hwb()`,
      sintaxa veche cu virgule și cea nouă cu `none` și `/ alfa`); spațiile de culoare din CSS Color 4 (`lab()`,
      `lch()`, `oklab()`, `oklch()`, `color()` cu `srgb`, `display-p3`, `rec2020`, `a98-rgb`, `prophoto-rgb`, `xyz`),
      aduse în sRGB de `colorspace` (matricile din specificație, OKLab după definiția publicată de Björn Ottosson);
    - `values`, `props`: unitățile (`px em rem ex ch pt pc in cm mm q vw vh vmin vmax %`), ~75 de proprietăți
      și prescurtările lor (`margin`, `padding`, `border*`, `background`, `font`, `list-style`, `overflow`,
      `text-decoration`, `inset`, `border-spacing`, cele logice `margin-block` / `padding-inline` ...);
      de la N2 și cele flex: `flex-direction` / `-wrap` / `-grow` / `-shrink` / `-basis`, `order`, `justify-content`,
      `align-items` / `-self` / `-content`, `row-gap` / `column-gap` și prescurtările `flex`, `flex-flow`, `gap`,
      `place-*`; și cele grid: `grid-template-columns` / `-rows` (cu `repeat()`, `auto-fill` / `auto-fit`, `minmax()`,
      `fit-content()`, `fr`, nume de linii), `grid-template-areas`, `grid-auto-*`, `grid-row` / `grid-column` /
      `grid-area`, prescurtările `grid-template` și `grid`, `justify-items` / `-self`;
    - `vars`: variabilele CSS (`--nume`, moștenite) și `var()` cu valoare de rezervă, inclusiv în prescurtări;
      ciclurile și variabilele lipsă fac declarația invalidă (proprietatea rămâne moștenită / inițială), cum cere
      CSS Custom Properties 1; `env()` dă 0 pentru marginile sigure ale ecranului;
    - `calc`: `calc()`, `min()`, `max()`, `clamp()` pe lungimi și numere (CSS Values 4 §10), cu `+ - * /` și
      paranteze; unitățile se adună într-o combinație liniară, procentul rămâne până la așezare; plus `sin` / `cos`
      proprii (fără bibliotecă), exacte la multiplii de 90°;
    - `aspect-ratio` (CSS Sizing 4): înălțimea din lățime sau invers, pentru blocuri, float-uri, cutii absolute,
      elemente flex și imagini (cu `box-sizing`); cutia crește după conținut cât timp `min-height` e `auto`;
    - `gradient`: `linear-gradient()`, `radial-gradient()` și formele `repeating-` (CSS Images 3), ca fundal;
      `background-size` (inclusiv `cover` / `contain`), `background-repeat` pe fiecare axă (`space`, `round`);
    - colțurile rotunjite (`border-radius` și prescurtarea cu `/`): fundalul și chenarul (un inel, când laturile au
      aceeași culoare) se desenează cu margini netede;
    - transformările (`transform`, `transform-origin`, `translate`, `rotate`, `scale`; CSS Transforms 1 și 2, doar
      2D): citite în `props`, calculate în `style` ca matrice;
    - `media`: `@media` (tipuri, `and` / `or` / `not`, `min-` / `max-`, sintaxa cu intervale `600px < width <= 900px`,
      orientarea, `prefers-color-scheme` ...);
    - `sheet`: foaia gata pentru cascadă (`@media` păstrat ca să se reevalueze la redimensionare, `@supports`,
      `@layer`, lista `@import`);
    - `ua.css`: foaia implicită a navigatorului, scrisă de noi după secțiunea „Rendering” din standardul HTML.
  - **Cascada** (`style`): origine + `!important` + specificitate + ordine, atributul `style`, indiciile de prezentare
    din HTML (`bgcolor`, `width`, `align`, `border`, `cellpadding`, `<font>` ...), moștenirea, `inherit` / `initial` /
    `unset`, valorile calculate (em, rem, %, cuvintele cheie de mărime și grosime), corecturile din CSS 2.1 §9.7
    (float / absolut → bloc), propagarea decorațiilor de text, stilurile pentru `::before` / `::after` / `::marker` / `::first-letter`.
    Elementele cu aceleași reguli și același părinte împart același stil.

  - **Așezarea** (`layout/`, CSS 2.1 §8–§10, §17):
    - `build`: arborele de cutii — blocuri anonime în jurul textului de lângă blocuri, elementele inline rupte în jurul
      unui bloc, rândurile și celulele lipsă ale tabelelor, marcajele listelor (`ol start`, `li value`, `reversed`,
      cifre romane, litere), textul din `::before` / `::after` (cu ghilimele „” pentru limba română), `line-clamp` (și forma veche `-webkit-line-clamp` în `display: -webkit-box`):
      rândurile de după al N-lea nu se arată, al N-lea se termină cu „…” (`line-clamp: auto`: câte încap în
      `height` / `max-height`); prima literă (`::first-letter`, cu
      punctuația din jurul ei, după clasele Unicode Ps / Pe / Pi / Pf / Po; ca `float` face o inițială mare), imaginile
      fără mărime arătate prin textul `alt`, controalele formularelor cu mărimea lor;
    - `block`: lățimile (§10.3.3, marginile `auto`), înălțimile, strângerea marginilor (cu o „margine în așteptare”),
      `clear`, float-urile (lista lor pe context, banda liberă la fiecare rând), contextele noi (overflow, inline-block,
      celule) care ocolesc float-urile;
    - `inline`: spațiile albe (`normal` / `pre` / `nowrap` / `pre-wrap` / `pre-line`), cuvintele și locurile de rupere
      (spații, CJK, cratimă, `overflow-wrap` / `word-break`), rândurile umplute lacom în jurul float-urilor,
      `text-align` (și `justify`), `text-indent`, `vertical-align`, înălțimea rândului din „leading”-ul cutiilor;
    - `table`: grila cu `colspan` / `rowspan`, lățimile automate ale coloanelor (între min-content și max-content),
      `border-spacing`, înălțimile rândurilor, `vertical-align` în celule, titlurile (`caption`) sus sau jos;
    - `position`: `relative`, apoi `absolute` / `fixed` în blocul care le conține (lățime „shrink-to-fit”, `left` +
      `right`, `top` + `bottom`, poziția statică);
    - `flex` (N2, CSS Flexbox 1 §9): mărimea de bază a elementelor, minimul automat (`min-width: auto`), rândurile
      (`flex-wrap`), creșterea / micșorarea cu limitele min / max înghețate în buclă (§9.7), înălțimea rândurilor,
      `align-content`, `stretch`, aliniere după linia de bază, marginile `auto`, `justify-content`, `gap`, direcțiile
      inverse și `wrap-reverse`, `order`; textul liber dintre elemente devine un element anonim; teste în `tests/flex.rs`;
    - `grid` (N2, CSS Grid 1): grila explicită din listele de linii (`repeat()`, auto-fill / auto-fit cu coloanele goale
      strânse, nume de linii, zonele din `grid-template-areas`), așezarea elementelor (§8: numere, nume, `span`, linii
      negative, apoi așezarea automată pe rânduri sau coloane, `dense`), dimensionarea liniilor (§11: mărimi fixe,
      mărimi din conținut, creșterea până la limite, `fr`, întinderea liniilor `auto`), alinierea liniilor și a
      elementelor în zona lor (inclusiv margini `auto`), înălțimile în procente față de zonă, elementele absolute cu
      zona lor drept bloc conținător, **subgrid** (CSS Grid 2 §9: liniile părintelui pe porțiunea acoperită, cu
      contribuțiile elementelor la părinte și numele de linii moștenite); și **`grid-lanes`** (CSS Grid 3, „masonry”): benzile din lista de linii,
      fiecare element în banda unde stă cel mai sus (cu `fit-tolerance`), direcțiile `row` / `column`, `fill-reverse`,
      `track-reverse`, direcția `normal` luată din șabloane, repetări automate cu piste intrinseci (`repeat(auto-fill,
      auto)`) și `auto-fit` cu benzile goale strânse; teste în `tests/grid.rs`;
    - `intrinsic`: lățimile min-content / max-content (fără spațiile de la capătul rândului), ținute minte pe durata
      unei așezări.

    Măsurarea textului trece prin trăsătura `Fonts` (testele de așezare folosesc `MonoFonts`, navigatorul `FontSet`).
  - **Textul bidirecțional** (`bidi`, scris de noi după anexa Unicode UAX #9): clasele de direcție pe intervale
    (latină, ebraică, arabă, cifre, punctuație), nivelurile de încorporare, tipurile slabe și neutre, ordinea vizuală a
    unei linii. `unicode-bidi`, `<bdo>`, `<bdi>` și `dir=auto` se traduc în caracterele de formatare din CSS Writing
    Modes 3. Lipsesc perechile de paranteze (N0) și legarea textului din jurul unei izolări într-o singură secvență.
  - **Fonturile** (`font/`):
    - `ttf`: cititorul TrueType — tabelele `head`, `hhea`, `maxp`, `OS/2`, `cmap` (formatele 4 și 12), `loca`, `glyf`
      (glife simple și compuse, cu transformări și potrivirea punctelor), `hmtx`, `kern` (formatul 0);
    - `raster`: rasterizatorul nostru — curbe pătratice împărțite în segmente, aria cu semn adunată pe celule
      (regula non-zero, margini netezite exact după arie), înclinarea și îngroșarea făcute din contur;
    - `FontSet`: alege fața după `font-family` (sans / serif / monospace), grosime și stil; ce lipsește se face din
      fața obișnuită (înclinat, îngroșat); măsoară textul cu kerning; ține glifele randate în cache (pe mărime și
      sfert de pixel); ș / ț lipsă dintr-un font se compun din s / t + virgula de dedesubt (familia Go le are).
    - Fonturile: familia **Go** (Bigelow & Holmes, licență BSD-3, `boot/initrd/fonts/LICENSE-Go`).

  - **Imaginile SVG** (`svg`, scris de noi după specificația SVG 1.1 / SVG 2 a W3C: gramatica căilor, conversia
    arcelor din anexa F.6.5, potrivirea `viewBox` din §7.8): un cititor XML mic, formele (`rect` cu colțuri rotunde,
    `circle`, `ellipse`, `line`, `polyline`, `polygon`, `path` cu toate comenzile, inclusiv arcele), `g`, `svg` în
    `svg`, `use` / `symbol`, transformările, `preserveAspectRatio`, umplere și contur (grosime, capete, îmbinări
    miter / round / bevel), opacitățile, `fill-rule`. Formele se fac din segmente și se umplu cu rasterizatorul
    fonturilor (`raster::coverage`). Un fundal SVG se desenează la mărimea plăcii lui (cu dimensiunile naturale
    lipsă completate ca în CSS Images 3 §5.3); un `<img>` SVG la mărimea lui implicită. Un `<svg>` scris direct în
    pagină e un element înlocuit (mărimea din `width` / `height` / `viewBox`, altfel 300 × 150), desenat la mărimea
    cutiei lui. Servere de vopsea: degradeu liniar și radial (cu focar,
    `gradientUnits`, `gradientTransform`, `spreadMethod`, opriri moștenite prin `href`) și modele (`pattern`, cu
    `patternUnits` / `patternContentUnits`, `viewBox`, `patternTransform`), cu culoarea de rezervă din `url(#x) culoare`.
    Transformarea din CSS (foi de stil, `style`) bate atributul `transform`; `transform-origin` (atribut sau CSS,
    implicit 0 0 pentru forme) și `transform-box: fill-box`. `width` / `height` pe `<svg>`-ul din pagină sunt mărimea
    lui CSS. `fill`, `stroke` și celelalte proprietăți de pictare vin și din foile de stil ale paginii (atributele sunt
    indicii de prezentare); `vector-effect: non-scaling-stroke`. Încă nu: tăieri, măști, filtre, text.
  - **`data:`** (`dataurl`, după RFC 2397 și Fetch): adresele care își poartă singure conținutul (base64 sau
    procente), folosite des pentru iconițe; navigatorul și unealta WPT le citesc fără rețea.

  - **Pictarea** (`paint`; ordinea din CSS 2.1 anexa E: `z-index` negativ sub conținutul obișnuit, elementele
    flex / grid în ordinea dată de `order`, `z-index` pe elementele flex / grid): lista de desen (dreptunghiuri, chenare cu stilurile lor, text, imagini, tăieri pentru
    `overflow`, care prind și copiii poziționați al căror bloc conținător e în cutie; `overflow` pe `body` ține de
    fereastră; `overflow-clip-margin`) în ordinea din CSS 2.1 Anexa E, simplificată: fundalurile blocurilor, float-urile, conținutul inline,
    apoi cutiile poziționate după `z-index`; desenarea într-un tablou de pixeli 0x00RRGGBB, derulat și tăiat, cu
    amestec pentru transparență și glifele netezite; `DisplayList::hit` = testul de lovire (ce element e sub un punct).
    Fundalul paginii vine de la `html` sau, dacă lipsește, de la `body` (ca în standard).
    Fundalurile: culoarea, apoi straturile de imagine (mai multe, separate prin virgulă: ultimul jos, primul sus), fiecare (`url()` prin `Images::url_picture`, cu transparență, sau un degrade),
    așezată în cutia de umplere, mărită, poziționată și repetată ca în CSS Backgrounds 3; marginile se aliniază
    la pixeli ca dreptunghiurile simple.
    Un element transformat se desenează ca unitate, apoi tot ce a desenat trece prin matricea lui: dreptunghiurile
    rămân dreptunghiuri la mutări, scalări și sferturi de tură, altfel devin patrulatere umplute; textul se mută (și se
    mărește la o scalare uniformă), dar nu se rotește încă; testul de lovire urmează cutia mutată. Încă lipsește:
    transformarea ca bloc container pentru descendenții absoluți.
  - Folosit de `/bin/navigator` (`user/src/bin/navigator.rs`).

  Imaginile paginilor (PNG, JPEG și JPEG progresiv, GIF, WebP cu și fără pierderi, BMP) se decodează în `user/src/`,
  testate pe host în `tools/imagini-host`.
- **Depinde de:** nimic (`no_std` + `alloc`). În teste: `cyber_json` (citește fișierele de test).
- **Cum se testează:** `cargo test --release`:
  - **html5lib-tests** (licență MIT, în `tests/html5lib/`, cu `LICENSE` și `SURSA.txt`):
    - tokenizatorul trece 7027 din 7027 (5 teste sărite: conțin surogate singure, pe care un text Rust nu le poate ține;
      testele `xmlViolation` sunt pentru ieșirea compatibilă XML, nu pentru un navigator);
    - arborele trece 1792 din 1792 de documente și fragmente, fiecare în ambele moduri (cu și fără scripting), adică
      3549 de rulări.
  - **web-platform-tests (WPT)**, pentru bara de progres #98 (`tools/navigator-progres.py`):
    `cargo run --release --example wpt -- <copie WPT> <fișier rezultate> <dosare...>`.
    - Desenează fiecare test „reftest” și referința lui (800 x 600) și le compară.
    - Testele cu JavaScript, SVG, canvas sau iframe contează ca picate.
    - WPT nu e copiat în repo; scriptul îl cere la un commit fix.
  - **css-parsing-tests** (Simon Sapin, CC0, în `tests/css-parsing-tests/`): sintaxa 149 / 149, An+B 128 / 128,
    culorile 1822 / 1822 (hex, nume, hsl, hwb). `color()` cu spații de culoare (display-p3 ...) nu e încă făcut.
  - testele noastre: `tests/selectors.rs` (selectori, specificitate), `tests/style.rs` (cascadă, moștenire, unități,
    prescurtări, `@media`, `@supports`, indicii HTML, pseudo-elemente, filtrul strămoșilor), `tests/layout.rs`
    (lățimi, margini care se strâng, rânduri, spații albe, cutii inline, float / clear, shrink-to-fit, tabele,
    poziționare, marcaje, blocuri anonime, imagini), `tests/font.rs` (tabelele tuturor celor 6 fonturi Go, toate
    glifele, cmap, metrici, măsurare, rasterizarea lui „O”: gol în mijloc, inel plin, margini netezite, cache,
    înclinarea); `cargo test --release --test font show -- --ignored --nocapture` desenează câteva glife în text;
    `tests/paint.rs` (fundaluri, chenare, transparență, text netezit, subliniere, tăieri, derulare, ordinea de desen,
    testul de lovire), `tests/svg.rs` (recunoașterea, mărimile naturale, forme, `viewBox`, căi, arce, contururi, `use`).
  - `cargo run --release --example randeaza -- pagina.html iesire.ppm [lățime] [foaie.css ...]` desenează o pagină
    întreagă într-o imagine, ca s-o vezi pe host.
  - Viteza: `cargo run --release --example viteza -- pagina.html` (o pagină Wikipedia de 1,8 MB = 27 176 de noduri
    în ~30 ms pe TUF); `cargo run --release --example stil -- pagina.html foaie.css ...` (aceeași pagină cu cele
    două foi ale ei, 223 KB: CSS ~13 ms, cascada pentru 13 861 de elemente ~30 ms, 3 493 de stiluri distincte = 2,2 MiB;
    așezarea întregii pagini ~16 ms cu fontul de test, ~22 ms cu fontul Go, 13 522 de cutii); `--example lat` arată cutiile care ies în dreapta paginii.
- **Tabele generate:** `src/html/entities.rs` (`tools/entitati.py`, din `namedEntities.test`);
  `src/css/named_colors.rs` (`tools/culori.py`, din `color_keywords_*.json`).
- **Surse:** standardul HTML (WHATWG): „Tokenization”, „Tree construction”, „Rendering”; CSS Syntax 3, Selectors 3 / 4,
  CSS Color 4, CSS Values 4, specificația OpenType (Microsoft / ISO 14496-22) pentru fonturi, CSS Cascade 4, Media Queries 4, CSS 2.1 (W3C), Unicode UAX #9. Filtrul strămoșilor e tehnica cunoscută
  a filtrului Bloom, iar rasterizatorul tehnica clasică a ariei acumulate pe celule; ambele scrise de noi. Cod propriu; niciun rând luat din alt navigator (Servo, WebKit, Blink, Gecko,
  Ladybird), din html5lib, din tinycss2 / rust-cssparser, din FreeType / stb_truetype / font-rs.
