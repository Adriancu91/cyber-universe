# P6-TUF-92 — Navigatorul complet, treapta N1: motorul web propriu (coada #95, ordinul lui Adrian din 7 dec, 04:57)

> Adrian vrea un navigator „super complet, gen Chrome / Firefox”, construit pe trepte N1–N4 (vezi coada laboratorului).
> N1 = paginile statice uzuale (Wikipedia, documentație, bloguri) arată corect, fără JavaScript.
> Navigatorul v2 (`P6-TUF-90`, „semne” în text și o grilă de litere cu lățime fixă) rămâne până când N1 îl înlocuiește. N1 e un motor nou, nu o cârpire a lui v2.

## Scop
Un motor web al nostru, `web/` (crate-ul `cyber_web`, `no_std` + `alloc`, fără dependențe), folosit de `/bin/navigator`:
1. **HTML5 după standardul WHATWG:**
   - tokenizatorul cu toate stările lui și toate entitățile cu nume;
   - construcția arborelui cu modurile de inserare, „adoption agency”, foster parenting, `template`, SVG / MathML ca elemente străine;
   - rezultatul e un **DOM**: un arbore de noduri ținut într-un vector, cu indici în loc de pointeri.
2. **CSS 2.1 complet, plus ce folosesc paginile statice de azi:**
   - sintaxa CSS 3 (tokenizator și parser), `@media` (ecran, lățime), `@import` ignorat la început;
   - selectorii de nivel 3 plus `:not` / `:is` / `:where`;
   - cascada: origine, `!important`, specificitate, ordine;
   - moștenirea și valorile calculate;
   - unitățile `px`, `em`, `rem`, `%`, `pt`, `vw` / `vh`; culorile din CSS Color 3 / 4 de bază;
   - prescurtările (`margin`, `padding`, `border`, `font`, `background`, `list-style`);
   - foaia de stil implicită a navigatorului, scrisă de noi după secțiunea „Rendering” din standardul HTML.
3. **Așezarea (layout) după CSS 2.1:**
   - cutiile: `display` block / inline / inline-block / list-item / none / table*;
   - contextul de bloc, cu margini care se strâng (margin collapsing);
   - contextul inline: rânduri, ruperea cuvintelor, `text-align`, `vertical-align` de bază, `white-space`;
   - `float` și `clear`;
   - poziționarea `relative` / `absolute` / `fixed`;
   - `overflow: hidden` (tăiere);
   - tabelele cu algoritmul automat din §17.5.2.2;
   - listele cu marcaje;
   - imaginile cu mărimea lor sau cea cerută, păstrând proporția.
4. **Fonturi adevărate:**
   - un cititor TrueType și un rasterizator al nostru: contururi pătratice, regula non-zero, margini netezite;
   - cache de glife;
   - mărimi oricare, îngroșat, înclinat.

   Fontul e familia **Go** (Bigelow & Holmes, licență BSD-3, notificarea păstrată), pentru sans-serif / serif / monospace. Dacă îi lipsesc ș / ț cu virgulă, se folosesc glifele de rezervă din fontul nostru de azi, mărite.
5. **Pictarea:**
   - lista de desen: dreptunghiuri, chenare, text, imagini, tăieri;
   - fereastra navigatorului o desenează cu derulare;
   - testul de lovire (clic → legătură / câmp) se face pe cutiile așezate.
6. **Imagini:** PNG și JPEG (de azi), plus:
   - JPEG progresiv;
   - GIF (primul cadru; animația la N4);
   - WebP: întâi fără pierderi (VP8L), apoi cu pierderi (VP8).
7. **Ce exista rămâne:** file, istoric, semne de carte, descărcări în `primite/`, formulare GET / POST, HTTPS doar cu certificat verificat, fără parole salvate.

## Pași (fiecare cu teste, unit apoi de sesiunea OS înainte de următorul mare)
1. **`web/`, HTML:**
   - tokenizatorul + entitățile, cu testele publice **html5lib-tests** (licență MIT, puse în `web/tests/html5lib/` cu LICENSE-ul lor): `tokenizer/*.test`;
   - construcția arborelui + DOM, cu `tree-construction/*.dat` din aceeași suită, ultima versiune înainte de mutarea în WPT.

   Ținta: ≥ 95 % din teste trec; cele care nu trec sunt listate în README cu motivul (de obicei scripting sau fragmente).
2. **`web/`, CSS:** tokenizatorul, parserul, selectorii, cascada și valorile calculate, cu teste `cargo test` scrise de noi după exemplele din standard, plus foaia de stil implicită.
3. **`web/`, layout:**
   - bloc + inline + margini, apoi float, poziționare, tabele, liste;
   - teste: pagini mici cu dreptunghiurile așteptate, ca în testele de referință din WPT, scrise de noi; câteva teste WPT CSS 2.1 (licență BSD-3), unde se pot verifica fără JavaScript.
