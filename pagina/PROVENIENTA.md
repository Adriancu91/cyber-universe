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
