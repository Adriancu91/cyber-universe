# De unde vine ce e în `cyber_pagina`

Aceleași reguli ca la motor (`navigator/CLAUDE.md` §3): scriem după standarde; alte navigatoare și biblioteci nu au fost citite, niciun rând copiat sau tradus.
**De știut:** textele standardelor WHATWG / W3C de mai jos nu au fost deschise în sesiunea din 15 dec 2026 (site-urile lor nu se pot accesa din cloud). Codul e scris din cunoașterea algoritmilor lor publici și verificat cu testele WPT.

| Data | Ce | Sursa | Licență | Ce am luat |
|---|---|---|---|---|
| 2026-12-15 | nodurile, evenimentele, `AbortController`, intervalele, `MutationObserver` (`src/js/10`, `20`, `30`, `40`, `50`) | WHATWG DOM | CC BY 4.0 | algoritmii, scriși în forma noastră |
| 2026-12-15 | elementele HTML, scripturile, cadrele, timerele, stocarea, elementele proprii (`src/js/30`, `40`, `60`, `90`) | WHATWG HTML; Web IDL pentru forma obiectelor | CC BY 4.0 | algoritmii |
| 2026-12-15 | mouse, degete, tastatură (`src/js/95`) | W3C UI Events, Pointer Events, Touch Events | W3C | ordinea evenimentelor |
| 2026-12-15 | `src/url.rs` | WHATWG URL; RFC 3492 (Punycode), UTS #46 simplificat (NFKC + litere mici în locul tabelului lui) | CC BY 4.0; RFC | algoritmii |
| 2026-12-15 | `fetch`, `XMLHttpRequest`, `Blob`, `FormData`, fluxurile (`src/js/70`) | WHATWG Fetch, XHR, Streams (o parte mică), W3C File API, Subresource Integrity | CC BY 4.0; W3C | algoritmii |
| 2026-12-15 | `src/selectors.rs` | W3C Selectors 4, CSS Syntax 3 | W3C | gramatica și potrivirea |
| 2026-12-15 | `src/html.rs`, `src/xml.rs`, `src/serialize.rs` (doar pentru arborele de probă și `innerHTML` citit) | WHATWG HTML (analiza simplificată), W3C XML 1.0, Namespaces, DOM Parsing | CC BY 4.0; W3C | algoritmii, simplificați |
| 2026-12-16 | `src/encoding_tables.rs` și `src/encoding_cjk.rs`, generate de `tools/gen_encodings.py` și `tools/gen_encodings_cjk.py` | fișierele „index” ale standardului WHATWG Encoding (encoding.spec.whatwg.org, data 2024-09-18; identificatorii lor sunt în fișierul generat) | BSD 3-clause (textul licenței e la începutul fișierelor) | date generate: ce semn are fiecare număr |
| 2026-12-15, 2026-12-16 | `src/encoding.rs` | WHATWG Encoding; căutarea codificării în primele rânduri: WHATWG HTML | CC BY 4.0 | lista de nume; pașii de citire și de scriere ai fiecărei codificări |
| 2026-12-15 | `src/sha2.rs` | FIPS 180-4 | domeniu public | algoritmul; constantele se calculează din numere prime |
| 2026-12-15 | testele | web-platform-tests, commit `77889c94` | BSD 3-clause | doar rulate, nu copiate în hub |
| 2026-12-15 | `src/js/45-xpath.js` | W3C XPath 1.0; partea `document.evaluate` din WHATWG DOM | W3C; CC BY 4.0 | gramatica și funcțiile |
| 2026-12-15 | `src/js/71-fluxuri.js`, fluxurile din `70` | WHATWG Streams; fluxurile de text din WHATWG Encoding | CC BY 4.0 | stările și ordinea pașilor |
| 2026-12-15 | `src/js/72-socket.js` | WHATWG WebSockets | CC BY 4.0 | purtarea obiectului; protocolul e al paginii |
| 2026-12-15 | `src/js/75-stiluri.js` | W3C CSSOM | W3C | obiectele foilor de stil |
| 2026-12-15 | `src/js/80-diverse.js` | W3C Intersection Observer, Resize Observer, Web Cryptography (doar `digest` și numere la întâmplare); WHATWG HTML (canale de mesaje, `DataTransfer`) | W3C; CC BY 4.0 | algoritmii |
| 2026-12-15 | `src/js/85-intl.js` | ECMA-402 pentru forma obiectelor; formele de scriere în română și engleză, din cunoaștere generală (inclusiv a formelor din CLDR; fișierele lui nu au fost deschise) | Ecma | forma; numele de zile și luni scrise de noi |
| 2026-12-15 | `src/js/88-ecran.js` | W3C Media Queries 4, CSSOM View, User Timing, Performance Timeline, WAI-ARIA (numele proprietăților) | W3C | algoritmii |
| 2026-12-15 | `src/cookies.rs` | IETF RFC 6265bis; lista de sufixe publice e una scurtă, scrisă de noi (nu Public Suffix List) | IETF | algoritmii |
| 2026-12-15 | `src/local.rs` | WHATWG Fetch (`data:`), Infra (base64), W3C File API (`blob:`) | CC BY 4.0; W3C | algoritmii |
| 2026-12-16 | `src/entity_table.rs`, generat de `tools/gen_entities.py` | tabelul public de nume ale semnelor din WHATWG HTML (`entities.json` din depozitul `whatwg/html-build`, commit `283a3531`) | BSD 3-clause (textul licenței e la începutul fișierului) | date generate: numele și semnul fiecăruia |
| 2026-12-16 | `src/loading.rs` (scripturile care se încarcă singure), `unhandledrejection`, registrele proprii de elemente (`src/js/32`) | WHATWG HTML, DOM | CC BY 4.0 | algoritmii, din cunoașterea lor; verificați cu testele WPT |
| 2026-12-16 | `src/js/33-ferestre.js` (`popover`, `<dialog>`, `command`, `inert`, `autofocus`) | WHATWG HTML; Fullscreen („top layer”) | CC BY 4.0 | algoritmii, din cunoașterea lor; verificați cu testele WPT |
| 2026-12-16 | `location`, `history`, `ancestorOrigins`, obiectul `Origin` (`src/js/90`, `60`) | WHATWG HTML | CC BY 4.0 | purtarea, din cunoașterea standardului și din ce cer testele WPT |
| 2026-12-16 | ferestrele deschise de scripturi, `WindowProxy`, istoricul comun, `document.domain`, `Refresh`, ultimele evenimente ale unei pagini (`src/js/60`, `61`, `90`) | WHATWG HTML (7.2–7.4) | CC BY 4.0 | algoritmii, în forma noastră; istoricul e ținut în pași, simplificat |
| 2026-12-16 | `Referer`, `Sec-Fetch-*`, conținutul amestecat, CORP, `X-Frame-Options`, `frame-ancestors` (`src/js/74`) | W3C Referrer Policy, Fetch Metadata, Mixed Content, CSP 3; WHATWG Fetch | W3C; CC BY 4.0 | regulile |
| 2026-12-16 | `src/cache.rs` | RFC 9111, RFC 9110, RFC 5861; modurile din WHATWG Fetch | RFC | regulile |
| 2026-12-16 | data scrisă din zile (`src/cookies.rs`, `write_date`) | algoritmul public „civil from days” (Howard Hinnant) | domeniu public | formula |
| 2026-12-16 | ajutoarele rulatorului de teste (`examples/comun/`): HTTP/1.1, decompresie, WebSocket, SHA-1 | RFC 9112, RFC 1950–1952, RFC 6455, FIPS 180-4 | RFC; domeniu public | regulile; nu intră în navigator |
| 2026-12-16 | serverul WPT (`tools/SERVER_WPT.md`) | web-platform-tests | BSD-3 | folosit ca unealtă, doar local; nimic copiat în hub |
| 2026-12-16 | `src/js/62-politica.js` (politica de conținut, rapoartele, trecerea la https) | W3C Content Security Policy 3, Upgrade Insecure Requests, Mixed Content 2, Reporting API | W3C | algoritmii, din cunoașterea lor; verificați cu testele WPT |
| 2026-12-16 | `<object>` și `<embed>` (`src/js/60-cadre.js`), foile de stil pe care le așteaptă scripturile (`src/loading.rs`) | WHATWG HTML | CC BY 4.0 | algoritmii, din cunoașterea lor |
| 2026-12-16 | `src/stil.rs` (stiluri simple, doar pentru arborele de probă) | W3C CSS Cascade 4, Selectors 4 (greutatea unui selector), CSS Color 4 (numele culorilor) | W3C | algoritmii, simplificați; o parte din numele culorilor |
| 2026-12-16 | `src/html.rs` (`ahead`), „files asked for before their turn” din `70` și `74` | WHATWG HTML („speculative HTML parsing”, `preload`, `modulepreload`, antetul `Link`) | CC BY 4.0 | ce se cere din timp și cine folosește răspunsul |
| 2026-12-16 | `src/js/61-istoric.js` (paginile ținute vii) | WHATWG HTML (descărcarea și reactivarea documentelor) | CC BY 4.0 | evenimentele și ordinea lor; condițiile sunt ale noastre |
| 2026-12-16 | `src/js/89-timpi.js` | W3C: Performance Timeline, User Timing 3, Resource Timing, Navigation Timing 2, Server Timing | W3C Document License | numele, ordinea timpilor, ce se ascunde pentru alt site |
| 2026-12-16 | `navigator.locks` din `80-diverse.js` | W3C Web Locks API | W3C Document License | regulile de așteptare |
| 2026-12-16 | `innerText`, atributele ca proprietăți (`30-elemente.js`), `:dir()` (`selectors.rs`) | WHATWG HTML | CC BY 4.0 | pașii și valorile implicite |
| 2026-12-16 | `src/importmap.rs`, suma de control; oprirea desenului (`74-incarcare.js`); căutarea după nume pe document (`40-documente.js`) | WHATWG HTML; Subresource Integrity | CC BY 4.0; W3C | algoritmii |
| 2026-12-16 | `src/desen.rs`, `src/js/87-canvas.js` (`<canvas>`, `Path2D`, `ImageData`, `OffscreenCanvas`) | WHATWG HTML (contextul 2D); W3C Compositing and Blending 1 (formulele de amestec), Filter Effects 1 (filtrele, umbra ca trei medii), SVG 2 (textul unei forme, arcele) | CC BY 4.0; W3C | regulile și formulele; umplerea formelor (linii subțiri cu acoperire exactă pe orizontală) e scrisă de noi |
| 2026-12-16 | scrierea fișierelor PNG (`src/desen.rs`) | PNG 1.2, RFC 1950, RFC 1951 | W3C; RFC | formatul |
| 2026-12-16 | `src/culoare.rs` | W3C CSS Color 4 și 5 (numele culorilor, matricele de trecere, formulele) | W3C Document License | date și formule |
| 2026-12-16 | `DOMMatrix`, `DOMPoint`, `DOMQuad` (`87-canvas.js`) | W3C Geometry Interfaces 1, CSS Transforms 1 și 2 | W3C | regulile |
| 2026-12-16 | `src/js/88-fonturi.js` | W3C CSS Font Loading 3, CSS Fonts 4 (alegerea fontului cel mai apropiat) | W3C | algoritmii |
| 2026-12-16 | `src/js/89-animatii.js` | W3C Web Animations 1, CSS Easing 2, CSS Transforms 1 (cum se desface o matrice) | W3C | algoritmii |
| 2026-12-16 | ajutoarele rulatorului de teste: poze PNG și GIF (`png.rs`), litere TrueType (`litere.rs`) | PNG 1.2, GIF89a, specificația OpenType | publice | formatele; nu intră în navigator |
| 2026-12-16 | probele cu Chart.js, ECharts, uPlot, lightweight-charts | pachetele publice npm | MIT; Apache-2.0 | doar rulate, ca pagini de probă; nimic copiat în hub |
| 2026-12-16 | `src/js/34-svg.js`, `35-svg-text.js`, `src/traseu.rs` (obiectele SVG) | W3C SVG 2, SVG Paths, Filter Effects 1 (numele și atributele filtrelor), CSS Transforms 1 | W3C Document License | regulile și tabelele de atribute; lungimea unei curbe se socotește cu metoda Gauss–Legendre (matematică generală, scrisă de noi) |
| 2026-12-16 | `src/js/36-smil.js` (animațiile scrise în SVG) | W3C SVG Animations 2, SMIL 3.0 (timpii și evenimentele) | W3C Document License | algoritmii |
| 2026-12-16 | `fetchLater`, `textStream` (`70-retea.js`); sloturile (`30-elemente.js`) | WHATWG Fetch („deferred fetching”), DOM 4.2.2 | CC BY 4.0 | algoritmii |
| 2026-12-17 | `src/webgl/`, `src/js/87-webgl.js` (WebGL 1 și 2) | Khronos: WebGL 1.0.3 și 2.0, OpenGL ES 2.0 și 3.0, GLSL ES 1.00 și 3.00, extensiile WebGL (S3TC și celelalte) | specificații publice Khronos | regulile, limbajul, formulele de umplere și filtrare; compilatorul și desenul sunt scrise de la zero |
| 2026-12-17 | `src/js/87-webgl-nume.js` (generat cu `tools/gen_webgl.py`) | listele de nume din WPT, `interfaces/webgl1.idl` și `webgl2.idl` | BSD 3-Clause (WPT); Khronos | date: numele și numerele constantelor |
| 2026-12-17 | rădăcina inversă rapidă din `src/webgl/run.rs` | C. Lomont, „Fast Inverse Square Root”, 2003 | articol public | algoritmul |
| 2026-12-17 | `src/sunet.rs`, `src/js/87-sunet.js`, `98-sunet-lucratori.js` | W3C Web Audio API 1.1; R. Bristow-Johnson, „Audio EQ Cookbook” (filtrele, prin standard) | W3C; public | algoritmii și formulele |
| 2026-12-17 | `src/js/87-media.js` | WHATWG HTML 4.8.11 (elementele media, subtitrările) | CC BY 4.0 | algoritmii |
| 2026-12-17 | `src/js/87-vtt.js` | W3C WebVTT 1 | W3C Document License | algoritmii de citire |
| 2026-12-17 | `src/js/87-sursa-media.js` | W3C Media Source Extensions 2 și formatele de bucăți (MP4, WebM, MPEG audio) | W3C Document License | algoritmii |
| 2026-12-17 | `src/media.rs` | ISO 14496-12 (MP4), RFC 9559 (Matroska), RFC 3533 (Ogg), RFC 9639 (FLAC), antetele MP3 și ADTS | specificații publice | formatele |
| 2026-12-17 | probele cu three.js, Babylon.js, PixiJS, hls.js, Shaka Player, video.js, Howler | pachetele publice npm | MIT; Apache-2.0 | doar rulate, ca pagini de probă; nimic copiat în hub |
| 2026-12-17 | `src/js/63-permisiuni.js` (ce are voie un cadru, ecranul întreg, mouse-ul prins) | W3C Permissions Policy, Permissions, Pointer Lock 2; WHATWG Fullscreen; RFC 8941 (forma antetului) | W3C; CC BY 4.0; RFC | algoritmii |
| 2026-12-17 | `src/js/95-intrare.js`, `10-evenimente.js` (mouse, degete, stilou) | W3C Pointer Events 3, UI Events; CSS Selectors 4 (`:hover`, `:active`, `:focus-visible`) | W3C | regulile; formula înclinării stiloului e din standard |
| 2026-12-17 | `src/js/88-casete.js` (măsuri, derulare, observatori) | W3C CSSOM View 1, Intersection Observer, Resize Observer | W3C | algoritmii |
| 2026-12-17 | `src/asezare.rs` (așezare simplă, doar în arborele de probă) | CSS 2.2, Flexbox 1 (pe scurt) | W3C | idee; nu intră în navigator |
| 2026-12-17 | `src/js/31-campuri.js` (câmpurile formularelor) | WHATWG HTML 4.10; CSS Color 4 (trecerea la Display P3) | CC BY 4.0; W3C | algoritmii și matricea de culoare |
| 2026-12-17 | calendarul din `31-campuri.js` (zile ↔ an, lună, zi) | H. Hinnant, „chrono-Compatible Low-Level Date Algorithms” | articol public | algoritmul |
| 2026-12-17 | `src/js/81-transfer.js` (DataTransfer, clipboardul) | WHATWG HTML 6.11; W3C Clipboard API and events | CC BY 4.0; W3C | algoritmii |
| 2026-12-17 | `src/js/94-scris.js` (scrisul în pagină) | W3C Input Events 2, Selection API, CSSOM View (locul cursorului); ciorna „execCommand” | W3C | numele, evenimentele și regulile; pașii de editare sunt ai noștri |
| 2026-12-17 | `src/js/94-tras.js`; `autofocus`, focusul (`33-ferestre.js`, `30-elemente.js`) | WHATWG HTML 6.1, 6.6, 6.8, 6.11.5 | CC BY 4.0 | algoritmii |
| 2026-12-17 | probele cu Quill, CodeMirror 5 și 6, ProseMirror, Lexical, Slate, Trix, MediumEditor, SortableJS, flatpickr, Cleave | pachetele publice npm | MIT; BSD | doar rulate, ca pagini de probă; nimic copiat în hub |
| 2026-12-17 | `src/cripto/hash.rs` (SHA-1, SHA-2, HMAC, HKDF, PBKDF2) | FIPS 180-4; RFC 2104, 5869, 8018 | publice (NIST, RFC) | algoritmii; constantele SHA-2 se calculează din rădăcinile numerelor prime, nu sunt copiate |
| 2026-12-17 | `src/cripto/aes.rs` (AES și modurile lui) | FIPS 197; NIST SP 800-38A, 800-38D; RFC 3394 | publice | algoritmii; tabela de substituție se calculează, nu e copiată |
| 2026-12-17 | `src/cripto/numar.rs` (numere mari) | P. Montgomery, „Modular multiplication without trial division”, 1985 | articol public | algoritmul |
| 2026-12-17 | `src/cripto/rsa.rs` | RFC 8017 (PKCS #1 v2.2); FIPS 186-5 (numerele prime, Miller–Rabin) | publice | algoritmii |
| 2026-12-17 | `src/cripto/curbe.rs` (P-256, P-384, P-521, X25519, Ed25519) | NIST SP 800-186 (constantele curbelor, verificate cu `openssl ecparam`), SP 800-56A, FIPS 186-5; RFC 6979, 7748, 8032; J. Renes, C. Costello, L. Batina, 2016 și H. Hisil și alții, 2008 (formulele de adunare) | publice; articole | algoritmi, formule, constante |
| 2026-12-17 | `src/cripto/probe.txt` (răspunsuri de verificat) | făcute cu biblioteca Python `cryptography` 50 (peste OpenSSL), pe date inventate de noi | Apache-2.0 / BSD | doar cifrele de la ieșire, ca probă; niciun cod |
| 2026-12-17 | `src/js/79-chei.js` | W3C Web Cryptography Level 2, Secure Curves; RFC 7517, 7518, 8037 (JWK); X.690, RFC 5280, 5208, 5915 (formele cheilor) | W3C; RFC | algoritmii și formatele |
| 2026-12-17 | `src/js/64-incredere.js` | W3C Trusted Types; WHATWG HTML și DOM | W3C; CC BY 4.0 | algoritmii |
| 2026-12-17 | `src/js/92-navigare.js` | WHATWG HTML 7.2.6 („The navigation API”) | CC BY 4.0 | algoritmii |
| 2026-12-17 | `src/js/93-marunte.js`, `93-omul.js` | WHATWG HTML (close watchers), Storage, Notifications, Cookie Store; WICG Prioritized Task Scheduling; W3C Screen Orientation, Media Session, Media Capabilities, Geolocation, Screen Wake Lock, Web Share, requestIdleCallback, CSS Custom Highlight API | CC BY 4.0; W3C | algoritmii |
| 2026-12-17 | `src/comprimare.rs` (`CompressionStream`, `DecompressionStream`) | RFC 1950, 1951, 1952; W3C Compression Streams | RFC; W3C | formatele; căutarea repetărilor și lungimile codurilor sunt scrise de noi (D. Huffman, 1952) |
| 2026-12-17 | probele cu Vue 3, Vue Router 4, React 18, DOMPurify 3 | pachetele publice npm | MIT; MPL-2.0 sau Apache-2.0 (DOMPurify) | doar rulate, ca pagini de probă; nimic copiat în hub |
| 2026-12-17 | `src/js/93-tipar.js` (`URLPattern`) | WHATWG URL Pattern | CC BY 4.0 | algoritmii |
| 2026-12-17 | `src/html.rs`, scris din nou (construirea arborelui, 13.2.6; „adoption agency”, „Noah's Ark”, mutarea din tabele, conținutul străin) | WHATWG HTML 13.2 | CC BY 4.0 | algoritmii, din cunoașterea lor; verificați cu html5lib-tests (copia din WPT, doar ca teste) |
| 2026-12-17 | `src/curat.rs`, `src/js/65-curat.js` (`Sanitizer`, `setHTML`, HTML-ul pe bucăți, `createParserOptions`) | WHATWG HTML („dynamic markup insertion”), W3C Trusted Types | CC BY 4.0; W3C | purtarea, din cunoașterea standardului și din ce cer testele WPT; lista elementelor și atributelor permise implicit e tabelul standardului, așa cum îl cere testul `sanitizer-default-config.html` |
| 2026-12-17 | `src/js/94-servicii.js` (`caches`, `navigator.serviceWorker`) | W3C Service Workers; WHATWG Fetch („handle fetch”) | W3C; CC BY 4.0 | purtarea, din cunoașterea standardului și din ce cer testele WPT; niciun cod văzut sau copiat |
| 2026-12-17 | `src/js/73-integritate.js` (sume de control, `Integrity-Policy`, `Unencoded-Digest`, fișiere semnate, antetele cu structură) | W3C Subresource Integrity; WICG Signature-based Integrity; RFC 9421, 9530, 9651 | W3C; RFC | purtarea și formatele, din cunoașterea lor și din ce cer testele WPT. Cheia publică și semnăturile din `tests/pagina.rs` sunt cele de probă din RFC 9421 (B.1.4) și din testele WPT |
| 2026-12-17 | `src/js/89-masuri.js` (`largest-contentful-paint`, `event`, `first-input`) | W3C Paint Timing, Largest Contentful Paint, Event Timing | W3C | purtarea; locul și mărimea lucrurilor se iau de la gazdă |
| 2026-12-17 | `src/js/33-focus.js` (focusul prin cadre și ferestre, `inert`, textul selectat așa cum se vede, `window.find`) | WHATWG HTML 6.3, 6.6; W3C Selection API | CC BY 4.0; W3C | purtarea; ferestrele află de `blur` / `focus` ca în celelalte navigatoare, cum cer testele WPT, nu ca în litera standardului |
| 2026-12-17 | `src/js/94-curatare.js` (`Clear-Site-Data`, pagina văzută sau nu) | W3C Clear Site Data; WHATWG HTML 6.2; W3C Beacon | W3C; CC BY 4.0 | purtarea |
| 2026-12-17 | `src/js/71-fluxuri.js`, scris din nou (`ReadableStream`, `byobRequest`, `WritableStream`, `TransformStream`, fluxuri trimise la alte ferestre) | WHATWG Streams | CC BY 4.0 | algoritmii, din cunoașterea standardului și din ce cer testele WPT |
| 2026-12-17 | `src/brotli.rs` (Brotli: desfacerea și comprimarea) | RFC 7932 | RFC | formatul, din cunoașterea lui (textul RFC-ului nu s-a putut deschide de aici), verificat cu programul din Node.js folosit ca o cutie neagră: 11 fișiere, toate treptele de calitate, în ambele sensuri; niciun cod văzut sau copiat |
| 2026-12-17 | `src/brotli_dictionar.bin` (122 784 de octeți) și lista celor 121 de transformări | RFC 7932, anexele A și B | RFC | date. Scoase cu `tools/gen_brotli.mjs`: îi cere pe rând fiecare cuvânt programului de desfacere din Node.js. De comparat cu suma de control din RFC când textul lui se poate deschide (aici: CRC-32 `0x5136cb04`) |
| 2026-12-17 | `src/js/29-css.js` (proprietățile, valorile și prescurtările CSS), `src/js/75-stiluri.js` scris din nou (foile de stil) | W3C CSSOM, CSS Syntax, CSS Values, CSS Cascade, CSS Backgrounds, CSS Fonts, Selectors, Media Queries | W3C | regulile, din cunoașterea standardelor și din ce cer testele WPT; lista proprietăților e scrisă de noi |
| 2026-12-17 | `src/js/76-poze.js` (`srcset`, `sizes`, `loading`, `decode`) | WHATWG HTML 4.8.3, 4.8.4 | CC BY 4.0 | algoritmii |
| 2026-12-18 | `src/js/73-despartire.js` (`Cross-Origin-Opener-Policy`, rapoartele `coop`) | WHATWG HTML 7.1.3 (textul `source` din depozitul `whatwg/html`, citit în sesiune) | CC BY 4.0 | algoritmii. Unde testele WPT și textul se bat (numele rapoartelor, `about:blank`, o politică `sandbox` a paginii înseși), am urmat testele |
| 2026-12-18 | `src/js/88-acoperit.js` (`trackVisibility`, `isVisible`) | W3C Intersection Observer 2 (ciornă); CSS 2, anexa E (ordinea desenării) | W3C | purtarea, din cunoașterea lor și din ce cer testele WPT; niciun cod văzut sau copiat |
| 2026-12-18 | câmpurile legate de formular de către analizor (`html.rs`, `bridge.rs`), trimiterea formularelor, `<base target>`, cererile sincrone și răspunsurile CORS ținute minte (`70-retea.js`) | WHATWG HTML 4.10.17, 4.10.21, 13.2.6.1; WHATWG Fetch („CORS-preflight cache”), WHATWG XMLHttpRequest | CC BY 4.0 | algoritmii |
| 2026-12-18 | `src/js/89-miscari.js` (tranzițiile și animațiile scrise în CSS), valorile dintre umbre, filtre și `calc` din `89-animatii.js` | W3C CSS Transitions 1 și 2, CSS Animations 1 și 2, CSS Display 4, CSS Values 4, Filter Effects 1 | W3C | regulile, din cunoașterea standardelor și din ce cer testele WPT; niciun cod văzut sau copiat |
| 2026-12-18 | `@import` adus de legătură, atributele unui `<link>` (`75-stiluri.js`, `74-incarcare.js`), de unde vine un modul (`loading.rs`), `<meta http-equiv>` | WHATWG HTML 4.2.4, 4.2.5, 4.2.6, 8.1.4; W3C CSSOM, CSS Cascade 5 | CC BY 4.0, W3C | algoritmii |
| 2026-12-18 | `closedby`, ordinea tastei Tab prin meniurile deschise (`33-ferestre.js`, `95-intrare.js`) | WHATWG HTML 4.11.4, 6.6, 6.12 | CC BY 4.0 | algoritmii |
| 2026-12-18 | `src/js/77-tipat.js`, partea de numere din `29-css.js` (valorile CSS ca obiecte, calculele) | W3C CSS Typed OM 1, CSS Values and Units 4 și 5 | W3C | regulile și algoritmii, din cunoașterea standardelor și din ce cer testele WPT; niciun cod văzut sau copiat |
| 2026-12-18 | `src/medii.rs` (întrebările despre ecran) | W3C Media Queries 4 și 5, CSSOM (scrierea înapoi) | W3C | gramatica și regulile |
| 2026-12-18 | `src/culoare.rs` scris din nou, `src/socoteli.rs` | W3C CSS Color 4 și 5 (spațiile, matricele dintre ele, curbele `oklab` ale lui Björn Ottosson, amestecul, părțile `none`) | W3C; `oklab`: domeniu public | formulele și constantele publicate; codul e scris de noi |
| 2026-12-18 | `textInput`, `accesskey`, `getTargetRanges`, ștergerea pe cuvinte (`94-scris.js`, `95-intrare.js`) | W3C UI Events, Input Events 2; WHATWG HTML 6.7 | W3C, CC BY 4.0 | purtarea, din standarde și din ce cer testele WPT |
| 2026-12-18 | resturile workerilor (`97-lucratori.js`, `60-cadre.js`) | WHATWG HTML 2.7, 10.2 | CC BY 4.0 | algoritmii |