4. **Fonturi:** cititorul TrueType și rasterizatorul.
   - Teste: glife cunoscute (mărimea, avansul), rasterizarea unui „O” comparată cu acoperirea calculată.
   - Fontul Go intră în `boot/initrd/fonts/`.
5. **Pictarea + `/bin/navigator` pe motorul nou:**
   - scenariile QEMU de azi (`navigator`, `navigator-stil`, `navigator-public`) trec pe motorul nou;
   - plus `navigator-n1`: pagini locale cu float, poziționare, tabel complex, liste, fonturi de mărimi diferite, cu captură.
6. **Imagini noi:** JPEG progresiv, GIF, WebP, fiecare cu imagini de test făcute de noi (Python pe host) și sume ale pixelilor.
7. **Proba „pagini uzuale”** în `navigator-public`: o pagină Wikipedia, o pagină de documentație (docs.python.org / developer.mozilla.org, dacă merg fără JS) și un blog simplu.
   - Capturi + raport cu ce arată greșit, apoi corecturi.
   - N1 e gata când acestea arată corect.

## Fișiere
- `web/` (crate nou: `html/`, `dom.rs`, `css/`, `style.rs`, `layout/`, `font/`, `paint.rs`, `tests/`, `README.md`)
- `user/src/bin/navigator.rs` (pe motorul nou)
- `user/src/png.rs`, `user/src/jpeg.rs`, `user/src/gif.rs` (nou), `user/src/webp.rs` (nou)
- `boot/initrd/fonts/Go-*.ttf` + `boot/initrd/fonts/LICENSE-Go`
- `kernel/src/main.rs` (testele QEMU), `tests/scenarios.txt`
- Pentru sesiunea OS: un pas `cd web && cargo test --release` în `ci.yml`. Laboratorul nu atinge `ci.yml`; până atunci testele motorului rulează pe TUF (#97).

## Test
- `cargo test` în `web/`: html5lib-tests (tokenizator + arbore), CSS, layout, fonturi.
- QEMU: `navigator`, `navigator-stil`, `navigator-n1`, `web` (navigatorul text rămâne pe `html.rs`) și `navigator-public` (cu internet).
- Pe TUF (#97): toate scenariile, la fiecare commit al ramurii.

## Riscuri
- **Volumul:** fiecare parte (HTML5, CSS, layout, fonturi) e cât un program mare. Realist, N1 = câteva săptămâni de sesiuni. Se lucrează în ordinea pașilor, fiecare terminat și testat, ca să existe mereu ceva care merge.
- **Memoria (56 MiB pe program):** o pagină Wikipedia mare are ~1 MB de HTML și ~10 000 de noduri. Ținta e sub 20 MiB pentru DOM + stiluri + cutii. Arborele în vector cu indici și stilurile calculate împărțite între noduri (cele identice o singură dată) ajută.
- **Viteza:** fără JIT și fără fire; așezarea întregii pagini Wikipedia trebuie să ia sub 1 s în QEMU. La redimensionare sau derulare nu se reface așezarea, doar pictarea.
- **Paginile moderne** au nevoie de flexbox / grid (N2) și de JavaScript (N3). La N1 se văd „decent, dar nu ca autorul”. Se spune deschis în ajutor.
- **Fonturile:** Go nu are serif. Paginile cu serif se arată cu sans, ceea ce e corect ca structură, dar diferit ca aspect.

## Surse (clean-room)
- Standardul HTML (WHATWG): tokenizarea, construcția arborelui, secțiunea Rendering; CSS 2.1, CSS Syntax 3, Selectors 3 / 4, CSS Color (W3C).
- Testele publice: html5lib-tests (MIT), WPT (BSD-3). Se folosesc doar ca teste, cu licențele lor păstrate.
- Specificația TrueType (Apple / Microsoft OpenType, publice).
- **Nu se copiază cod din Servo, WebKit, Blink, Gecko, Ladybird sau alt navigator.** Totul e scris de noi după standard.

## Stare
- **7 dec:** planul (acesta), pe ramura `wip/tuf-navigator-n1` (pornită din `wip/tuf-navigator-v2`).
- **7 dec, pasul 1 gata:** HTML5 + DOM; html5lib-tests: tokenizatorul 7027 / 7027, arborele 1792 / 1792 (ambele moduri).
- **7 dec, pasul 2 gata:** CSS — sintaxa, selectorii, culorile, valorile, `@media` / `@supports`, cascada și valorile
  calculate, foaia implicită, indiciile HTML; css-parsing-tests 2099 / 2099 + testele noastre. Pagina Wikipedia cu foile
  ei: cascada în ~30 ms pe TUF.
- **7 dec, pasul 3 gata:** așezarea — bloc, inline, margini, float / clear, poziționare, tabele, liste, imagini;
  13 grupe de teste cu un font de test cu lățime fixă. Pagina Wikipedia întreagă: ~16 ms. Urmează pasul 4 (fonturi).
- **7 dec, pasul 4 gata:** fonturile — cititorul TrueType (`web/src/font/ttf.rs`), rasterizatorul cu arie acumulată
  (non-zero, margini netezite), alegerea feței, kerning, cache de glife pe sfert de pixel, înclinat / îngroșat făcut din
  contur; familia Go în `boot/initrd/fonts/` (are singură ș / ț cu virgulă; compunerea s + virgulă rămâne pentru alte
  fonturi). Wikipedia cu fontul Go: așezarea în ~22 ms. Urmează pasul 5 (pictarea + `/bin/navigator`).
- **7 dec, pasul 5 gata:** pictarea (`web/src/paint.rs`: lista de desen în ordinea CSS 2.1 Anexa E, tăieri, transparență,
  testul de lovire) și `/bin/navigator` pe motorul nou: foile de stil legate se aduc (cel mult 12, `@import` un nivel),
  imaginile își iau locul și pagina se reașază când sosesc, clicul și Tab găsesc legăturile / câmpurile / butoanele pe
  cutiile așezate, valorile câmpurilor se desenează peste controale. QEMU: `navigator` (20 verificări), `navigator-stil`,
  `navigator-n1` (nou: captură + clic pe o legătură poziționată absolut), `web` — toate trec. Schimbare de
  comportament: textul alb pe alb rămâne invizibil, ca în orice navigator (v2 îl făcea vizibil).
- **7 dec, pasul 6 gata:** imaginile noi, toate scrise de noi după specificațiile publice: JPEG progresiv (+ PNG
  întrețesut Adam7), GIF (primul cadru, transparență, întrețesere), WebP fără pierderi (VP8L, cu alfa) și cu pierderi
  (VP8 după RFC 6386: antet, segmente, moduri 16x16 / 4x4 / croma, coeficienți, transformate, filtrul de buclă normal
  și simplu, YUV → RGB; tabelele constante extrase din textul RFC de `tools/vp8-tabele.py`). Comparate cu PIL în
  `tools/imagini-host`: fără pierderi identic; cu pierderi diferență de cel mult 1-2 niveluri (conversia de culoare e
  a noastră). Un WebP 1920x1200 se decodează în ~60 ms. Urmează pasul 7 (paginile obișnuite).
- **7 dec, pasul 7 început:**
  - **Probate:** documentația Python și blogul Rust se deschid în sistem (`navigator-public`, cu internet), cu toate
    foile lor de stil. Conținutul e corect.
  - **Rămân pentru N2:** meniurile și coloanele lor folosesc flexbox / grid. Le aduce treapta N2.
  - **Corectat acum:** copiii unui container flex / grid nu mai plutesc (`float` nu li se aplică, CSS Flexbox §4). Bara
    laterală a documentației Python nu mai iese din pagină.
  - **Problemă deschisă:** Wikipedia nu se încarcă în QEMU, nici articolul Cluj-Napoca (2,5 MB), nici Dej (355 KB).
    Rămâne „se încarcă” peste 60 s, deci e de căutat în rețea (TCP / TLS pe răspunsuri mari). Până atunci, Wikipedia e
    scoasă din scenariu. Limita unei pagini a urcat de la 2 la 4 MiB.
  - **SVG** (siglele siturilor) vine la N4.
  - **Pus pe pauză pentru #98** (bara de progres măsurată), cerut urgent de Adrian. Unealta: `tools/navigator-progres.py`
    + `web/examples/wpt.rs`. Prima bară: 23,9 %.
- **7 dec, pasul 7 încheiat:**
  - **Wikipedia se deschide:** articolul Cluj-Napoca (2,5 MB, 19 746 de cutii, 225 de imagini) se încarcă în a patra filă, în
    ~5 s descărcarea și ~0,25 s motorul. Scenariul `navigator-public` cere acum toate trei paginile uzuale.
  - **Cauza nu era rețeaua, ci memoria programelor** (`user/src/heap.rs`):
    - căutarea unui bloc liber parcurgea tot heap-ul la fiecare alocare. Acum blocurile mici au liste pe mărimi și căutarea
      continuă de unde a rămas;
    - heap-ul de 56 MiB al navigatorului se umplea și se fragmenta. Acum navigatorul folosește `heap_mare!`, care
      crește cu zone de 16 MiB cerute de la nucleu (până la 512 MiB). Cu Wikipedia a ajuns la 80 MiB.
  - Navigatorul scrie la fiecare pagină timpii (descărcare, foi de stil, motor) și memoria, ca să se vadă unde e problema.
  - **De notat pentru mai târziu:** fiecare foaie de stil deschide o conexiune TLS nouă (~0,3–0,5 s fiecare).

