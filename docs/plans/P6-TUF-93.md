# P6-TUF-93 — Navigatorul, treapta N2: CSS modern (flexbox, grid, variabile, transformări simple) — coada #95

> Urmează după N1 (`docs/plans/P6-TUF-92.md`). Cerut de Adrian pe 7 dec („navigator super complet, gen Chrome / Firefox”).
> Ținta treptei: **site-urile moderne fără JavaScript se așază corect**.

## Scop
- **Flexbox** (CSS Flexible Box Layout 1):
  - containerul `display: flex | inline-flex`;
  - direcția (`flex-direction`), rândurile multiple (`flex-wrap`, `flex-flow`);
  - mărimile elementelor (`flex-grow`, `flex-shrink`, `flex-basis`, `flex`) și ordinea lor (`order`);
  - alinierea (`justify-content`, `align-items`, `align-self`, `align-content`) și spațiile (`gap`, `row-gap`, `column-gap`);
  - marginile `auto`, `min-width: auto` (mărimea minimă automată a elementelor).
- **Grid** (CSS Grid Layout 1):
  - liniile (`grid-template-columns` / `-rows`, cu `fr`, `repeat()`, `minmax()`, `auto`);
  - locul elementelor: linii numerotate, `span`, așezarea automată, `grid-template-areas`, `grid-area`;
  - `gap` și alinierea.
- **Variabile CSS** (`--nume` și `var()`, cu valoare de rezervă), **`calc()`** pe lungimi.
- **Transformări simple** la desen: `translate`, `scale`, `rotate` (unghiuri drepte la început).
- **Media queries:** cele de bază există de la N1; aici se adaugă ce lipsește (`prefers-reduced-motion` …).

## Pași
1. Proprietățile flex în stil (`css/props.rs`, `style.rs`), cu valorile lor inițiale și moștenirea.
2. Construcția arborelui (`layout/build.rs`):
   - copiii unui container flex devin elemente flex, transformați în blocuri;
   - textul liber dintre ei devine un element anonim;
   - `float` nu li se aplică (făcut la N1).
3. Algoritmul flex (`layout/flex.rs`, CSS Flexbox §9):
   - mărimea de bază a fiecărui element;
   - rândurile;
   - împărțirea spațiului liber: întâi creșterea, apoi micșorarea, cu limitele min / max reluate în buclă;
   - înălțimea rândurilor și alinierea pe ambele axe;
   - marginile `auto`;
   - liniile de bază, pentru `align-items: baseline`.
4. Teste:
   - `web/tests/flex.rs`, cu cazurile din standard;
   - dosarul WPT `css/css-flexbox`, măsurat cu bara #98;
   - un scenariu QEMU cu o pagină locală flex în navigator (`navigator-n2`).
5. Grid: proprietățile, apoi algoritmul de dimensionare a liniilor (CSS Grid §11) și așezarea automată (§8.5), apoi
   testele (`web/tests/grid.rs`, WPT `css/css-grid`).
6. Variabile și `calc()` (CSS Variables 1, CSS Values 4 §10); transformările la desen.
7. Proba pe site-uri reale (`navigator-public`): Wikipedia și documentația Python cu coloanele lor, plus bara de progres.
8. Textul bidirecțional (UAX #9, `web/src/bidi.rs`):
   - clasele de direcție ale literelor, scrise de noi pe intervale (ebraică, arabă, cifre, semne de punctuație);
   - nivelurile de încorporare (regulile X), apoi tipurile slabe (W1–W7), neutrele (N1–N2) și nivelurile (I1–I2);
   - `unicode-bidi` (embed, isolate, bidi-override, isolate-override, plaintext) și `<bdo>` / `<bdi>` / `dir`;
   - la fiecare linie: spațiile de la capăt revin la nivelul paragrafului (L1), apoi bucățile se inversează după
     nivel (L2); cuvintele de nivel impar se desenează cu literele inversate, cu parantezele oglindite (L4).

## Fișiere
- `web/src/css/props.rs`, `web/src/style.rs`
- `web/src/layout/{build,block,flex,grid,intrinsic}.rs`
- `web/src/paint.rs`
- `web/tests/{flex,grid,style}.rs`
- `tools/web-test-server.py`
- `kernel/src/main.rs`, `tests/scenarios.txt`
- `web/README.md`

## Test
- `cargo test --release` în `web/`: cazuri scrise de noi, după exemplele din standarde.
- WPT (`tools/navigator-progres.py`): procentul pentru „flex / grid” trebuie să crească față de N1 (731 / 4025).
- **QEMU:** `navigator-n2` (pagină locală) și `navigator-public` (site-uri reale).

## Riscuri
- **Algoritmul flex are multe cazuri** (mărimea minimă automată, procente în elemente, liniile de bază). Ordinea e: întâi
  cazul obișnuit (un rând, fără wrap), apoi wrap, apoi alinierea completă.
- **Grid e mai mare decât flex.** Dacă nu încape în aceeași trecere, se face după flex, ca pas separat.
- **Testele WPT cu JavaScript** rămân picate până la N3. Procentul crește doar din testele „reftest”.

## Surse
- CSS Flexible Box Layout Module Level 1, CSS Grid Layout Module Level 1 și Level 2 (subgrid), CSS Box Alignment 3, CSS Custom Properties 1,
  CSS Values and Units 4, CSS Transforms 1 (W3C).
- Unicode Standard Annex #9 (Unicode Bidirectional Algorithm), #11 (East Asian Width), #14 (Line Breaking), CSS Writing Modes 3 §2 (`unicode-bidi`).
- Testele publice WPT (BSD-3), doar rulate.
- Cod propriu; niciun rând luat din alt navigator.

## Stare
- **7 dec:** planul (acesta). Început cu pasul 1.
- **7 dec, pașii 1–4 (flexbox) încheiați:**
  - proprietățile flex și prescurtările lor; elementele flex transformate în blocuri; textul liber = element anonim;
  - `web/src/layout/flex.rs`: algoritmul din §9 (rânduri, creștere / micșorare cu min / max, aliniere pe ambele axe,
    linia de bază, margini `auto`, direcții inverse, `wrap-reverse`, `gap`, `order`), plus lățimile intrinseci;
  - `web/tests/flex.rs`: 12 teste, toate trec; toate celelalte teste ale motorului trec;
  - WPT flex / grid: **977 / 4025** (de la 731); așezarea de bază 3285 (de la 3279); bara: **24,3 %** (de la 23,9 %);
  - QEMU: scenariul `navigator-n2` (pagina `/n2`, clic pe o legătură așezată doar prin flex) trece; `navigator`,
    `navigator-stil`, `navigator-n1` trec în continuare.
  - Urmează pasul 5 (grid).
- **7 dec, pasul 5 (grid) — prima trecere:**
  - proprietățile grid și prescurtările lor; elementele grid transformate în blocuri; `web/src/layout/grid.rs`
    (§7 grila explicită, §8 așezarea, §11 dimensionarea liniilor, alinierea); `web/tests/grid.rs`: 9 teste, trec;
  - **unealta WPT corectată:** fișierele `.xht` sunt XML; foile lor de stil sunt adesea într-o secțiune
    `<![CDATA[ ... ]]>`, pe care un cititor XML o desface. Noi le citeam ca HTML, așa că multe pagini de referință
    ieșeau fără stil (2477 de fișiere). Acum marcajele CDATA se scot înainte. Efect: unele „treceri” vechi erau
    false (testul și referința la fel de greșite) și au dispărut; multe teste corecte trec acum;
  - WPT: așezarea de bază **4810 / 14870** (de la 3285); flex / grid **893 / 4025**; bara **25,5 %**;
  - QEMU: pagina `/n2` are acum și o galerie `auto-fill` și o grilă cu zone; `navigator-n2` trece.
  - Urmează: alinierea în grid (37 / 456 în WPT), `grid-lanes` (CSS Grid 3, 158 / 1077), apoi restul flexbox.
- **7 dec, grid — a doua trecere:**
  - pictarea: `z-index` negativ sub conținutul obișnuit (CSS 2.1 anexa E), `order` și `z-index` la elementele
    flex / grid;
  - grid: înălțimile în procente față de zonă, golurile în procente, elementele absolute în zona lor;
  - `grid-lanes` (CSS Grid 3, „masonry”), direcțiile și `fit-tolerance`;
  - WPT: flex / grid **1109 / 4025** (de la 893); așezarea de bază 4866; bara **25,9 %**;
  - multe teste `grid-lanes` rămase au pagini de referință cu `transform` (pasul 6).
- **7 dec, pasul 6 — variabilele CSS:**
  - `--nume` și `var()` (cu rezervă, în prescurtări, cicluri detectate), `web/src/css/vars.rs`; test în `web/tests/style.rs`;
  - WPT: așezarea de bază **5006 / 14870** (de la 4866); bara **26,0 %**. Urmează `calc()`, apoi transformările.
- **7 dec, pasul 6 — `calc()` și transformările:**
  - `calc()`, `min()`, `max()`, `clamp()` pe lungimi și numere (`web/src/css/calc.rs`); procentul rămâne până la
    așezare (`Lp::Calc`);
  - `transform`, `transform-origin`, `translate`, `rotate`, `scale` (2D) la desen: mutări, scalări și sferturi de
    tură exacte, alte unghiuri ca patrulatere umplute; textul se mută și se scalează, nu se rotește încă;
  - WPT: transformări **220 / 1214** (de la 109); flex / grid 1117; așezarea de bază 5023 (5033 cu `calc()` singur:
    10 teste de bază pierdute la transformări, de cercetat); bara **26,3 %**;
  - QEMU: în pagina `/n2`, legătura pe care testul dă clic e pusă la locul ei prin `var()`, `calc()` și
    `translateX(100%)` împreună; `navigator-n2` trece.
- **7 dec, cele 10 teste de bază pierdute:** 7 arătau o greșeală veche — poziția statică a unei cutii absolute
  care era „inline” nu ținea seama de `text-align` (și, la `direction: rtl`, de marginea dreaptă); acum ține
  (CSS 2.1 §10.3.7). Celelalte 3 cer JavaScript și treceau doar din întâmplare. Așezarea de bază: **5030**.
- **7 dec, imaginile în flex / grid și `aspect-ratio`:**
  - imaginile puse direct într-un container flex / grid nu se desenau (pictarea le aștepta într-un rând): +53 teste;
  - `aspect-ratio` (CSS Sizing 4 §5) pentru blocuri, float-uri, cutii absolute, elemente flex și imagini, cu
    regula de creștere după conținut; teste în `web/tests/layout.rs`;
  - WPT: așezarea de bază **5095**, flex / grid **1173**; bara **26,5 %**.
- **7 dec, desenul modern:** colțuri rotunjite (`border-radius`), degradeuri (`linear-` / `radial-gradient`,
  `repeating-`), imagini de fundal (`url()`, cu `background-size`, poziție, `repeat` / `space` / `round`) și
  transparența imaginilor PNG (`png::decode_alpha`, fără schimbări la `decode`); prescurtările logice
  `border-block` / `border-inline` / `inset-block` / `inset-inline`.
  - WPT: așezarea de bază **5286** (de la 5095); bara **26,6 %**;
  - încă lipsește: fundalul `html` / `body` cu imagine pe toată pagina, mai multe straturi de fundal.
- **7 dec, navigatorul din OS descarcă imaginile de fundal:** adresele din `url()` se citesc față de foaia de stil
  care le conține (cele din `<style>` față de pagină), fiecare imagine o singură dată, după imaginile `<img>`; un PNG
  de fundal își păstrează transparența. QEMU: pagina `/n2` are acum o imagine de fundal, colțuri rotunjite și un
  degradeu; `navigator-n2` verifică descărcarea imaginii și trece.
- **7 dec, fundalul paginii:** fundalul lui `html` (sau al lui `body`, când `html` nu are) acoperă toată pagina,
  cu imagine cu tot, așezată față de elementul rădăcină (CSS Backgrounds 3 §2.11.2); `body` nu și-l mai pictează a
  doua oară. Plus o greșeală veche: marginile copiilor treceau prin elementul rădăcină și îl coborau (CSS 2.1 §8.3.1
  spune că nu trec). Teste noi în `web/tests/paint.rs` și `web/tests/layout.rs`.
  - WPT: așezarea de bază **5305** (de la 5286), niciun test pierdut; bara **26,7 %**.
- **7 dec, `::first-letter`:** prima literă a unui bloc (cu punctuația dinainte și de după, CSS 2.1 §5.12.2) primește
  stilul ei; cu `float` devine o inițială mare. Tabelul de punctuație e generat din baza de date Unicode
  (`web/src/layout/punct.rs`). Test în `web/tests/layout.rs`.
  - WPT: așezarea de bază **5662** (de la 5305, +358, niciunul pierdut); bara **27,0 %**.
- **7 dec, `line-clamp`:** textul tăiat după N rânduri, cu „…” la capăt (CSS Overflow 4 §4), plus forma veche
  `-webkit-line-clamp` din `display: -webkit-box` (folosită de multe site-uri pentru rezumate de articole);
  `display: -webkit-box` e citit ca flex (orizontal) sau bloc propriu (vertical). Test în `web/tests/layout.rs`.
  - WPT: așezarea de bază **5745** (de la 5662): +95; 11 teste `line-clamp` pierdute, care treceau doar din
    întâmplare (cer JavaScript, sau ordinea dintre `line-clamp` și `-webkit-line-clamp` în aceeași regulă). Bara **27,1 %**.
- **7 dec, fontul de test Ahem:** multe teste WPT (peste 1600 doar în CSS 2) scriu cu fontul `Ahem`, în care
  fiecare literă e un pătrat plin. Unealta WPT îl citește acum din dosarul testelor (`fonts/Ahem.ttf`; nu intră
  în repo și nici în navigatorul din OS, care la `Ahem` folosește fontul fără serife). Unitățile `ex` / `ch` țin
  seama de el (0,8 em / 1 em). Mai departe se vede ce greșește cu adevărat așezarea, nu fontul.
  - WPT: așezarea de bază **6353** (de la 5745), flex / grid **1248** (de la 1177): +694; 15 pierdute, care
    treceau din întâmplare (cer `@font-face`, fonturi descărcate de pagină). Bara **27,7 %**.
- **7 dec, contoarele CSS:** `counter-reset`, `counter-set`, `counter-increment`, `counter()` și `counters()` în
  `content` (CSS 2.1 §12.4, CSS Lists 3 §4), cu domeniile lor (un contor nou ține până la sfârșitul părintelui) și
  stilurile de numerotare cunoscute (zecimal, roman, litere, grecesc, buline). Așa se numerotează titlurile și
  secțiunile în documentații. Test în `web/tests/layout.rs`.
  - WPT: așezarea de bază **6488** (de la 6353): +140, 5 pierdute care treceau din întâmplare (`@counter-style`,
    forma bulinelor). Bara **27,8 %**.
- **7 dec, tabelele anonime:** celulele, rândurile și grupurile de rânduri puse direct într-un bloc (fără `<table>`)
  primesc un tabel anonim în jur (CSS 2.1 §17.2.1, regula 3; `inline-table` într-un element inline); titlul
  (`caption`) își păstrează lățimea și înălțimea proprii.
  - WPT: așezarea de bază **6544** (de la 6488): +62; 9 pierdute: 3 cer JavaScript, 3 sunt transformări pe un
    grup de rânduri (grupul nu are încă o cutie a lui, se notează pentru mai târziu), restul sunt cazuri cu blocuri
    în elemente inline. Bara **27,9 %**.
- **7 dec, rândurile anonime:** într-un grup de rânduri sau într-un tabel, celulele și conținutul rătăcit de lângă ele
  stau acum în același rând anonim (regula 2 din §17.2.1); o celulă anonimă cu blocuri și text le păstrează pe
  amândouă (textul nu se mai pierde). WPT: așezarea de bază **6549** (+5, niciunul pierdut).
- **7 dec, marcajul BOM:** un fișier HTML sau CSS care începe cu marcajul de ordine a octeților (U+FEFF) îl arăta ca
  un pătrățel de text și putea trece pagina în modul „quirks”; acum e ignorat, cum cer HTML §13.2.3.1 și CSS Syntax 3.
  - WPT: așezarea de bază **6623** (de la 6549), flex / grid **1269**: +95, niciunul pierdut. Bara **28,0 %**.
- **7 dec, fișierele XHTML din teste:** parserul HTML are un mod `xml` (`html::Options`) în care `<div/>` se închide
  pe loc, ca în XML; unealta WPT îl folosește pentru `.xht` / `.xhtml`. Nu e un parser XML complet.
  WPT: așezarea de bază **6632**, flex / grid **1289** (+29, niciunul pierdut).
- **7 dec, culorile moderne:** `lab()`, `lch()`, `oklab()`, `oklch()` și `color()` (CSS Color 4 §8–§10; Tailwind 4
  își scrie toată paleta în `oklch`), culorile de sistem învechite (§6.3) și rotunjirea canalelor la desen (înainte
  erau trunchiate: o diferență de 1 la multe culori `hsl()`). `web/src/css/colorspace.rs`, cu teste.
  - WPT: așezarea de bază **6784** (de la 6632): +154, 2 pierdute (culori mult în afara gamei). Bara **28,1 %**.
- **7 dec, `color-mix()`:** amestecul a două culori într-un spațiu dat (CSS Color 5 §2: `srgb`, `srgb-linear`, `lab`,
  `lch`, `oklab`, `oklch`, `hsl`, `xyz`), cu alfa premultiplicat și metodele de nuanță. Tailwind 4 își scrie așa
  transparența (`bg-black/50` = `color-mix(in oklab, … 50%, transparent)`). Teste în `colorspace.rs`.
  WPT: +2 (testele `color-mix` cer mai ales JavaScript), 1 pierdut (`currentcolor` în amestec, încă nesuportat).
- **7 dec, căderea pe docs.python.org (stiva):** navigatorul cădea în QEMU (page fault la ~68 KB sub vârful stivei de 64 KB).
  Cauza: tabelul anonim (pasul „tabele anonime”) construia două stiluri întregi direct în `children_of`, funcția care se
  apelează o dată pe fiecare nivel al arborelui, deci fiecare nivel ocupa 6,4 KB de stivă. Stilurile cutiilor anonime se
  fac acum într-o funcție separată (`anon_style`, neinlinată); `children_of` ocupă 128 de octeți. Pagina se desenează
  nativ cu 8 KB de stivă; 60 de niveluri de `<div>` încap în 64 KB. QEMU: navigator, navigator-n2, navigator-public trec.
- **7 dec, mai multe straturi de fundal:** `background` și `background-image / -repeat / -size / -position` acceptă liste
  separate prin virgulă (CSS Backgrounds 3 §2.2): primul strat e deasupra, listele mai scurte se repetă, culoarea doar în
  ultimul strat. Navigatorul descarcă imaginile tuturor straturilor. WPT: +6 (`background-image-00x`,
  `order-of-images`), 0 pierdute. QEMU: navigator, navigator-n2, navigator-public trec.
- **7 dec, imagini SVG:** modul nou `web/src/svg.rs` (scris de noi după specificația SVG): forme, căi cu toate
  comenzile (și arce), grupuri, `use`, transformări, `viewBox` / `preserveAspectRatio`, umplere și contur; desenat cu
  rasterizatorul fonturilor. Fundalurile SVG se desenează la mărimea plăcii (dimensiunile naturale lipsă după CSS
  Images 3 §5.3), `<img>` SVG la mărimea implicită. Navigatorul descarcă și SVG (`image/svg+xml`); pagina `/n2` are o
  stea SVG peste un degrade (scenariul cere „imaginea de fundal 2 (SVG)”). WPT: **+210** (187 în
  `background-size`), 3 pierdute: teste care treceau doar pentru că imaginea SVG nu se încărca (`alignment-baseline`
  nesuportat; `<img>` SVG fără dimensiuni într-un flex pe coloană, care ar trebui să ia lățimea containerului).
  Bara **28,3 %**. QEMU: navigator, navigator-n1, navigator-n2, navigator-public trec.
- **7 dec, `<svg>` direct în pagină:** elementul `<svg>` din HTML devine un element înlocuit desenat cu modulul SVG la
  mărimea cutiei lui (mărimea naturală din `width` / `height` / `viewBox`). Unealta WPT nu mai refuză paginile cu SVG
  (doar MathML). WPT: +135 (100 în `css-transforms`), 0 pierdute. Tot acum: elementele înlocuite cu `display: block`
  (de ex. `img { display: block }`) nu se desenau deloc — se desenează: +20, 3 pierdute (scriere verticală, nesuportată,
  care trecea doar pentru că imaginea lipsea din ambele). Bara **28,6 %**.
- **7 dec, degradeuri și modele în SVG:** `linearGradient`, `radialGradient` (focar, unități, transformare,
  `spreadMethod`, `href`) și `pattern` (placa desenată la scara ecranului pe fiecare axă, apoi repetată). WPT: **+103**
  (testele `css-transforms/matrix` și `transform-origin` își desenează pătratul de verificare cu un model), 0 pierdute.
  Bara **28,9 %**.
- **7 dec, SVG cu stilurile paginii, `data:`, imagini bloc:** transformarea CSS pe formele SVG (bate atributul),
  `transform-origin` (atribut / CSS, implicit 0 0 prin foaia agentului) și `transform-box: fill-box` (proprietate nouă);
  `width` / `height` ale `<svg>`-ului din pagină devin mărimea lui CSS. Un element înlocuit cu `display: block` își
  păstrează mărimea proprie (nu se mai întinde pe lățime cu înălțimea 0). Blocurile anonime sunt sărite la procentele
  de înălțime (CSS 2.1 §9.2.1.1). Adrese `data:` (modul nou `dataurl`, base64 / procente) în unealta WPT și în
  navigator; GIF-urile își păstrează transparența (`gif::decode_alpha`), iar navigatorul desenează PNG-urile și
  GIF-urile din `<img>` cu transparența lor. WPT: **+121**, 1 pierdut (`background-image-no-repeat-does-not-wrap`:
  imaginea `data:` se vede acum, dar o cutie absolută cu `will-change` nu e tăiată de `overflow: hidden` al părintelui
  poziționat — defect de tăiere de reparat). Bara **29,2 %**. QEMU: navigator, n1, n2, stil, web, navigator-public trec.
- **7 dec, tăierea `overflow` pentru cutiile poziționate:** o cutie cu `overflow` taie acum și descendenții poziționați
  al căror bloc conținător e ea sau e în ea (CSS 2.1 §11.1.1); cei absoluți cu blocul conținător mai sus scapă.
  `overflow` pe rădăcină sau pe `body` (propagat) ține de fereastră și nu taie (CSS Overflow 3 §3.3).
  `overflow-clip-margin` (proprietate nouă: cutia și marginea tăierii pentru `overflow: clip`). WPT: +27, 2 pierdute
  (amândouă cer JavaScript și treceau din întâmplare). Bara **29,2 %**.
- **7 dec, `fill` / `stroke` din foile de stil pentru SVG:** proprietățile de pictare SVG (`fill`, `stroke`,
  `stroke-width`, opacitățile, `fill-rule`, capetele și îmbinările, `stroke-miterlimit`, `vector-effect`) intră în
  cascada CSS; atributele cu același nume sunt indicii de prezentare (SVG 2 §6.6), deci regulile paginii le bat.
  `vector-effect: non-scaling-stroke` ține grosimea liniei în pixeli. WPT: +2 (unul pierdut pe drum și recâștigat).
- **7 dec, grid-lanes: repetări automate cu piste intrinseci, `auto-fit`, direcția `normal`:** `repeat(auto-fill, auto)`
  (și `min-content`, `max-content`, `fit-content`, amestecate) numără repetările din mărimile ipotetice ale pistelor,
  cu toate elementele socotite auto-plasate (CSS Grid 3 §3.1.1); `auto-fit` strânge benzile goale (§3.3.1);
  `grid-lanes-direction: normal` (inițial) face benzi pe rânduri când e dat doar `grid-template-rows` (§2.3).
  Tot acum: spațiile de la capătul rândului nu mai intră în lățimea max-content (CSS Text 3 §4.1.3), iar un cuvânt
  se măsoară împreună cu capetele inline care se închid după el (marginea negativă din `firefox-bug-1881495`).
  WPT: +144, 20 pierdute (17 subgrid în grid-lanes, încă nefăcut, și 3 cu JavaScript — treceau din întâmplare).
  Capturile QEMU navigator / n1 / stil s-au schimbat: celulele de tabel nu mai țin spațiul final. Bara **29,4 %**.
- **7 dec, pictarea elementelor flex / grid și textul generat flex:** fiecare element flex / grid se pictează întreg,
  ca un inline-block, în ordinea dată de `order` (CSS Flexbox 1 §5.4, CSS Grid 1 §9), nu „turtit” (toate fundalurile,
  apoi tot conținutul); `::before` / `::after` cu `display: flex` / `grid` își păstrează textul ca element anonim.
  WPT: +16, 0 pierdute.
- **7 dec, poziția statică a elementelor absolute din grid și flex:** cu inset-urile `auto`, un copil absolut al unui
  grid se aliniază după `align-self` / `justify-self` în aria lui (grid-ul e blocul conținător) sau în cutia de
  conținut a grid-ului (CSS Grid §9, CSS Align 3); al unui flex, după `justify-content` și `align-self`, ca singurul
  element (Flexbox §4.1). `safe` la `align-self` / `justify-self`: cutia care nu încape stă la început.
  WPT: +43, 4 pierdute (JavaScript, mod vertical — nefăcut, un test „tentative”).
- **7 dec, dreapta-la-stânga în grid / flex și proprietățile logice:** un grid sau flex cu `direction: rtl` își
  oglindește elementele (prima coloană / primul element la dreapta), cu ariile elementelor absolute; proprietățile
  `*-inline-start` / `*-inline-end` / `*-inline` (margini, padding, chenare, inset) își schimbă partea în elementele
  `rtl` (CSS Logical 1 §4), cu ordinea din cascadă păstrată. WPT: +13, 7 pierdute (toate cu scriere verticală, încă
  nefăcută; treceau din întâmplare). Bara **29,5 %**.
- **7 dec, spațiile de la capăt în `pre-wrap`:** spațiile păstrate de la capătul rândului nu mai împing textul pe rândul
  următor și „atârnă” când n-ar încăpea (CSS Text 3 §4.1.3): atunci nu mai contează la `text-align`, dar se pictează.
  WPT: +28, 0 pierdute.
- **7 dec, unitatea `lh` și `line-clamp: auto`:** `lh` = înălțimea rândului elementului (CSS Values 4), și în `calc()`;
  `line-clamp: auto` păstrează rândurile care încap în `height` / `max-height` (CSS Overflow 4 §4.3), cu „…” la
  ultimul. WPT: +33, 6 pierdute (toate cu script: treceau din întâmplare).
- **7 dec, `width` / `min-width` / `max-width`: `min-content`, `max-content`, `fit-content`, `fit-content(L)`** (CSS Sizing 3
  §3.2, CSS Sizing 4): cuvintele-cheie se rezolvă înainte de așezare, din lățimile intrinseci ale conținutului;
  `fit-content` = încadrarea între min și max-content. WPT: +81, 34 pierdute (subgrid / grid-lanes și scrisul vertical,
  care treceau din întâmplare). Bara 29,5 % → 29,6 %.
- **7 dec, `aspect-ratio` în grid și în lățimile intrinseci:** un element de grid fără înălțime își ia înălțimea din
  raport (și lățimea din înălțime), iar alinierea `normal` se poartă ca `start` (CSS Grid §6.6); o înălțime fixă cu raport
  dă lățimea min-content; `min-height` / `max-height` se transferă pe lățime (CSS Sizing 4 §5.1). WPT: +25, 2 pierdute
  (una cu `overflow: auto` în grid, una subgrid în grid-lanes). Bara 29,6 %.
- **7 dec, `aspect-ratio` la elementele flex:** un element întins pe un singur rând cu înălțime definită își ia lățimea din
  raport; într-o coloană, lățimea deja rezolvată dă înălțimea de bază (CSS Flexbox §9.2 pasul 3E). WPT: +7, 0 pierdute.
- **7 dec, linia de bază în tabele:** celulele cu `vertical-align: baseline` se aliniază pe linia de bază a rândului
  (prima lor linie; celulele goale nu participă), rândul crește cât trebuie, iar un `inline-table` stă în rând pe linia
  de bază a primului său rând (CSS 2.1 §17.5.3). WPT: +33, 0 pierdute.
- **7 dec, `table-layout: fixed` și coloanele `<col>` / `<colgroup>`:** lățimile coloanelor vin din `<col>`, apoi din
  celulele primului rând, iar restul se împarte egal (CSS 2.1 §17.5.2.1); tabelul crește dacă nu încap. În așezarea
  automată, lățimea unui `<col>` e un minim. WPT: +50, 2 pierdute (`overflow` pe rând, un `calc` în tabel fix).
- **7 dec, legendele tabelului și părțile rătăcite:** `<caption>` stă în afara chenarului și fundalului tabelului, cât
  toată lățimea lui (CSS 2.1 §17.4); părțile de tabel ajunse într-o celulă anonimă primesc un tabel anonim al lor
  (§17.2.1). WPT: +15, 0 pierdute.
- **7 dec, fundalul grupurilor de rânduri:** culoarea de fundal a unui `<tbody>` / `<thead>` / `<tfoot>` (sau
  `display: table-row-group`) se desenează sub rândurile lui (CSS 2.1 §17.5.1, stratul 3). WPT: +21, 0 pierdute.
- **7 dec, `line-clamp`: „…” încape în rând și blocurile tăiate își păstrează marginea de jos:** cuvintele de la capăt
  pleacă până la o oportunitate de rupere ca să încapă „…” (CSS Overflow 4 §4.4); blocurile care conțin punctul de tăiere
  se termină cu padding-ul și chenarul lor de jos, care contează și la `line-clamp: auto`; un `min-height` peste
  `max-height` câștigă. WPT: +11, 0 pierdute.
- **7 dec, prefixele de spațiu de nume în XHTML:** în paginile XML, `<svg:svg xmlns:svg="…/2000/svg">` și copiii
  `svg:rect` etc. devin elemente SVG (prefixul legat de SVG, MathML sau XHTML se scoate înainte de construirea
  arborelui). WPT: +35, 0 pierdute.
- **7 dec, poziționarea absolută: margini auto și dreapta-la-stânga:** cu ambele inseturi date, marginile `auto` iau
  spațiul rămas (centrare; CSS 2.1 §10.3.7, §10.6.4; negativ: pe partea de sfârșit); o casetă de bloc cu inseturi
  `auto` într-un container `rtl` pornește de la marginea dreaptă. WPT: +20, 0 pierdute.
- **7 dec, `border-collapse: collapse`:** fiecare latură de celulă primește chenarul câștigător dintre celule, rânduri,
  grupuri de rânduri și tabel (CSS 2.1 §17.6.2.1: `hidden` câștigă, apoi cel mai lat, apoi stilul, apoi originea);
  celula păstrează jumătate din fiecare latură, tabelul jumătate din marginile exterioare (fără padding), iar chenarul
  întreg se desenează centrat pe linia grilei. Coloanele (`<col>`) nu participă încă. WPT: +95, 5 pierdute (toate
  schimbă chenarul din JavaScript, pe care testele de imagine nu-l rulează).
- **7 dec, coloanele în chenare unite și fundalul coloanelor:** `<col>` și `<colgroup>` participă la alegerea
  chenarului (după rând și grup de rânduri, înaintea tabelului), iar culoarea lor de fundal se desenează sub rânduri,
  în celulele coloanei (CSS 2.1 §17.5.1). WPT: +50, 6 pierdute (schimbări din JavaScript).
- **7 dec, `line-height: normal` din metricile fontului:** înălțimea normală a rândului e urcarea + coborârea + spațiul
  dintre rânduri ale fontului (CSS Inline 3 §5.1), nu 1,2 em. Unitatea `lh` folosește încă 1,2 em la `normal` (stilul
  nu are acces la fonturi). WPT: +63, 7 pierdute (3 cu `lh` la `normal`).
- **7 dec, înălțimea tabelului:** o înălțime (cu min / max) peste ce cer rândurile le crește, proporțional cu înălțimea
  lor (egal când n-au), ca înălțime a casetei cu chenar. Multe referințe WPT sunt tabele cu înălțime: WPT +52,
  0 pierdute. Bara trece de 30 %.
- **7 dec, `display: run-in`:** un run-in urmat de un bloc în flux (sau de un element de listă; spațiile albe
  restrânse, elementele ascunse, plutitoare sau poziționate absolut dintre ele nu contează) devine prima cutie
  inline a acelui bloc. Rămâne bloc dacă are un bloc în el sau dacă urmează altceva. Inspirație: CSS 2.1 §9.2.3 și
  CSS Display 3. WPT +24. Au căzut 9 teste care mergeau înainte doar din noroc: își schimbă pagina din JavaScript,
  pe care rularea WPT nu îl execută.
- **7 dec, spații `pre-wrap` și `break-all`:** în `pre-wrap`, spațiile de la o rupere de rând ușoară atârnă mereu,
  deci nu mai mută textul aliniat la dreapta sau la centru. Înainte de un `<br>` sau la sfârșitul blocului atârnă
  doar când ar depăși rândul (CSS Text 3 §4.1.3). `word-break: break-all` umple întâi rândul cu începutul
  cuvântului, apoi rupe. `word-break: break-word` e acum separat: rupe un cuvânt doar când acesta nu încape altfel,
  ca `overflow-wrap: anywhere`. WPT +8. A căzut 1 test care mergea înainte din noroc (`wrap-inside`, proprietate
  pe care motorul nu o are încă).
- **7 dec, ruperea rândurilor:** câteva lucruri noi:
  - Proprietatea `line-break: anywhere` e acum citită: textul se poate rupe între oricare două caractere, chiar
    înaintea unui spațiu păstrat care nu mai încape pe rând.
  - În `break-spaces`, un spațiu care nu încape după un cuvânt `break-all` mută pe rândul următor ultima literă a
    cuvântului, împreună cu spațiul.
  - Un cuvânt lung singur pe rând se rupe acum și el, dacă stilul permite ruperea în cuvânt.
  - Ruperea nu mai taie un grup de caractere legate (emoji compuse, semne diacritice combinate).
  - Lățimea minimă a conținutului ține cont de `anywhere` și `break-all`.
  - Eroare reparată: după ce un cuvânt era rupt de două ori, ultimele bucăți de text dispăreau.

  WPT +68. A căzut 1 test care mergea înainte din noroc (`wrap-inside`).
- **7 dec, unitățile `ch` / `ex` și cuvintele peste marginile cutiilor:**
  - Unitățile `ch` și `ex` se iau acum din fontul real al familiei: lățimea cifrei „0” și înălțimea literei „x”. Înainte erau fixe, 0,5 em. Rularea WPT încarcă fonturile înaintea stilului; navigatorul le încărca deja la pornire.
  - Un float întâlnit în mijlocul unui rând încape doar dacă încape și textul de după el, până la următorul loc unde rândul se poate rupe. Dacă textul nu încape, rândul se rupe la locul de rupere de dinainte, iar float-ul trece pe rândul următor.
  - Un cuvânt continuat peste marginea unei cutii inline (de exemplu `dog</u>.`) e măsurat întreg când se verifică dacă încape, inclusiv marginile negative ale cutiei.

  WPT: +51 teste câștigate, 6 căzute. Testele căzute mergeau înainte doar din noroc, datorită vechii valori pentru `ch`: 4 sunt cu ellipsis și line-clamp, 2 cu fonturi web, pe care motorul nu le încarcă încă.
- **7 dec, aliniere verticală ușoară a literelor:** marginile orizontale ale conturului unei litere (vârful,
  baza, barele) cad acum pe pixeli întregi față de linia de bază. Punctele dintre ele se mută proporțional. Este
  ideea hinting-ului „slight” din randoarele de pe desktop; codul e scris de la zero. Literele au margini mai
  clare, iar fontul de test Ahem acoperă exact pătratele pe care le acoperă un browser. WPT +75, 0 pierdute.
- **7 dec, `rec2020` și rotații de tură întreagă:** culorile `color(rec2020 …)` se decodează cu puterea simplă
  2,4, cum cere acum CSS Color 4 §10.7. O rotație de un sfert de tură întreg (90°, 180°, 360°) dă exact 0 și ±1 în
  matrice, așa că rotate(360deg) nu mai desenează textul prin calea transformată. WPT +16, 0 pierdute.
- **7 dec, marcatorul unui element de listă gol:** un element de listă fără conținut, cu marcator în afară, are
  acum înălțimea unui rând: marcatorul își face un rând al lui, cu spațiul dintre rânduri inclus. Rândul servește
  și ca linie de bază pentru cutia inline-block sau celula care îl cuprinde. Așa fac și browserele. WPT +6,
  0 pierdute.
- **7 dec, `aspect-ratio` la blocuri:**
  - Un bloc cu lățime automată, înălțime fixă și `aspect-ratio` își ia lățimea din raport (CSS Sizing 4 §5.1).
  - Cu `auto <raport>`, raportul se aplică pe caseta de conținut, chiar și cu `box-sizing: border-box`. Asta e
    valabil și pentru imagini fără raport propriu.
  - O înălțime minimă sau maximă dată în procente trece și ea prin raport în lățime, când înălțimea blocului
    părinte e cunoscută.

  WPT +17, 0 pierdute.
- **7 dec, canvas, iframe gol și poziția statică a blocurilor absolute:**
  - Rularea WPT nu mai sare paginile cu `<canvas>` sau cu un `<iframe>` fără adresă. Fără scripturi, canvasul
    rămâne gol, iar iframe-ul gol arată about:blank; ambele se desenează ca simple cutii.
  - Mărimea naturală a unui canvas vine din atributele `width` / `height` (implicit 300 × 150). Aceste atribute
    nu mai sunt tratate ca indicii de stil.
  - Un element absolut de tip bloc aflat după text pe rând pornește, ca orice bloc, de la începutul rândului și
    sub rândul acela.
  - Înălțimile în procente ale elementelor înlocuite se calculează față de înălțimea definită a blocului care le
    cuprinde, atât pe rânduri, cât și la măsurarea lățimilor intrinseci.

  WPT +72. Au căzut 2 teste care mergeau înainte din noroc: unul folosește JavaScript, celălalt un font web.

- **7 dec (poziționare relativă și scriere dreapta-stânga):**
  - Deplasările relative în procente se calculează față de blocul care cuprinde cutia, nu față de fereastră.
    Un procent pe verticală contează ca `auto` când înălțimea acelui bloc depinde de conținut.
  - Cutiile absolute cu poziție „statică” se mută odată cu blocurile și cu cutiile inline relative din jurul lor.
  - Un bloc cu lățime fixă, într-un bloc scris de la dreapta la stânga, stă lipit de marginea din dreapta.
    Marginea din stânga cedează. Contează direcția blocului care îl cuprinde, nu direcția lui.

  WPT +41, -4 (net +37). Cele 4 teste căzute mergeau înainte din noroc: două folosesc JavaScript, două scrierea
  verticală, pe care încă nu o avem.

- **7 dec (margini și min-height / max-height):**
  - Marginea de jos a ultimului copil trece prin marginea de jos a părintelui, chiar dacă părintele are min-height.
    Asta se întâmplă doar când min-height sau max-height nu schimbă înălțimea.
  - Când min-height sau max-height schimbă înălțimea, marginea copilului rămâne înăuntru și nu mai împinge nimic.
  - Un bloc gol cu `height: 0` lasă marginile să treacă prin el, ca un bloc gol cu înălțime automată.

  WPT +15, nicio pierdere.

- **7 dec (blocuri noi lângă elementele flotante):**
  - Un bloc care începe un context nou are lățimea fixă (de exemplu `overflow: hidden`). El coboară sub elementele
    flotante până încape lângă ele.
  - Verificarea se face pe toată înălțimea blocului, când aceasta e cunoscută, nu doar la marginea lui de sus.
  - Marginea de la începutul rândului contează la potrivire. Cea de la capăt contează doar dacă e negativă.

  WPT +13, nicio pierdere.

- **7 dec (margini după `clear`):**
  - Marginile care urmează după o cutie goală mutată de `clear` rămân în părinte. Ele nu mai trec prin marginea lui
    de jos.
  - Cutia goală mutată de `clear` nu mai păstrează marginea ei de jos.

  WPT +3, nicio pierdere.

- **7 dec (tabele):**
  - Două chenare de tabel la fel de late și de același stil se întâlnesc. Câștigă celula din stânga, sau din dreapta
    în scrisul de la dreapta la stânga. Pe verticală câștigă celula de deasupra.
  - Un tabel inline sau flotant își ia înălțimea cerută. Dacă rândurile lui au nevoie de mai mult loc, înălțimea
    crește cât e nevoie.

  WPT +12, nicio pierdere.

- **7 dec (`clip: rect()`):**
  - Proprietatea CSS 2.1 `clip` taie o cutie poziționată absolut și tot ce e în ea. Forma este
    `rect(sus, dreapta, jos, stânga)`, cu virgule sau fără, iar `auto` înseamnă marginea cutiei.
  - Pe cutiile care nu sunt poziționate absolut, `clip` nu are efect.

  WPT +45. A căzut un test care mergea din noroc: folosește JavaScript ca să scoată tăierea.

- **7 dec (fundaluri în tabele, tabele de la dreapta la stânga):**
  - Grupurile de rânduri (`tbody`, `thead`...) își desenează și imaginile de fundal, nu doar culoarea. Imaginea se
    așază pe toată suprafața grupului și apare sub fiecare rând.
  - La fel pentru coloane și grupuri de coloane: imaginea se așază pe toată coloana.
  - Într-un tabel scris de la dreapta la stânga, prima coloană stă în dreapta. Chenarele comune se aleg tot după
    începutul rândului.

  WPT +29, nicio pierdere.

- **7 dec (`background-attachment: fixed`):**
  - O imagine de fundal `fixed` se așază față de fereastră, nu față de cutie, și rămâne pe loc la derulare.
  - Proprietatea se citește și din forma scurtă `background`.
  - Într-o cutie transformată, sau în interiorul uneia, `fixed` se comportă ca `scroll`, cum cere standardul.

  WPT +16. A căzut un test provizoriu („tentative”) care trecea din noroc: el folosește `will-change`, pe care
  încă nu îl avem.

- **7 dec (rădăcina și imagini în conținutul generat):**
  - Chenarul elementului `html` se desenează și atunci când fundalul lui a trecut pe toată pânza paginii.
  - `content: url(...)` în `::before` / `::after` pune imaginea în text, între bucățile de text generat. Și navigatorul
    din sistem încarcă aceste imagini. O imagine care nu se încarcă este lăsată deoparte.

  WPT +18, nicio pierdere.
- **7 dec (min / max pe tabele, coloane și procente):**
  - `min-height` în procente se calculează față de un părinte cu înălțime fixă (o cutie goală nu mai dispare).
  - Înălțimea dată unei cutii este întâi limitată de min / max, iar copiii o folosesc pe cea limitată.
  - Tabelele respectă `min-width` / `max-width`; legenda (caption) respectă min / max pe ambele axe.
  - `min-height` pe tabel lungește rândurile; o coloană ia `min-width` / `max-width` ca lățime.
  - Un inline-block primește înălțimea părintelui pentru procente; o celulă goală are linia de bază jos.
  - Un `<iframe>`, `<video>` sau `<svg>` fără proporție proprie păstrează lățimea implicită (300) când i se dă
    doar înălțimea.
  - Un conținut prea lat pentru linia îngustată de un float coboară sub float (CSS 2.1 §9.5). Textul care nu
    are voie să se rupă (`nowrap`, `pre`) rămâne lângă float, cum fac și browserele.
  - Absolut cu `left` și `right` date amândouă, într-un bloc dreapta-stânga: cedează `left`.
  - `text-align: start / end` urmează direcția (în dreapta-stânga, `start` = dreapta); `match-parent` ia alinierea
    părintelui; `text-align-last` nou; `dir=auto` ia direcția după prima literă cu direcție.
  - Pierderi acceptate: ~7 teste bidi care treceau din noroc (textul arab / ebraic nu e încă reordonat, UAX#9).
- **7 dec (text bidirecțional, pasul 8):**
  - `web/src/bidi.rs`: algoritmul UAX #9 scris de noi (clase pe intervale, regulile X, W, N, I și ordinea L2).
  - Textul unui paragraf primește niveluri; cuvintele de nivel impar se desenează inversat, cu parantezele oglindite.
  - O casetă în linie tăiată de reordonare apare în mai multe bucăți; marginile ei stau după direcția ei.
  - `unicode-bidi`, `<bdo>`, `<bdi>`, `dir=auto`; `text-indent` pe partea dreaptă în dreapta-stânga.
  - Pierderi acceptate: tab-urile în dreapta-stânga (2 teste) și un test „tentative”.
- **7 dec (bidi, pasul 2):** un `<br>` sau un rând nou păstrat încheie paragraful bidi; cu `plaintext` fiecare paragraf
  își ia direcția și alinierea de la prima literă cu direcție; `bidi-override` pe un bloc acoperă tot textul lui;
  caracterele de formatare nu mai ocupă loc nici la măsurarea lățimii.
- **7 dec (subgrid, CSS Grid 2 §9):**
  - `grid-template-columns / -rows: subgrid` (cu nume de linii, `repeat(n, …)` și `repeat(auto-fill, …)` de nume),
    și în prescurtările `grid-template` / `grid`.
  - Un subgrid ia liniile părintelui pe porțiunea pe care o acoperă; marginea, chenarul și umplutura lui micșorează
    liniile de la capete, iar diferența de spațiu (`gap`) se împarte pe laturile interioare.
  - Elementele subgridului contribuie la mărimea liniilor părintelui (și când părintele e `grid-lanes`); numele de
    linii ale părintelui trec în subgrid; fără linii implicite pe axa subgrid.
  - Tot în grid: `span n nume` caută liniile cu acel nume; minimul automat al unui element e limitat de maximul fix
    al liniei lui (§6.6).
  - WPT flex / grid **1567** (de la 1520). Pierderi acceptate: 11 teste `grid-lanes/subgrid` care treceau din noroc
    (când `subgrid` era ignorat); subgridul de tip `grid-lanes` în alt `grid-lanes` nu e făcut încă.
- **7 dec (spațiile ideografice):** U+3000 și celelalte spații speciale (CSS Text 3 §4.1.3: U+1680, U+2000–U+200A,
  U+202F, U+205F) nu se mai lipesc de cuvinte: sunt păstrate, permit ruperea rândului după ele și „atârnă” la capătul
  rândului (nu contează la lățime și la aliniere, dar se desenează). WPT așezarea de bază **8276** (+22), 0 pierdute.
- **7 dec (rândurile în chineză / japoneză):**
  - Un caracter lat (ideogramă, kana, hangul, forme „fullwidth”, UAX #11) pe care fontul nu îl are ocupă 1 em, ca în
    fontul de rezervă pe care pagina îl așteaptă (înainte lua lățimea pătratului gol, mai îngust).
  - Ruperea rândului lângă ideograme respectă clasele UAX #14: niciun rând nu începe cu o închidere sau un semn de
    oprire (CL, CP, EX, IS, NS) și niciunul nu se termină cu o deschidere (OP); `line-break: loose` permite totuși
    începutul cu semnele de repetare, `ー`, `・`, `：`, `！`, `？`.
  - WPT așezarea de bază **8443** (de la 8276): +171. Pierderi acceptate: 4 teste `text-spacing-trim` și
    `hanging-punctuation` (funcții nefăcute) care treceau din noroc cu pătratele mai înguste. Bara **30,8 %**.
- **7 dec (aspect-ratio și `<picture>`):**
  - Lățimea intrinsecă a unei casete cu `aspect-ratio` vine din înălțimea fixă (sau o lățime minimă din `min-height`),
    fără să coboare sub conținut cât timp `min-width` e `auto`; nu pentru părțile de tabel.
  - O imagine într-un flex pe coloană ia înălțimea din `aspect-ratio` când acesta înlocuiește raportul pozei.
  - `<picture>` / `<source srcset>` și `<img srcset>`: se alege prima sursă cu format cunoscut (`1x` sau prima
    variantă), în navigator și în unealta WPT (`html::image_url`).
  - WPT: așezarea de bază **8456**, flex / grid **1568** (+14, niciunul pierdut).
- **7 dec (linia de bază în grid):** `align-self / align-items: baseline` într-un grid: elementele care încep în
  același rând își aliniază prima linie de bază (Box Alignment 3 §9.3); deplasarea fiecăruia contează și la înălțimea
  rândului. Elementele cu înălțime în procente rămân la început. Flex / grid **1572**: +11. Pierderi acceptate: 7
  teste (`grid-lanes` cu linie de bază, încă nefăcută acolo, și un subgrid) care treceau doar pentru că și
  referința, scrisă cu grid, ignora linia de bază.
- **7 dec (float-uri, CSS 2):** un rând mai înalt decât textul (cu inline-block-uri) ocolește float-urile de pe toată
  înălțimea lui, nu doar de la vârf; un float care are alt float în stânga lui, chiar în afara blocului părinte, coboară
  când nu încape (regula 7 din CSS 2.1 §9.5.1); un tabel coboară sub float-urile lângă care nu încape nici la lățimea
  lui minimă; spațiile de la capăt nu mai împing un float pe rândul următor. Ordinea de desenare: elementele poziționate
  din interiorul unui float (nepoziționat) se desenează cu contextul părintelui, deasupra conținutului (CSS 2.1
  Anexa E). În fișierele XHTML, `&gt;` din `<style>` se decodează (XML nu are text brut), deci selectorii `a > b` din
  testele CSS 2 se aplică acum. `text-indent` intră în lățimea minimă a primului rând. Inline-urile cu
  `position: relative` își mută textul (și cele din alt inline). Un rând prea lung pentru linie iese pe partea de
  final: în dreapta-la-stânga, spre stânga (CSS Text 3 §6.1). Fundalurile inline-urilor de pe un rând se desenează de la
  cel exterior spre cel interior. Așezare **8496** (+40). Pierdere acceptată: `position-sticky-hyperlink` (cere JS
  pentru derulare).
- **7 dec (conținut generat, inline-uri tăiate):** partea unui inline de după un bloc din interiorul lui nu mai are
  marginea, chenarul și spațiul interior din stânga, iar partea dinainte nu le are în dreapta (CSS 2.1 §9.2.1.1).
  Numerotarea armeană (mare / mică) și georgiană, sisteme aditive (CSS Counter Styles 3 §6.1). `::before` / `::after`
  cu `display: list-item` primesc marcaj; cele cu `display: table-cell` într-un rând devin celule (sau stau într-o
  celulă anonimă). Așezare **8518** (+22), nicio pierdere.
- **7 dec (text: justify, spații):** `text-align: justify` se vede acum: fiecare spațiu întins e o bucată separată,
  deci cuvintele se desenează unde le pune justificarea (înainte lățimea se calcula, dar textul rămânea lipit).
  `text-justify: none` oprește justificarea; tab-urile păstrate nu se întind și doar conținutul de după ultimul tab
  se justifică (CSS Text 3 §7.1.1); spațiul fără întrerupere și ceilalți separatori de cuvinte (etiopian, egeean,
  ugaritic, fenician) se întind și ei (§7.2). Un spațiu după ZWSP nu se mai contopește; un spațiu contopit care
  poate rupe rândul lasă ruptura pe spațiul cu care s-a unit. `capitalize` nu mai face majusculă la o literă care
  continuă un cuvânt peste marginea unui inline. `text-indent` negativ intră în lățimea minimă, iar lățimea maximă
  nu mai scade sub cea minimă. Așezare **8544** (+26), nicio pierdere.
- **7 dec (liste, tabele):** marcajul `list-style-position: inside` e acum o cutie inline la începutul primului rând
  (sau pe un rând al lui, înaintea unui prim bloc), cu spațiile păstrate și fără marginile elementului (CSS Lists 3
  §3.1). Fiecare element de listă crește singur contorul `list-item`; coloanele de tabel intră în contoare. Spațiile
  goale dintre celule nu mai fac celule anonime; rândurile fără celule nu mai au fundal, iar chenarul unui rând nu se
  desenează în modelul separat (CSS 2.1 §17.2.1, §17.5.1). Așezare **8569** (+25). Pierderi acceptate:
  `li-with-overflow-hidden-change-list-style-position-001` (cere JS, trecea din întâmplare) și
  `list-marker-symbol-bidi` (marcaj în text cu `bidi-override`).
- **7 dec (`@import`, `::first-line`):** foile din `<style>` își aduc acum și ele foile `@import` (cu media
  potrivită, până la patru niveluri), în navigator și în bancul WPT; adresele `url()` din `<style>` se rezolvă față
  de pagină. `::first-line` există: culoarea lui ajunge pe primul rând al blocului (sau al primului copil-bloc), la
  textul care își ia culoarea de la element (CSS 2.1 §5.12.1); containerele flex / grid nu au prim rând. Fontul
  diferit pe primul rând nu e încă făcut. `counter()` / `counters()` cu argumente în plus fac declarația invalidă.
  Așezare **8616** (+47), nicio pierdere. Sărite: testele `@charset` cu Shift_JIS (cer un tabel de codificare).
- **7 dec (monospace, tabele absolute):** mărimile de font date prin cuvinte-cheie (`medium`, `small`…, și cele
  moștenite din ele) urmează familia: `monospace` singur are `medium` = 13px, ca în browsere; o lungime (`2em`,
  `20px`) rămâne cum e. Un tabel poziționat absolut cu `left` și `right` nu se mai întinde: lățimea lui automată e
  cea a conținutului (CSS Tables 3 §3.9.1). Așezare **8624** (+8), flex / grid 1573 (+1), nicio pierdere.
- **7 dec (float-uri și clearance):** un bloc care începe un context nou (`overflow: hidden`, `flow-root`) coboară
  sub float-uri și când lățimea lui e în procente, sau când e automată dar marginea de început, spațiul interior și
  chenarul nu încap lângă float. O cutie goală cu clearance își păstrează marginile: se unesc cu ale fraților de după,
  socotite de unde ar începe marginea ei de sus, dar nu trec prin marginea de jos a părintelui (CSS 2.1 §8.3.1).
  Așezare **8630** (+6), flex / grid 1574 (+1), nicio pierdere.
- **7 dec (tab-uri, `tab-size`, `attr()`):** un tab păstrat ajunge la următorul punct de tab (la fiecare `tab-size`
  de la marginea blocului, măcar o jumătate de `ch` mai departe), nu mai e o lățime fixă de 8 spații, și se desenează
  ca bucată separată (CSS Text 3 §4.2). `tab-size` (număr de spații sau lungime) e acum citit. În XHTML, `attr()`
  caută numele atributului cu literele exacte (documentul știe acum dacă e XML). Conținutul generat cu `display:
  table-column(-group)` nu se arată. Așezare **8667** (+37), nicio pierdere.
- **7 dec (`vertical-align: top / bottom`):** merge și pentru cutiile inline (cu tot ce e în ele), nu doar pentru
  cele atomice. O cutie aliniată jos care face rândul mai înalt îl crește în sus (restul rândului stă jos), una
  aliniată sus îl crește în jos (CSS 2.1 §10.8). Așezare **8675** (+8), flex / grid 1575 (+1). Pierdere acceptată:
  `grid-lanes-baseline-alignment-affects-intrinsic-size-001` (test „tentative”, trecea din întâmplare).
- **7 dec (`<object>` / `<embed>`):** un `object` sau `embed` cu o imagine se desenează ca imaginea (cu mărimea și
  proporția ei); un `object` a cărui resursă nu se poate arăta își arată conținutul (HTML §4.8.7), în navigator
  la fel (acolo nu se descarcă încă resursa, deci se vede mereu conținutul). Așezare **8680** (+5), flex / grid
  1576 (+1), nicio pierdere.
- **7 dec (run-in):** `clear` de pe un run-in trece pe blocul în care intră; părțile de tabel dintr-un run-in (sau
  dintr-un inline) fac un tabel inline acolo, deci run-in-ul rămâne inline și intră în bloc (CSS 2.1 §9.2.3,
  §17.2.1). Așezare **8689** (+9), nicio pierdere.
- **7 dec (`margin-trim`):** proprietatea nouă e citită (`block`, `inline`, `block-start`…) și aplicată în
  containerele bloc: marginile copiilor lipite de începutul containerului (și cele unite cu ele, inclusiv ale
  cutiilor goale) și cele de la sfârșit se taie (CSS Box 4 §3.3). Direcția inline (pentru flex / grid) nu e încă
  făcută. Așezare **8718** (+29), nicio pierdere.
- **7 dec (`word-break`):** `break-all` nu mai rupe înaintea punctuației de închidere, a lui `/` și a spațiului
  fix, nici după paranteza de deschidere sau semnele de prefix (`$`, `\`); `keep-all` ține literele CJK
  împreună (rupe doar după virgula și punctul ideografic, iar când nimic nu încape revine la rupturile obișnuite);
  `auto-phrase` = `keep-all` plus o ghicire simplă a frazelor japoneze (după kana, înainte de kanji / katakana);
  `<wbr>` e acum un loc de rupere. Așezare **8736** (+18); o pierdere acceptată: `auto-phrase-002` (thailandeză,
  trecea din întâmplare; cere dicționar de cuvinte).
- **7 dec (`text-wrap`, spații Unicode):** `text-wrap` (scurtătură pentru `text-wrap-mode` + `text-wrap-style`)
  e citit; `nowrap` / `wrap` se păstrează în `white-space`. `balance` așază rândurile de probă (pe o copie a
  fluxului) și caută cea mai îngustă lățime cu același număr de rânduri și aceeași înălțime, fără să rupă
  cuvinte; nu se aplică sub `line-clamp`. Spațiile Unicode (U+2000–200A, U+205F…) pe care fontul nu le are
  primesc lățimea lor obișnuită și se desenează goale, nu ca pătrățel. Așezare **8761** (+25), nicio pierdere.
- **7 dec (rularea WPT, mai multe referințe):** `examples/wpt.rs` cerea ca testul să se potrivească cu *toate*
  referințele `match`; regula WPT („Multiple References”, `docs/writing-tests/reftests.md`) cere *cel puțin una*
  (și ca toate `mismatch` să difere). Corectat; nu e umflare, ci regula oficială. Așezare **8791** (+30, toate
  teste cu două referințe alternative).
- **7 dec (`<textarea>`):** nu mai e element înlocuit gol: e un bloc cu textul lui, mereu cu spațiile păstrate
  (`pre-wrap` / `pre` după `white-space`), `cols` × `rows` ca mărime implicită (lățimea rămâne automată într-un
  flex pe coloană, ca să se poată întinde), conținutul tăiat la margine, fără `line-clamp`. Așezare **8811**
  (+20), flex / grid **1576**, nicio pierdere.
- **7 dec (`white-space-trim`, `white-space-collapse`):** `discard-before` / `discard-after` scot spațiile
  care se pot strânge de lângă o cutie inline sau inline-block (cele păstrate rămân); `discard-inner` scoate tot
  spațiul alb de la marginile interioare (spații, tab-uri, rânduri noi păstrate; nu U+3000), iar la începutul unui
  bloc doar până la ultimul rând nou. Spațiile rămase alăturate se strâng după tăiere. `white-space-collapse` e
  citit și ținut în `white-space`. Așezare **8827** (+16), nicio pierdere.
- **7 dec (spațiile speciale sub `break-spaces`):** U+2000–200A, U+3000 și celelalte separatoare de spațiu nu
  mai trec singure pe rândul următor sub `break-spaces`: merg cu ce e înaintea lor (fără rupere înainte, cu rupere
  după), ca în UAX #14; cu `break-all` rămâne regula veche. Așezare **8846** (+19), nicio pierdere.
- **7 dec (`display` cu două cuvinte):** `display: inline flex`, `block flow-root`, `inline grid-lanes`,
  `list-item block`… (CSS Display 3 §2) sunt citite și ținute ca cuvântul unic echivalent; combinațiile pe care
  nu le facem (de ex. `inline list-item`) se aruncă. Așezare **8845** (−1), flex / grid **1591** (+15): 42
  câștigate, 28 pierdute — toate pierderile treceau din întâmplare (ambele părți ieșeau blocuri) și cer acum
  lucruri pe care nu le avem (`flow-start`/`flow-end`, scripturi, subgrid în grid-lanes).
- **7 dec (`flow-start`/`flow-end`, subgrid în grid-lanes, `contain`):** `flow-start` / `flow-end` se aliniază ca
  `flex-start` / `flex-end`. Un container grid-lanes cu `grid-template-columns: subgrid` (pe axa lanelor) e acum
  subgrid: lanele lui sunt pistele date de părinte; `grid-template-areas` numesc liniile lanelor. `contain`
  (layout / paint / content / strict) și `container-type: size` fac un context de formatare nou și opresc
  subgrid-ul (dimensiunea „size” nu e încă făcută). Flex / grid **1619** (+28), nicio pierdere.
- **7 dec (grid-lanes, aliniere pe axa de stivuire):** spațiul unui element pe axa de stivuire ține până la
  următorul element de sub el din oricare din lanele lui (sau până la capătul containerului): `stretch` explicit
  îl umple, `center` / `end` mută elementul în el; sub `fill-reverse` start / end fizice se inversează, iar
  `flex-start` / `flex-end` (`flow-*`) urmează plasarea. Flex / grid **1638** (+19), nicio pierdere.
- **8 dec (grid-lanes pe rânduri, `minmax` la numărare):** în lanele pe rânduri, înălțimea în procente a unui
  element e din lana lui, după ce lana e calculată; la numărarea repetărilor `auto-fill` / `auto-fit`, o pistă
  `minmax(min, max)` cu max < min contează cu min (Grid §7.2.3.2). Flex / grid **1657** (+19), nicio pierdere.
- **8 dec (`grid-lanes-pack: dense`):** proprietatea e citită (și `grid-auto-flow: dense` merge la fel); un
  element merge în cea mai de sus deschidere în care încape (golurile rămase sub elementele mai scurte), apoi în
  cea mai din stânga, cu toleranța `fit-tolerance`; doar printre locurile cu aceeași lățime, ca așezarea lui să
  rămână valabilă. Flex / grid **1692** (+35), nicio pierdere.
- **8 dec (`flex-wrap: balance`, `flex-line-count`):** `flex-wrap` primește `balance` (singur sau cu `wrap` /
  `wrap-reverse`, și în `flex-flow`); un container echilibrat păstrează numărul de linii al împachetării obișnuite
  (cel puțin `flex-line-count`, cel mult câte un element pe linie) și alege tăieturile cu suma cea mai mică a
  pătratelor golurilor, la egalitate cu mai multe elemente pe primele linii (Flexbox 2 §9.7). Mărimea intrinsecă
  și o coloană cu înălțime auto iau lungimea cea mai mică ce încape pe `flex-line-count` linii; într-o coloană,
  lățimea oferită elementelor se împarte la numărul de linii. `display: -webkit-box` nu se împachetează niciodată.
- **8 dec (`line-clamp: auto`, margini și poziționate):** un rând se potrivește în înălțime doar împreună cu
  marginile, padding-ul și bordurile de jos ale blocurilor din jurul lui (marginile alăturate se combină); un rând
  aflat în depășirea unui bloc se termină odată cu blocul. Blocurile goale de după ultimul rând care încap rămân, și
  atunci punctul de tăiere urmează o cutie: fără „…”. Blocul cu toate rândurile tăiate e ascuns întreg. O cutie
  absolută rămâne vizibilă când blocul ei conținător nu e ascuns (una fixă doar sub un `transform` ascuns).
  Tot aici: „…” ia stilul blocului (nu al cutiei inline în care se termină rândul) și stă la stânga în text de la
  dreapta la stânga; un bloc cu înălțime fixă își păstrează înălțimea la tăiere; float-urile de după tăietură se
  ascund; `line-clamp` și `-webkit-line-clamp` scriu aceeași valoare (câștigă ultima din cascadă, iar cea
  `-webkit-` merge doar într-un `-webkit-box` vertical); `line-clamp: <n> auto` taie unde ajunge primul.
- **8 dec (înălțimi în procente):** în modul „quirks” (pagină fără doctype) o înălțime în procente trece de
  blocurile cu înălțime auto până la primul cu înălțime (Quirks Mode §3.5), și la așezare și la lățimile
  intrinseci; o cutie absolută între `top` și `bottom` dă înălțimea aceea conținutului când i se calculează
  lățimea (un element înlocuit cu `height: 100%` și proporție își ia lățimea din ea).
- **8 dec (liste inverse):** numerotarea unei liste se ține ca un contor: fiecare element își aplică
  `counter-increment: list-item` (implicit 1, sau -1 într-o listă inversă), apoi `value` / `counter-set`; și alte
  elemente din listă care numără în `list-item` contează. O listă `reversed` fără `start` pornește de la prima
  valoare dată plus pașii până la ea, iar fără valori de la suma pașilor plus ultimul pas (CSS Lists 3 §4.4.2).
- **8 dec (`text-wrap: balance` sub `line-clamp`):** întâi tăierea (rândurile păstrate, fără cuvintele pe care
  „…” le împinge afară), apoi echilibrarea acelor litere, cu „…” după ele, pe aceleași n rânduri (CSS Text 4
  §6.1.2); numai pentru tăierea după număr a rândurilor blocului însuși. Un singur cuvânt prea lat pentru „…” pleacă
  și el, iar „…” rămâne singur pe rând.
- **8 dec (grid-lanes, cursorul de plasare):** dintre lanele la egalitate (în toleranța `fit-tolerance`) cu cea mai
  de sus, un element plasat automat merge în prima de la cursor încolo (linia de după ultimul element plasat
  automat), altfel în prima (CSS Grid 3 §4.4); umplerea golurilor (`dense`) nu mută cursorul.
  Tot aici: spațiul unui element pe axa de stivuire ajunge până la primul element de sub el din lanele lui, în
  orice ordine au fost plasate (cu `dense`, un element pus într-un gol are elemente mai vechi sub el).
- **8 dec (`contain: size` și `contain-intrinsic-size`):** proprietățile `contain-intrinsic-width` / `-height` (și
  scurtăturile `contain-intrinsic-size`, `-inline-size`, `-block-size`; `auto <lungime>` contează ca lungimea) sunt
  citite. O cutie cu `contain: size` are lățimea intrinsecă și înălțimea auto date de ele (0 la `none`), orice ar
  conține; `inline-size` doar lățimea. Pierdere acceptată: `css-flexbox/canvas-contain-size` (trecea doar pentru că
  `contain` era ignorat; proporția din atributele unui canvas nu e încă păstrată sub `contain: size`).

### Lotul 60 — elemente înlocuite întinse în grid

- Un element înlocuit (imagine, canvas) cu `align-self: stretch` sau `justify-self: stretch` explicit umple rândul sau coloana pe axa aceea, iar cealaltă dimensiune urmează raportul lui; întins pe ambele axe, umple aria (inspirație: discuția csswg 5713 și testele WPT `replaced-alignment-with-aspect-ratio-*`).
- La fel în grid-lanes, pe axa benzilor.

### Lotul 61 — goluri și margini procentuale în grid

- Un gol procentual pe rânduri, la înălțime automată, se rezolvă după înălțimea găsită, ținând cont de min-height / max-height; la `calc(px + %)` partea în px contează și cât timp se măsoară gridul.
- Marginile și paddingul procentuale ale unui element din grid sunt din lățimea ariei lui, nu a containerului.
- `space-around` / `space-evenly` fără spațiu liber cad pe `safe center`: pistele rămân la început (inspirație: testele WPT `grid-gutters-*`, `grid-content-distribution-026/027`, `grid-calc-margins-explicit-row`).

### Lotul 62 — elemente cu aspect-ratio în grid

- Un element din grid cu `aspect-ratio`, fără lățime și înălțime, umple coloana (`normal` îl întinde acolo), iar înălțimea urmează raportul; cu `align-self: stretch` explicit, rândul dă înălțimea și lățimea urmează raportul; întins pe ambele axe, umple aria.
- În grid-lanes, înălțimea unui element cu raport urmează lățimea lui (inspirație: testele WPT `grid-aspect-ratio-028/029/032/033/038`).

### Lotul 63 — înălțimi procentuale și raport

- O înălțime procentuală fără bază definită se poartă ca `auto`, deci `aspect-ratio` dă înălțimea din lățime (în modul standard).
- Când gridul își măsoară coloanele, înălțimea procentuală a unui element pus în rânduri fixe se rezolvă după ele; un canvas cu `height: 100%` dinăuntru are atunci lățimea dată de raportul lui (inspirație: testele WPT `block-aspect-ratio-030`, `grid-*-width-percent-height-aspect-ratio-001`).

### Lotul 64 — flex-basis: content și coloane flex cu raport

- `flex-basis: content` e recunoscut: baza e mărimea conținutului (prin raport, din înălțimea definită), nu lățimea dată.
- Un container flex pe coloană cu `flex-wrap`, a cărui înălțime vine din `aspect-ratio`, își rupe liniile în înălțimea aceea (inspirație: testele WPT `flex-aspect-ratio-008/021`).

### Lotul 65 — casete absolute cu raport

- O casetă absolută cu înălțime proprie și `aspect-ratio` își ia lățimea din raport, chiar dacă are și `left` și `right`.
- Lățimea „shrink-to-fit” a unei casete absolute cu raport rămâne între min-height / max-height trecute prin raport (inspirație: testele WPT `aspect-ratio/abspos-006/008/009/014`).

### Lotul 66 — width: stretch

- `width: stretch` (și vechiul `-webkit-fill-available`) e recunoscut: un float, un inline-block sau un element înlocuit cu el e cât blocul care îl conține, fără margini, oricâte floaturi ar fi alături (CSS Sizing 4 §6.1; inspirație: testele WPT `css-sizing/stretch/stretch-float*`).
- Când se măsoară conținutul (lățimi intrinseci), `stretch` contează ca `auto`.

### Lotul 67 — blocuri anonime și înălțimi procentuale

- Un bloc anonim (care învelește textul și imaginile de lângă un bloc) lasă să treacă înălțimea blocului din jur: o imagine cu `height: 100%` pe liniile lui se raportează la ea, și când se măsoară lățimile, și la așezare (CSS 2.1 §9.2.1.1; inspirație: testul WPT `intrinsic-size-with-anonymous-block`).
- Numai când blocul din jur își dă singur înălțimea: o înălțime venită din flex rămâne nedefinită pentru ele.

### Lotul 68 — casete goale la capătul blocului

- O casetă goală la sfârșitul unui bloc (marginile ei se strâng prin ea) stă după marginile strânse până acolo, nu și după marginea de jos a blocului părinte, care se strânge după ea (inspirație: testul WPT `normal-flow/width-percentage-002`; comportamentul browserelor, CSS 2.1 §8.3.1).

### Lotul 69 — clear și marginile primului copil

- Când se decide dacă o casetă cu `clear` are nevoie de spațiu de trecere (clearance), poziția ipotetică ține cont și de marginile de sus ale primilor copii, care se strâng cu a ei.
- Dacă trecerea e necesară, marginile acelea sunt înghițite de ea: copilul începe chiar sub float (CSS 2.1 §9.5.2; inspirație: testele WPT `margin-collapse-039/040/041`).

### Lotul 70 — înălțimi min-content / max-content / fit-content

- `height: min-content` (și max-content, fit-content) dă înălțimea conținutului, dar nu e `auto`: un element din grid sau flex cu ea nu mai e întins pe rând / linie (CSS Sizing 3; inspirație: referințele din `grid-lanes/subgrid/.../gap/*`).

### Lotul 71 — coloane de grid măsurate prin raport

- Când gridul își măsoară coloanele, un element cu `aspect-ratio` și înălțime procentuală într-un rând fix își ia lățimea din raport; la fel o imagine / un canvas cu înălțime procentuală care se întinde pe mai multe rânduri fixe (inspirație: testele WPT `grid-items/aspect-ratio-00*`, `replaced-element-011/012`).

### Lotul 72 — coloanele de grid recalculate după rânduri

- Pasul 3 din algoritmul gridului (CSS Grid 2 §12.1): când un element are înălțime procentuală fără rânduri fixe, după ce rândurile sunt calculate gridul se așază încă o dată, iar contribuția elementului la coloane se ia cu înălțimea ariei lui (rândurile rămân cum erau). O imagine cu înălțime procentuală își ia atunci lățimea din raport.
- În grid-lanes pe rânduri, o imagine cu înălțime procentuală își ia lățimea după înălțimea benzii (inspirație: testele WPT `grid-item-inline-contribution-00*`).

### Lotul 73 — elemente de grid întinse, înălțime definită

- Un element din grid întins pe rândul lui are o înălțime definită: conținutul lui se așază din nou în ea, iar copiii cu înălțimi procentuale se raportează la ea (Grid §6.6); la fel în grid-lanes pe coloane.
- O imagine din grid cu min-height / max-height procentuale se raportează la rândurile ei fixe și când se măsoară coloanele (inspirație: testele WPT `percentage-size-subitems-002`, `grid-img-item-percent-max-height-001`, `column-align-items-005`).

### Lotul 74 — flex: lățimea măsurată cu înălțimea dată

- Când un container flex pe un rând are înălțime definită, fiecare element își măsoară lățimea cu înălțimea pe care o va primi (procentuală sau întinsă), ca o imagine cu `height:100%` să-și ia lățimea din proporții (Flexbox §9.8; inspirație: testul WPT `aspect-ratio-intrinsic-size-001`).

### Lotul 75 — flex: elemente întinse măsurate prin proporții

- Un element întins pe înălțimea unui rând flex definit (o cutie cu `aspect-ratio` sau o imagine) își măsoară lățimea din acea înălțime și proporția lui (Flexbox §9.8, §9.9; inspirație: testele WPT `aspect-ratio-intrinsic-size-003`, `-006`).

### Lotul 76 — overflow pe body, imagini întinse în grid

- `overflow` pus pe body, când rădăcina îl are `visible`, aparține ferestrei (CSS Overflow §3.3): body nu mai pornește un context de bloc nou, iar marginile copiilor trec prin el ca de obicei.
- O imagine (sau o cutie cu proporție) întinsă pe un rând fix din grid își dă coloanei lățimea din acea înălțime (inspirație: testele WPT `grid-items/aspect-ratio-004`, `-005`).

### Lotul 77 — grid: coloane refăcute pentru copiii elementelor întinse

- Un element din grid întins pe rândul lui dă înălțime definită și copiilor când se măsoară coloanele; dacă un copil are înălțime procentuală și rândul se află abia după măsurare, grila se așază încă o dată (Grid §12.1 pasul 3; inspirație: testele WPT `grid-item-inline-contribution-003`, `-005`).

### Lotul 78 — procente nerezolvabile la imagini, copii procentuali în grid

- O imagine din grid sau flex cu înălțime procentuală care nu se poate rezolva (rând automat) o tratează ca `auto`: înălțimea vine din lățime și proporție (CSS 2 §10.5).
- Un element de grid întins care are copii cu înălțime procentuală se așază din nou în înălțimea rândului chiar dacă propria înălțime nu s-a schimbat (inspirație: testele WPT `percentage-size-indefinite-replaced`, `percentage-size-subitems-002`).

### Lotul 79 — flex: imagini întinse pe rând, controale fără proporție

- O imagine fără înălțime proprie, întinsă pe un rând flex de înălțime definită, își ia baza și minimul automat din acea înălțime și proporția ei (Flexbox §9.2 pasul 3B, §4.5; inspirație: testul WPT `flexbox-definite-cross-size-constrained-percentage`).
- Controalele de formular (input, textarea, select, meter, progress) au mărime naturală dar nicio proporție naturală (CSS Images 3 §4.1).

### Lotul 80 — flex: min-height: min-content

- `min-height` acceptă cuvintele `min-content`, `max-content`, `fit-content`; într-un container flex pe coloană minimul elementului este înălțimea conținutului, oricare ar fi `overflow`, și învinge `max-height` (Sizing 3 §5.2; inspirație: testele WPT `flex-item-min-height-min-content-overflow`, `flex-item-min-block-size-intrinsic-max-block-size`).

### Lotul 81 — grid: elemente înlocuite fără proporție se întind

- Un element înlocuit fără proporție naturală (de ex. un `svg` fără `viewBox`) cu `align-self: stretch` se întinde pe înălțimea rândului și când rândul își află mărimea abia la final (Grid §6.6; inspirație: testul WPT `grid-item-no-aspect-ratio-stretch-1`).
- Încercat și lăsat: `flexbox_fbfc2` (ordinea de pictare între un container flex și un float pe care îl acoperă) — referința cere ca float-ul să fie acoperit, regulă pe care n-am găsit-o în CSS 2 Anexa E.

### Lotul 82 — grid: pistele restrânse nu-și păstrează spațiul dintre ele

- La întinderea pistelor `auto`, spațiul liber se calculează scăzând doar spațiile dintre pistele rămase; cele goale din `auto-fit` sunt restrânse cu tot cu spațiul lor (Grid §7.2.3.2, §11.8; inspirație: testele WPT `grid-content-distribution-with-collapsed-tracks-*`).

### Lotul 83 — grid: rânduri rezolvate față de înălțimea pe care o formează

- Într-un grid fără înălțime proprie, rândurile procentuale (tratate întâi ca `auto`) și rândurile flexibile cu fracții însumate sub 1 se dimensionează încă o dată în înălțimea găsită (Grid §7.2.1, §12.7.1); la fel pentru lanele din grid-lanes (inspirație: testele WPT `flex-sizing-rows-indefinite-height-*`, `grid-percent-rows-filled-shrinkwrap-001`, `grid-lanes-percentage-rows-indefinite-height-*`).

### Lotul 84 — flex: alinierea `safe`, -webkit-box-align / -pack

- `safe` pe `align-content`, `justify-content` și `align-items` e păstrat: rândurile și elementele care nu încap încep la marginea de start a containerului, nu se revarsă în sus / la stânga (Box Alignment 3 §4.4).
- `-webkit-box-align` și `-webkit-box-pack` se citesc ca `align-items` / `justify-content` (start / end = capetele axelor cutiei); în `-webkit-box`, `align-self` nu are efect (inspirație: testele WPT `flexbox-safe-overflow-position-*`).

### Lotul 85 — tabele ca elemente flex, înălțimea fără legende

- `height` pe un tabel privește doar tabelul, fără legendele (`caption`) de deasupra sau de dedesubt, ca în browsere (CSS 2.1 §17.4).
- Un tabel întins sau mărit de un container flex primește acea înălțime cu totul, legende incluse; într-o coloană flex, mărimea lui este înălțimea așezată, cu legende (inspirație: testele WPT `table-as-item-stretch-cross-size*`, `table-as-item-min-content-height-2`).

### Lotul 86 — flex: tabelele nu se strâng sub conținutul minim

- Un tabel, element flex, nu devine mai îngust decât lățimea minimă a conținutului lui, nici cu `min-width: 0`, nici într-o coloană mai îngustă (CSS 2.1 §17.5.2; inspirație: testele WPT `table-as-item-wide-content`, `table-as-item-stretch-cross-size-4`).
- Încercat și lăsat: înălțimea unui tabel cu legendă dat ca `height` într-un rând flex (`table-as-item-inflexible-in-row-2`) — schimbarea strica alte două teste.

### Lotul 87 — flex: lățimea intrinsecă a coloanelor care se rup pe linii

- Un container flex pe coloană, cu `flex-wrap` și înălțime definită, își calculează lățimea intrinsecă din liniile pe care le formează: elementele (cu mărime principală fixă) se împart pe linii unde se termină înălțimea, iar lățimea este suma celor mai late elemente din fiecare linie, plus spațiile dintre linii (Flexbox §9.9.1; inspirație: testele WPT `intrinsic-size/col-wrap-*`).
- `balance-002` pierdut în lotul 87 (trecea din întâmplare: testul și referința erau la fel de greșite).

### Lotul 88 — flex: coloane cu înălțime procentuală măsurate

- O coloană flex cu înălțime procentuală își rezolvă procentul față de înălțimea părintelui și când i se măsoară lățimea, iar regula liniilor din lotul 87 se aplică și la `flex-wrap: balance` (recâștigă `balance-002`).

### Lotul 89 — flex: coloane rupte la max-height, în ordinea `order`

- Regula din lotul 87 folosește și `max-height` când înălțimea e nedefinită, și ia elementele în ordinea dată de `order` (inspirație: testele WPT `col-wrap-002`, `-003`, `-006`).

### Lotul 90 — stiva navigatorului: cadre mici la construirea cutiilor

- Bucla CI (#97) a dat roșu pe `navigator-public`: navigatorul cădea pe docs.python.org cu stiva plină. Programele au 64 KiB de stivă, iar construirea arborelui de cutii (recursivă, câte un nivel pe element imbricat) costa ~6–7 KiB pe nivel, din cauza unor bucăți mari puse în aceeași funcție de compilator (copii întregi de stil, încheierea containerului, imaginile, textarea).
- Acele bucăți sunt acum funcții separate, nelipite de compilator (`#[inline(never)]`): un nivel costă sub 0,5 KiB; pagina se așază și cu 32 KiB pe gazdă, iar `navigator-public` trece în QEMU. Test nou: 100 de niveluri pe un fir cu stivă mică.

### Lotul 91 — butoanele și select-urile își măsoară marginea exterioară

- În foaia de stil implicită, butoanele (`button`, `input` de tip button / submit / reset) și `select` au `box-sizing: border-box`, ca în browsere: `width: 200px` înseamnă 200 px cu tot cu chenar și spațiere (inspirație: testul WPT `grid-items-sizing-alignment-001`).

### Lotul 92 — bifele (checkbox / radio) ca în browsere

- Bifele au `box-sizing: border-box`, fără spațiere interioară, chenar de 1 px și marginile obișnuite (3px 3px 3px 4px): 13 × 13 px în total, iar o mărime dată de pagină e mărimea lor exterioară (inspirație: testele WPT `stretch-flex-item-checkbox-input`, `-radio-input`).

### Lotul 93 — grila auto-fit fără lățime încă

- Când lățimea unei grile se calculează din conținut (`width: max-content` / `min-content`), un `max-width` în px dă numărul de repetări `auto-fit` / `auto-fill`; coloanele goale se strâng, așa că grila are doar lățimea coloanelor ocupate (inspirație: testul WPT `grid-auto-fit-intrinsic-collapsed-001`).

### Lotul 94 — grila întinsă într-un rând flex

- O grilă care e element flex și e întinsă pe înălțimea rândului se așază din nou la înălțimea primită, ca rândurile `fr` să o împartă (inspirație: testul WPT `grid-flex-item-002`).

### Lotul 95 — lățime procentuală cu aspect-ratio, măsurată

- Când o grilă își măsoară coloanele din conținut, un element cu lățime în procente (fără nimic față de care să se calculeze încă) și cu `aspect-ratio` își ia lățimea din înălțime și raport, ca și cum lățimea ar fi `auto` (inspirație: testul WPT `grid-aspect-ratio-025`).

### Lotul 96 — înălțime în procente cu aspect-ratio, măsurată

- La măsurarea lățimii, un copil cu `height: 100%` și `aspect-ratio` își calculează înălțimea din înălțimea părintelui, când aceasta e cunoscută, și din ea lățimea (inspirație: testul WPT `grid-aspect-ratio-041`).

### Lotul 97 — elemente absolute mai adânci în grilă

- Un element `position: absolute` al cărui bloc conținător e grila (grila e poziționată), chiar dacă nu e copil direct al ei, își ia aria din liniile `grid-column` / `grid-row` ale grilei (Grid §9.1). Cele aflate într-o grilă interioară (subgrid) rămân ca înainte.
- Marginea de final a unei arii care se termină după coloane `auto-fit` strânse este finalul ultimei coloane deschise, fără spațiul dintre coloane (inspirație: testele WPT `grid-auto-fit-collapsed-out-of-flow-001` … `003`).

### Lotul 98 — `visibility: collapse` în flex

- Un element flex cu `visibility: collapse` nu ocupă loc pe axa principală, dar rândul lui își păstrează înălțimea pe care ar fi avut-o cu el (un „strut”, Flexbox §4.4). Așezarea se face de două ori: întâi ca și cum s-ar vedea (pentru înălțimea rândului), apoi cu el strâns la zero. Nici la măsurarea lățimii unui rând flex nu mai contează (inspirație: testele WPT `flexbox-collapsed-item-horiz-001` … `003`, `flexbox_visibility-collapse`).

### Lotul 99 — rândul unic flex și min-height

- Într-un container flex pe un singur rând, fără înălțime dată, rândul are cel puțin `min-height` (și cel mult `max-height`) al containerului, deci elementele întinse iau acea înălțime (Flexbox §9.4 pasul 8).
- Un element întins al cărui conținut are înălțimi în procente (sau `flex-basis` în procente, într-o coloană) se așază din nou la înălțimea întinsă, chiar dacă aceasta nu s-a schimbat: pentru copii e acum o înălțime sigură (inspirație: testele WPT `flexbox-definite-sizes-001` … `005`, `flex-basis-011`).
- Pierdut: `align-items-008`, care schimbă stilul din script (nu rulăm scripturile); trecea din întâmplare.

### Lotul 100 — coloane flex fără înălțime dată

- Un element dintr-o coloană flex fără înălțime dată, a cărui înălțime e doar cea a conținutului (fără `flex-basis`, `height`, raport sau limită care s-o schimbe), se așază fără înălțime sigură: copiii lui cu înălțimi în procente rămân `auto` (Flexbox §9.8; inspirație: testul WPT `percentage-heights-008`).

### Lotul 101 — baza flex sigură

- Regula din lotul 100 privește acum baza flex: e sigură doar o lungime sau `auto` cu înălțime dată; `flex-basis: content` (și un procent fără nimic de care să se lege) lasă elementul cu înălțimea conținutului, nesigură pentru procentele copiilor, chiar dacă are `height` (inspirație: testele WPT `percentage-heights-016`, `-017`).

### Lotul 102 — coloana flex cu max-height

- O coloană flex fără înălțime dată, al cărei conținut trece de `max-height` (sau nu ajunge la `min-height`), își micșorează / mărește elementele în acea înălțime (Flexbox §9.2 pasul 4); pentru procentele copiilor înălțimea rămâne nesigură.
- Un element micșorat astfel nu le dă copiilor înălțime sigură; unul crescut de propriul `min-height`, da (inspirație: testele WPT `percentage-heights-015`, `-019`).

### Lotul 103 — calc(infinity), baze flex fixe

- În `calc()` se înțeleg constantele `e`, `pi`, `infinity`, `-infinity`, `NaN`; un număr infinit la capăt se taie la cel mai mare număr, NaN devine 0 (CSS Values 4 §10.7.1, §10.9). Un `flex-grow` infinit ia tot spațiul liber.
- O bază flex în procente, într-o coloană fără înălțime dată, se socotește `content`.
- La măsurarea unui rând flex, un element care nici nu crește, nici nu se micșorează, cu bază fixă în px, are lățimea bazei (dar cel puțin minimul automat) (inspirație: testele WPT `flex-grow-009`, `flex-basis-010`, `gap-019`).

### Lotul 104 — minimul automat al unei imagini într-o coloană

- Într-o coloană flex, minimul automat al înălțimii unei imagini (sau alt element înlocuit cu raport) vine din lățimea ei prin raport, nu din înălțimea dată; minimul e cel mai mic dintre ele (Flexbox §4.5; inspirație: testele WPT `flexbox-min-height-auto-002a` … `c`).

### Lotul 105 — minimul automat al unei imagini într-un rând

- Într-un rând flex, minimul automat al lățimii unei imagini vine din înălțimea ei dată prin raport sau, fără ea, din lățimea ei naturală, ținută între `min-height` și `max-height` trecute prin raport (Flexbox §4.5; inspirație: testele WPT `flexbox-min-width-auto-002a` … `c`, `flex-minimum-width-flex-items-012`).

### Lotul 106 — `flex-basis: fit-content(…)` și `stretch(…)`

- `flex-basis` primește `fit-content(L)` (lungimea L fără margini, ținută între lățimea minimă și cea maximă a conținutului) și `stretch(L)` (cutia cu margini cu tot umple L); un element cu `width: fit-content(L)` și bază `auto` se socotește la fel (CSS Sizing 4 §5; inspirație: testele WPT `flex-basis-fit-content-function-001`, `flex-basis-stretch-function-001`).

### Lotul 107 — element bloc întins, copii cu procente

- Într-un rând flex, un element bloc (nu doar unul flex / grilă / tabel) întins la înălțimea rândului se așază din nou la acea înălțime când copiii lui au înălțimi în procente, ca procentele să se raporteze la ea (inspirație: testul WPT `stretched-child-in-nested-flexbox-003`).

### Lotul 108 — SVG doar cu viewBox

- Un `<svg>` fără `width` / `height`, doar cu `viewBox`, are raport dar nu are mărime naturală: lățimea lui automată umple blocul conținător și înălțimea vine din raport (CSS 2.1 §10.3.2). La măsurarea conținutului păstrează mărimea implicită, iar minimul automat într-un rând flex nu mai vine din ea (inspirație: testele WPT `svg-root-as-flex-item-002` … `005`).

### Lotul 109 — rândurile grilei și min-height / max-height

- O grilă fără înălțime dată, al cărei conținut e mai scund decât `min-height` (sau mai înalt decât `max-height`), își măsoară rândurile încă o dată în înălțimea găsită: rândurile `auto` întinse și cele `fr` o umplu (Grid §12.3, §12.7.1). La fel grila „lanes” pe rânduri (inspirație: testele WPT `grid-stretch-respects-min-size-001`, `grid-lanes-align-content-refinalize-row-geometry-001`, `-002`).

### Lotul 110 — fișierele XHTML ca XML

- Fișierele `.xht` / `.xhtml` se construiesc acum ca arbore XML: elementele stau unde sunt scrise, în spațiul de nume dat de `xmlns`, de prefix sau de părinte, fără reparațiile HTML (fără `tbody` adăugat, fără celule de tabel aruncate, fără închideri implicite). Conținutul din `style` / `script` își decodează referințele de caractere (inspirație: testul WPT `flexbox-table-fixup-001`).

### Lotul 111 — space-around / space-evenly la depășire

- Când un rând flex nu încape (spațiu liber negativ), `justify-content: space-around` și `space-evenly` nu mai centrează: valorile de distribuire cad pe „safe center”, deci rândul care depășește pornește de la marginea de început (Flexbox §8.2, Box Alignment 3). La fel pentru `align-content` când liniile nu încap. (inspirație: testele WPT `flexbox-justify-content-horiz-003`, `-004`).

### Lotul 112 — `left` / `right` pe axa unei coloane flex

- `justify-content: left` și `right` numesc axa orizontală; pe axa principală a unei coloane flex înseamnă `start` (Box Alignment 3 §5.1), deci elementele se strâng sus (inspirație: testele WPT `flexbox-justify-content-vert-001a` … `-006`, `flexbox_justifycontent-right-002`).

### Lotul 113 — înălțimea procentuală a unui float

- Un float cu `height` în procente o rezolvă acum față de înălțimea definită a blocului care îl conține (CSS 2.1 §10.5); înainte primea mereu 0 (inspirație: testul WPT `flex-grow-001`, a cărui referință folosește float-uri cu `height: 100%`).

### Lotul 114 — float poziționat în ordinea z

- Un float cu `position: relative` (sau alt `position`) dintr-un bloc fără copii în flux stă printre liniile blocului; acum intră și el în ordinea după `z-index`, ca float-urile dintre copiii de bloc (CSS 2.1 Anexa E) (inspirație: testele WPT `flexbox-items-as-stacking-contexts-001`, `flexbox-paint-ordering-002`, a căror referință folosește astfel de float-uri).

### Lotul 115 — `justify-self: left / right` fizic într-o grilă rtl

- Pentru un element absolut dintr-o grilă, `justify-self: left` / `right` înseamnă marginea stângă / dreaptă, oricare ar fi direcția (Box Alignment 3 §6.1); înainte erau tratate ca `start` / `end`, deci inversate în rtl (inspirație: testele WPT `grid-abspos-staticpos-justify-self-rtl-001` … `-004`).

### Lotul 116 — `flex-basis: content` pentru un element înlocuit

- Un element înlocuit (imagine, canvas) cu `flex-basis: content`, întins pe un rând de înălțime definită, își ia baza din înălțimea întinsă prin raportul lui; lățimea dată (`width`) nu mai contează pentru bază (Flexbox §7.2.3) (inspirație: testele WPT `flexbox-flex-basis-content-001a`, `-001b`).

### Lotul 117 — coloană flex cu wrap, de înălțime automată

- O coloană flex cu `flex-wrap` și înălțime automată se rupe în linii la `max-height`, dar înălțimea ei e cea a celei mai lungi linii (între `min-height` și `max-height`), nu chiar `max-height` (Flexbox §9.2 pasul 4, §9.3) (inspirație: testele WPT `flexbox-flex-wrap-vert-002`, `flex-column-reverse-multiline-item-position`).

### Lotul 118 — blocul gol într-un părinte gol

- Un bloc gol (marginile trec prin el) dintr-un părinte la fel de gol rămâne unde se termină marginile de deasupra; marginea de jos a părintelui, care se strânge după el, nu-l mai împinge în jos (CSS 2.1 §8.3.1). Contează pentru copiii absoluți ai unui astfel de bloc (inspirație: testul WPT `flex-item-z-ordering-001`, a cărui referință pune elemente absolute într-un bloc gol cu `position: relative`).

### Lotul 119 — `overflow` pe un tabel nu taie titlul

- `overflow: hidden` pe un tabel taie doar rândurile (cutia tabelului); titlul (`caption`) stă alături, în învelișul tabelului, și se desenează în afara tăieturii (CSS 2.1 §17.4, §11.1.1) (inspirație: testele WPT `s-11-1-1b-001`, `-008`, `-009`).

### Lotul 120 — `min-height` / `max-height` la un element absolut, înaintea copiilor

- Un element absolut își aplică `min-height` / `max-height` înainte să-și așeze copiii, ca procentele lor de înălțime să se raporteze la înălțimea folosită (CSS 2.1 §10.7) (inspirație: testele WPT `absolute-non-replaced-max-001`, `absolute-non-replaced-min-001`).

### Lotul 121 — rădăcina care plutește

- Un element rădăcină (`html`) cu `float` se strânge la lățimea conținutului și plutește în blocul inițial (stânga sau dreapta), ca orice float (CSS 2.1 §9.5) (inspirație: testul WPT `float-root`).

### Lotul 122 — `fit-content(<lungime>)` în lățimile intrinseci

- Un bloc cu `width: fit-content(L)` contribuie la lățimea min-content / max-content a părintelui cu min(max-content, max(min-content, L)); cu un procent în loc de L (ciclic) contează ca `auto` (CSS Sizing 4 §6.2) (inspirație: testele WPT `fit-content-length-percentage-011`, `-014`).

### Lotul 123 — `fit-content(L)` fără margini, borduri și padding

- În `fit-content(L)`, L ține locul spațiului disponibil: marginile, bordurile și padding-ul se scad din L, oricare ar fi `box-sizing`, și la așezare, și la contribuția intrinsecă (CSS Sizing 4 §5.1) (inspirație: testele WPT `fit-content-length-percentage-margins-001`, `-box-sizing-001`, `-contribution-margins-001`).

### Lotul 124 — `height: stretch` pentru blocuri

- `height: stretch` (și `-webkit-fill-available`) se citește acum; un bloc în flux umple înălțimea definită a blocului care îl conține, minus marginile, bordurile și padding-ul lui. O margine de pe o latură a părintelui fără bordură și fără padding (care s-ar strânge prin părinte) contează ca 0 (CSS Sizing 4 §6.1, rezoluția csswg-drafts 11044). Fără înălțime definită, contează ca `auto`; în flex și grid se poartă ca `auto` (poate fi întins) (inspirație: testele WPT `block-height-003`, `-006`, `cache-miss-002`).

### Lotul 125 — `stretch` la elemente absolute

- Un element absolut cu `width: stretch` / `height: stretch` umple blocul care îl conține între inseturi (cele `auto` contează ca 0), minus marginile, bordurile și padding-ul (CSS Sizing 4 §6.1) (inspirație: testele WPT `stretch/abspos-1`, `-2`, `abspos-stretch-replaced-percentage-child`, `intrinsic-height-abspos-stretch-percentage-child`).

### Lotul 126 — `min-width` / `max-width: stretch` și marginile unui context nou lângă float-uri

- `min-width: stretch` și `max-width: stretch` (și `-webkit-fill-available`) se citesc acum; la un bloc, limitează lățimea la cea întinsă în spațiul disponibil (lângă float-uri, banda liberă), iar un bloc cu `max-width: stretch` încape în orice bandă (CSS Sizing 4 §6.1).
- Un context nou de formatare (`display: flow-root`, `overflow`, ...) lângă un float își ține doar cutia de bordură departe de float; marginile lui pot trece peste float (CSS 2.1 §9.5) (inspirație: testele WPT `stretch/bfc-next-to-float-2`, `stretch/min-width-1`).

### Lotul 127 — element înlocuit întins lângă un float

- Un element înlocuit de bloc (canvas, imagine) cu `width: stretch` umple banda liberă de lângă float-uri, nu tot blocul (CSS Sizing 4 §6.1, CSS 2.1 §9.5) (inspirație: testele WPT `stretch/replaced-next-to-float-1`, `-2`).

### Lotul 128 — `stretch` absolut de la poziția statică; înălțimea întinsă a elementelor înlocuite

- Un element absolut cu ambele inseturi `auto` pe o axă se întinde de la poziția lui statică până la marginea blocului care îl conține (CSS Position 3 §4.1); cu un singur inset `auto`, acela contează ca 0.
- `height: stretch` la un element înlocuit (canvas, imagine) umple înălțimea definită a blocului care îl conține, minus margini, borduri și padding (inspirație: testele WPT `stretch/positioned-replaced-1` … `-3`, `positioned-non-replaced-1`, `flexbox-flex-base-size-002`, `stretch-anonymous-block-001`).

### Lotul 129 — tabelul cu `max-height`; alinierea celulelor `th`

- Un tabel în flux nu mai e tăiat sub rândurile lui de `max-height` (CSS 2.1 §17.5.3), ca tabelele care plutesc.
- Celulele de antet (`th`) se centrează doar când nu moștenesc o aliniere: sub un tabel cu `text-align: end` iau `end` (HTML §15.3.8, cuvânt intern `-internal-th-center` în foaia de stil implicită) (inspirație: testele WPT `max-height-table`, `th-text-align`).

### Lotul 130 — spațiul dintre conținutul inline al unui tabel

- Spațiul alb dintre două bucăți de conținut inline puse direct într-un tabel (sau într-un grup de rânduri) rămâne în celula anonimă care le cuprinde; doar spațiul de la început, dintre părți de tabel, dispare (CSS 2.1 §17.2.1) (inspirație: testele WPT `anonymous-table-ws-001`, `whitespace-001`).

### Lotul 131 — coloanele de după celule

- Coloanele `<col>` de după ultima celulă a tabelului contează doar până la ultima cu o lățime-lungime nenulă; cele cu `0`, procent sau `auto` nu mai adaugă coloane (nici spațiere) (inspirație: testele WPT `col-definite-size-001`, `col-definite-min-size-001`, `col-definite-max-size-001`).
