# Progresul legăturii cu pagina (`cyber_pagina`, treapta N3b)

Planul și pragurile: `navigator/js/docs/PLAN-N3b.md` (aprobat de centru, C-199, nota din 15 dec 20:55). Aici stau loturile și cifrele.

## Măsura (scrisă pe 15 dec 2026, înaintea oricărei cifre)
- WPT la commit-ul `77889c948cfaee768a59a901275acebc3f0ff3fe` (același ca bara navigatorului), clonat la fiecare sesiune, în afara hub-ului.
- Se numără **fișiere** (ca în bara navigatorului), doar cele scrise cu `testharness.js`: `.html`, `.htm`, `.xhtml`, `.xht`, `.xml`, `.svg` care îl încarcă, plus `.any.js` și `.window.js` (rulate în pagină). Nu se numără: fișierele ajutătoare (`support/`, `resources/`, cele care nu încarcă `testharness.js`), testele de desen („reftest”) și testele care cer doar „să nu cadă” (`crash`) — desenul e al laboratorului, iar „nu cade” ar umfla cifra.
- Un fișier **trece** doar dacă se termină, fără eroare de rulare, și toate testele din el trec, în cel mult 20 s. Orice altceva = picat: funcție lipsă, `iframe`, ajutoare WPT care cer un server, timp depășit, cădere.
- Separat, informativ: câte teste mici din interiorul fișierelor trec, din câte au apucat să ruleze.
- Comanda, din `navigator/pagina/`: `cargo run --release --example wpt -- <copia WPT> dom/nodes`.
- Pragurile: B1 = `dom/nodes` ≥ 50 %; B2 = `dom/events` ≥ 50 %.

## Ultima măsurătoare (16 dec 2026, sesiunea 16)
Cu serverul WPT, doar local, în cloud (`tools/SERVER_WPT.md`). 0 căderi ale motorului. „Început” = cifra de la sfârșitul sesiunii 15 (același cod); la rândurile cu țintă și la încă 12 dosare, măsurată din nou azi. Tabelele vechi: în istoricul hub-ului.

| Dosar WPT | Prag / ținta lotului | Început de sesiune | Acum | Atins? |
|---|---|---|---|---|
| `html/canvas/element` | 50 % | 37 / 1 365 = 2,7 % | **1 030 / 1 365 = 75,5 %** | da |
| `html/canvas/offscreen` | — | nemăsurat ¹ | **978 / 1 079 = 90,6 %** | — |
| `web-animations` | 40 % | 1 / 144 = 0,7 % | **65 / 144 = 45,1 %** | da |
| `css/css-font-loading` + `css/geometry` | — ² | 6 / 57 = 10,5 % | **42 / 57 = 73,7 %** | — |
| `html/dom` | 70 % | 135 / 244 = 55,3 % | **190 / 244 = 77,9 %** | da |
| `import-maps` | 47 din 49 | 43 / 49 = 87,8 % | **48 / 49 = 98,0 %** | da |
| `resource-timing` + `navigation-timing` + `user-timing` + `performance-timeline` | cele 3 teste înapoi | 179 / 306 = 58,5 % | **184 / 306 = 60,1 %** | da |
| `dom/nodes` | 50 % (B1) | 352 / 419 = 84,0 % | **354 / 419 = 84,5 %** | da |
| `dom/events` | 50 % (B2) | 122 / 182 = 67,0 % | **122 / 182 = 67,0 %** | da |
| `fetch` | 30 % (B4) | 249 / 521 = 47,8 % | **252 / 521 = 48,4 %** | da |
| `cookies` + `webstorage` | 60 % (B5) | 126 / 143 = 88,1 % | **126 / 143 = 88,1 %** | da |
| `encoding` | — | 142 / 153 = 92,8 % | **144 / 153 = 94,1 %** | — |
| `preload` | — | 53 / 73 = 72,6 % | **54 / 73 = 74,0 %** | — |
| `html/syntax` | — | 172 / 235 = 73,2 % | **172 / 235 = 73,2 %** | — |
| `html/semantics/scripting-1/the-script-element` | — | 408 / 477 = 85,5 % | **408 / 477 = 85,5 %** | — |
| `html/browsers` | — | 539 / 784 = 68,8 % | **539 / 784 = 68,8 %** | — |
| `html/webappapis` | — | 280 / 346 = 80,9 % | **282 / 346 = 81,5 %** | — |
| `web-locks` | — | 24 / 30 = 80,0 % | **24 / 30 = 80,0 %** | — |
| `shadow-dom` | — | 165 / 351 = 47,0 % | **165 / 351 = 47,0 %** | — |
| `IndexedDB` | — | 213 / 229 = 93,0 % | **213 / 229 = 93,0 %** | — |
| `workers` | — | 220 / 279 = 78,9 % | **220 / 279 = 78,9 %** | — |
| `custom-elements` | — | 149 / 222 = 67,1 % | **149 / 222 = 67,1 %** | — |
| `content-security-policy` | — | 701 / 931 = 75,3 % | **700 / 931 = 75,2 %** | — ³ |
| `upgrade-insecure-requests` | — | 159 / 195 = 81,5 % | **159 / 195 = 81,5 %** | — |
| `mixed-content` | — | 276 / 389 = 71,0 % | **276 / 389 = 71,0 %** | — |
| `<object>` + `<embed>` | — | 21 / 33 = 63,6 % | **21 / 33 = 63,6 %** | — |
| `webmessaging` | — | 122 / 140 = 87,1 % | **125 / 140 = 89,3 %** | — |
| `html/semantics`: `popovers`, `interactive-elements`, `the-button-element` | — | 118 / 218 = 54,1 % ⁴ | **118 / 218 = 54,1 %** | — |
| `eventsource` | — | 61 / 66 = 92,4 % | **61 / 66 = 92,4 %** | — |
| `xhr` | — | 260 / 334 = 77,8 % | **260 / 334 = 77,8 %** | — |
| `websockets` | — | 191 / 214 = 89,3 % | **191 / 214 = 89,3 %** | — |
| `dom`: `ranges`, `traversal`, `collections`, `lists`, `abort` | — | 79 / 109 = 72,5 % | **79 / 109 = 72,5 %** | — |
| `url` | — | 31 / 35 = 88,6 % | **31 / 35 = 88,6 %** | — |
| `streams` | — | 52 / 87 = 59,8 % | **52 / 87 = 59,8 %** | — |
| `FileAPI` | — | 49 / 69 = 71,0 % | **49 / 69 = 71,0 %** | — |

¹ Dosarul a fost măsurat prima dată când desenul era scris. ² Ținta nu a fost scrisă înainte de cod. ³ Testul pierdut (`blob-url-inherits-from-initiator`) iese când bine, când prost, și cu codul de la început: depinde de cât de încărcată e mașina. ⁴ În sesiunea 15 era scris 114 / 220; codul de atunci, măsurat din nou azi, dă 118 / 218. De unde veneau cele două teste în plus nu am aflat.

**Pierderi față de începutul sesiunii**, căutate fișier cu fișier la dosarele cu țintă, `dom/nodes`, `dom/events`, `cookies` + `webstorage`, `custom-elements`, `web-locks`, `webmessaging`, `eventsource`, `xhr`, `html/syntax`, `preload`, CSP și `popovers`: niciuna, afară de cea de la ³. La celelalte s-a comparat doar totalul: niciunul mai mic.

### De știut despre cifre
- **Rulatorul, schimbat pe 16 dec (sesiunea 16):** pozele PNG și GIF sunt decodate, iar fonturile TrueType au litere adevărate (`examples/comun/png.rs`, `litere.rs`), doar pentru `canvas`; fără ele, testele cu poze și scris nu au ce desena. Arborele de probă nu aduce singur fonturile foilor de stil: le aduce legătura (`loads_fonts`). Pagina se socotește desenată la un cadru după ce are voie (`painted`). Pozele SVG nu se desenează.
- **Rulatorul, schimbat pe 16 dec (sesiunea 15):** pagina testului se dă în codificarea ei adevărată și cu momentul la care a pornit cererea; arborele de probă știe acum felul de afișare obișnuit al fiecărui element și direcția scrisului (`src/stil.rs`), iar `<plaintext>` e înțeles ca în standard (câteva teste din `html/syntax` treceau înainte din întâmplare).
- **Rulatorul, schimbat pe 16 dec (sesiunea 14):** rezultatul se ia doar de la pagina testului, nu și de la cadrele sau ferestrele ei, care puteau răspunde în locul ei. Arborele de probă socotește acum stilurile simple (`src/stil.rs`), ca `getComputedStyle` să poată răspunde: multe teste CSP despre stiluri nu se pot verifica altfel. În dosarele unde contează cel mai mult (`style-src`, `nonce-hiding`, `inheritance`, `media-src`), 19 teste din 90 trec numai datorită acestor stiluri simple (75 cu ele, 56 fără); cifra fără ele, pe tot dosarul CSP, nu am măsurat-o. La `dom/ranges` și celelalte, 110 → 109: un test oprit la limita de timp a fost, probabil, numărat de două ori în prima rulare (și trecut, și oprit); fișierele sunt 109.
- **Serverul WPT.** Pornit prima dată în sesiunea 13, cu voia lui Adrian (DECIZII, 16 dec 07:44): doar în mediul din cloud, doar pe 127.0.0.1. Nu are HTTP/2 și HTTP/3: testele lor se numără ca picate. Cât timp un răspuns e pe drum, ceasul testului e cel adevărat; altfel sare la următoarea sarcină, ca înainte.
- **Rulatorul, schimbat pe 16 dec (sesiunea 13):** paginile, scripturile și răspunsurile vin prin rețea (HTTP/1.1, TLS, WebSocket, memorie de pagini, cookie-uri, ferestre deschise de scripturi). Variantele unui test (`META: variant`) nu se rulează separat, ca până acum: câteva fișiere pică din cauza asta.
- **Rulatorul, schimbat pe 16 dec (sesiunea 11):** fișierele `.mjs` se dau cu tipul `text/javascript`, ca la serverul WPT; înainte primeau alt tip și nu se încărcau. Numărul de fișiere nu s-a schimbat.
- **Rulatorul, schimbat pe 16 dec (sesiunea 12):** `test_driver.click` și `send_keys` sunt funcții obișnuite, ca în ajutorul WPT (unele teste le cheamă cu `new`); la copia de teste s-a adăugat dosarul ajutător `close-watcher`. Numărul de fișiere nu s-a schimbat.
- **Fără așezare în pagină.** Arborele de probă nu știe unde stau elementele. Ca testele cu mouse-ul să poată rula, el răspunde că orice element din pagină umple ecranul. 9 teste din `dom/events` trec numai datorită acestei simplificări (măsurat când cifra fără ele era 107 / 182).
- Din testele `popover` și `dialog` picate, cele mai multe cer locul și stilul adevărat al elementelor: se vor putea măsura doar în `web/`.
- Mouse-ul și tastatura din teste vin prin `Page::enable_test_input`, pornit doar de rulator.

## Loturile
| Data | Lot | Ce | Stare |
|---|---|---|---|
| 2026-12-15 | B0 | crate-ul `cyber_pagina`, trăsătura `Pagina` (`src/tree.rs`), arborele de probă, rulatorul WPT | gata; laboratorul încă nu a scris „bun” |
| 2026-12-15 | B1 | nodurile, selectorii, colecțiile vii, atributele, intervalele, `MutationObserver`, XPath | gata, pragul atins |
| 2026-12-15 | B2 | evenimentele, mouse, degete, rotiță, tastatură, formulare, timere | gata, pragul atins |
| 2026-12-15 | B3 | scripturile (`defer`, `async`, module, `blob:`, `data:`), cadrele (fiecare cu lumea lui; cele din alt site sau `sandbox` sunt izolate) | gata pe testele proprii; `async` rulează în ordinea din pagină |
| 2026-12-15 | B4 | `fetch`, `XMLHttpRequest`, `URL`, `Headers`, `FormData`, `Blob`, CORS, fluxuri, `WebSocket` | gata; pragul măsurat cinstit și atins în sesiunea 13 |
| 2026-12-15 | B5 | cookie-uri (RFC 6265bis), `localStorage`, `sessionStorage`, istoricul, `location` | gata; pragul măsurat cinstit și atins în sesiunea 13 |
| 2026-12-15 | B6, partea 1 | observatorii, `matchMedia`, elemente proprii, shadow DOM, `Intl` (română și engleză), `crypto`, foi de stil din scripturi, derulare și redimensionare, `performance` | în lucru |

| 2026-12-16 | B6, partea 2 | `indexedDB` (păstrată de gazdă între vizite), `Worker` și `SharedWorker`, `EventSource`, răspunsuri primite pe bucăți. Țintele, scrise înainte de cod: dosarul WPT `IndexedDB` ≥ 60 %, `workers` ≥ 40 % | gata, țintele atinse (90,8 % și 64,5 %) |
| 2026-12-16 | B6, partea 3 | elementele proprii după standard (callback-urile la sfârșitul operației, `ElementInternals`, elemente proprii în formulare), `:checked`, `:focus`, `:defined`, `:state()` vii, hărțile de module (`importmap`), `import.meta.url` | gata |
| 2026-12-16 | B6, partea 4 (memoria și viteza) | nodurile, cadrele și workerii pe care nu îi mai ține nimeni se eliberează; listele lungi de noduri; pornirea paginilor | gata; viteza generală a nodurilor rămâne de îmbunătățit |
| 2026-12-16 | B6, partea 5 (viteza nodurilor și a evenimentelor) | setul fix de 8 scripturi din `bench/` (`cargo run --release --example viteza`), scris înainte de orice schimbare. Ținta, scrisă înainte de cod: totalul −50 % față de 6 109 ms (măsurat azi, aceeași mașină), fără nicio scădere în WPT sau test262 | gata: −69 % (tabelul de la „Viteza”) |
| 2026-12-16 | B6, partea 6 (arborii din umbră, „shadow DOM”) | arborii din umbră scriși direct în HTML (`<template shadowrootmode>`), `getHTML`, `setHTMLUnsafe`, focalizarea și tasta Tab prin ei, evenimente și schimbări rapide și în paginile care îi folosesc. Ținta, scrisă înainte de cod: dosarul WPT `shadow-dom` 29,9 % → cel puțin 38 % | gata: 45,6 % |
| 2026-12-16 | B6, partea 7 (`document.write`) | textul scris de un script intră chiar în analizorul paginii: jumătăți de etichete, scripturi scrise de scripturi, cadre umplute cu `document.open` / `write` / `close`. Ținta nu a fost scrisă înainte (lotul a pornit din lista testelor picate) | gata: `html/webappapis` 39,9 → 56,6 % |
| 2026-12-16 | B6, partea 8 (scripturile care se încarcă singure) | scripturile `async` și cele puse de alte scripturi se aduc fără să oprească pagina și rulează când sosesc; `defer`, modulele și scripturile care opresc citirea își păstrează ordinea; `load` le așteaptă pe toate; ce cere standardul la pregătirea unui script. Ținta, scrisă înainte de cod: dosarul WPT `the-script-element` 42,8 % → cel puțin 52 % (159 din cele 273 picate cer serverul WPT) | gata: 42,8 → **56,2 %** |
| 2026-12-16 | B6, partea 9 (erorile) | `unhandledrejection` / `rejectionhandled` după standard, fișierul și rândul adevărat în erori, restul mărunt din `html/webappapis`. Ținta, scrisă înainte de cod: `html/webappapis` 56,6 % → cel puțin 63 % | gata: 56,6 → **72,3 %** |
| 2026-12-16 | B6, partea 10 (registrele proprii de elemente) | `new CustomElementRegistry()`, elemente proprii diferite în fiecare arbore din umbră. Ținta, scrisă înainte de cod: `custom-elements` 43,2 % → cel puțin 56 % | gata: 43,2 → **64,4 %** |
| 2026-12-16 | B6, partea 11 (ferestrele paginii) | `popover` (meniurile care se deschid peste pagină, folosite mult de GitHub), `<dialog>` cu `showModal`, butoanele cu `command` / `commandfor`, tasta Esc și clicul în afară, `<details>`. Prima cifră, înainte de cod: `html/semantics/popovers` 1 / 89, `interactive-elements` 21 / 105, `the-button-element` 1 / 26, împreună 23 / 220 = 10,5 %. Ținta: împreună cel puțin 30 % | gata: 10,5 → **50,0 %** (110 / 220) |
| 2026-12-16 | B6, partea 12 (adresa, istoricul, originea) | obiectul `location` cu forma din standard, `pushState` cu adresă goală, istoricul cadrelor, obiectul nou `Origin`. Prima cifră, înainte de cod: `html/browsers/history` 52 / 143, `html/browsers/origin/api` 0 / 14, împreună 52 / 157 = 33,1 %. Ținta: împreună cel puțin 43 % | gata: 33,1 → **53,5 %** (84 / 157) |
| 2026-12-16 | B6, partea 13 (serverul WPT) | serverul de teste pornit local, în cloud (`tools/SERVER_WPT.md`); rulatorul ia de la el paginile, scripturile și răspunsurile programelor lui, pe fire separate, cu cookie-uri. Prima cifră cinstită, înainte de orice schimbare în legătură: `fetch` **154 / 521 = 29,6 %** (pragul B4: 30 %), `cookies` + `webstorage` **83 / 143 = 58,0 %** (pragul B5: 60 %) | gata |
| 2026-12-16 | B6, partea 14 (ferestre legate între ele) | `window.open` dă o fereastră adevărată, în același motor: `opener`, `postMessage`, `close`, numele ferestrelor, formulare și legături cu `target`, `sessionStorage` pe fereastră; fereastra rămâne același obiect când își schimbă pagina și arată altui site doar partea îngustă. Ținta, scrisă înainte de cod: `cookies` + `webstorage` 58,0 % → cel puțin 66 % (cu pragul B5 atins) | gata, cu părțile 15–17: 58,0 → **88,1 %** |
| 2026-12-16 | B6, partea 15 (cererile spun de unde vin) | `Referer` cu politica paginii, `Origin`, `Sec-Fetch-*`, cookie-uri `SameSite`, formulare POST în cadre, `document.referrer`, răspunsuri refuzate după antet (`nosniff`, CORP, `X-Frame-Options`), conținut amestecat; imaginile și foile de stil trec prin aceleași reguli. Ținta, scrisă înainte de cod: `fetch` 29,6 % → cel puțin 36 % (cu pragul B4 atins) | gata, cu părțile 16–17: 29,6 → **45,9 %** |
| 2026-12-16 | B6, partea 16 (memoria de pagini HTTP, „cache”) | regulile RFC 9111 într-un modul gata de folosit și de navigatorul adevărat (`src/cache.rs`), ca borcanul de cookie-uri. Prima cifră, înainte de cod: `fetch/http-cache` 0 / 14, împreună cu `fetch/api/request` și `stale-while-revalidate` 20 / 56. Ținta: `http-cache` cel puțin 7 / 14 | gata: 0 → **10 / 14**; cele trei dosare împreună 20 → **37 / 56** |
| 2026-12-16 | B6, partea 17 (istoricul comun) | Înapoi / Înainte între paginile cadrelor și ale ferestrelor deschise, `document.domain`. Cifra de pornire: `html/browsers` 25,8 % la începutul sesiunii (cu serverul), 40,4 % după părțile 14–15. Ținta, scrisă înainte de cod: cel puțin 50 % | gata: 25,8 → **64,2 %**; din ea, `history` + `origin/api` 54,8 → **80,9 %** |
| 2026-12-16 | B6, partea 18 (politica de conținut, „CSP”) | site-ul spune paginii ce are voie să încarce și să ruleze (CSP nivelul 3): scripturi, stiluri, imagini, cadre, formulare, workeri, `eval`; antetul și `<meta>`, varianta care doar anunță, evenimentul `securitypolicyviolation`, rapoartele, moștenirea în cadre și workeri. Prima cifră, înainte de cod: `content-security-policy` **291 / 931 = 31,3 %** (cu serverul WPT). Ținta: cel puțin 55 % (512 / 931), fără scăderi în celelalte dosare și în test262 | gata: 31,3 → **73,8 %** |
| 2026-12-16 | B6, partea 19 (trecerea singură la https) | `upgrade-insecure-requests` (pagina cere ca toate adresele `http` ale ei să meargă pe `https`) și conținutul amestecat, nivelul 2: imaginile, filmele și sunetele `http` ale unei pagini sigure se cer pe `https`, restul se opresc. Prima cifră, înainte de cod: `upgrade-insecure-requests` **47 / 195 = 24,1 %**, `mixed-content` **177 / 389 = 45,5 %**. Ținta: cel puțin 60 % și 65 % | gata: 24,1 → **81,5 %** și 45,5 → **70,7 %** |
| 2026-12-16 | B6, partea 20 (`<object>` și `<embed>`) | pagini, imagini și text arătate cu `<object>` / `<embed>`: fereastra lor, evenimentele `load` / `error`, conținutul de rezervă, regulile de rețea. Prima cifră, înainte de cod: dosarele `the-object-element` + `the-embed-element` și testele lor din `content-security-policy`, împreună **16 / 51 = 31,4 %**. Ținta: cel puțin 60 % | gata: 31,4 → **76,5 %** |
| 2026-12-16 | B6, partea 21 (memoria și viteza intervalelor) | în motor, ce e ținut doar „slab” (`WeakMap`, `WeakSet`, `WeakRef`, `FinalizationRegistry`) se eliberează cu adevărat; înainte rămânea în memorie până la închiderea paginii. Intervalele (`Range`) nefolosite nu mai încetinesc pagina. Prima cifră, înainte de cod, fiecare test rulat singur: `Range-mutations-dataChange` 11,7 s, `Range-surroundContents` 14,1 s, `Range-insertNode` 12,5 s. Ținta: fiecare sub 6 s | gata în motor; viteza, parțial: ținta atinsă la unul din trei teste (~5 s), celelalte două au ajuns la ~9 s |
| 2026-12-16 | B6, partea 22 (scrierile din Asia de Est și codificarea paginii) | paginile chinezești, japoneze și coreene vechi (GBK, GB18030, Big5, EUC-JP, ISO-2022-JP, Shift_JIS, EUC-KR) citite și scrise după standardul „Encoding”; pagina știe în ce codificare a venit (`document.characterSet`), iar formularele și adresele se trimit în ea. Prima cifră, înainte de cod (sesiunea 14): `encoding` **27 / 153 = 17,6 %**. Ținta: cel puțin 55 % | gata: `encoding` 17,6 → **92,8 %** (77,8 % când mașina era încărcată); din cele 11 rămase, câteva trimit mii de formulare și depășesc limita de 20 s |
| 2026-12-16 | B6, partea 23 (pagina pe măsură ce vine) | paginile cadrelor și a filei se citesc pe bucăți, cum vin din rețea, nu abia la sfârșit; cât pagina stă după un script, legătura se uită înainte în text și cere din timp scripturile, stilurile și pozele de mai jos; ce s-a cerut din timp (și cu `<link rel=preload>` / `modulepreload` sau din antetul `Link`) se folosește, nu se mai cere o dată; `performance` spune ce fișiere s-au adus și când. Primele cifre, înainte de cod, cu serverul: `preload` **12 / 73 = 16,4 %**, `html/syntax` 139 / 235 = 59,1 % la începutul sesiunii (149 după partea 22; o parte trec din întâmplare, pentru că `<plaintext>` nu era înțeles), `the-script-element` 384 / 477 = 80,5 %. Ținta: `preload` cel puțin 45 %, `html/syntax` cel puțin 65 %, `the-script-element` cel puțin 83 % | gata: `preload` 16,4 → **72,6 %**, `html/syntax` 59,1 → **73,2 %**, `the-script-element` 80,5 → **85,5 %** |
| 2026-12-16 | B6, partea 24 (paginile ținute vii la Înapoi, „bfcache”) | pagina părăsită nu se mai aruncă: stă oprită (ceasurile ei stau, răspunsurile din rețea o așteaptă) și la Înapoi sau Înainte apare pe loc, cum a fost lăsată; pentru filele deschise de scripturi o face legătura, pentru pagina însăși navigatorul, cu două funcții noi (`Page::freeze`, `Page::thaw`). Prima cifră, înainte de cod: `html/browsers/browsing-the-web/back-forward-cache` **0 / 23** (cel puțin 6 cer `ServiceWorker` sau `navigator.locks`, pe care nu le avem). Ținta: cel puțin 10 / 23, fără scăderi în `html/browsers` | gata: 0 → **15 / 23**; `html/browsers` 65,8 → 68,8 %. O pagină care ține o încuietoare (`navigator.locks`), o bază `indexedDB`, un `WebSocket` sau un `EventSource` deschis nu se păstrează, se încarcă din nou |
| 2026-12-16 | B6, partea 25 (timpii paginii) | `performance.timing` și `performance.navigation` (site-urile mari le citesc fără să întrebe dacă există), intrarea `navigation`, intrările `resource` întregi, observatorii lor, `navigator.locks`. Prima cifră, înainte de cod, pe codul de la începutul sesiunii: `resource-timing` + `navigation-timing` + `user-timing` + `performance-timeline` **57 / 306 = 18,6 %** (97 după partea 23). Ținta: cel puțin 50 % | gata: 18,6 → **58,5 %**; `web-locks` 1 → 24 / 30. Pe drum, `navigator.locks` a oprit workerii paginilor `http`; găsit la măsurătoarea finală, reparat, cu test propriu |
| 2026-12-16 | B6, partea 26 (atributele ca proprietăți, textul văzut, direcția) | proprietățile elementelor (`form.method`, `input.maxLength`, `dir`, `table.cellPadding` …) după regulile standardului, `innerText` / `outerText` cum se vede pagina (rânduri, spații, ce e ascuns), `:dir()`, `lang` și `translate`. Prima cifră, înainte de cod: `html/dom` **107 / 244 = 43,9 %**. Ținta: cel puțin 55 % | gata, la limită: `html/dom` 43,9 → **55,3 %** (ținta 55); din cele 109 rămase, 41 cer oprirea desenului până vin stilurile (`blocking=render`), 28 țin de atributele globale, 21 de căutarea după nume pe document |
| 2026-12-16 | B6, partea 27 (suma de control și defectele mici) | harta de module spune și suma de control a fișierelor (`"integrity"` în `importmap`): un fișier schimbat pe drum nu mai rulează, nici prin `import`, nici cerut din timp; cele trei teste pierdute la timpii paginii. Prima cifră, înainte de cod: `import-maps` **43 / 49**, cu patru fișiere picate din cauza sumei de control. Ținta: cel puțin 47 / 49 și cele trei teste înapoi | gata: 43 → **48 / 49**, cele trei teste înapoi. Pe drum, un defect de siguranță: un cadru al altui site putea schimba modulele paginii prin harta lui; acum fiecare fereastră are harta ei |
| 2026-12-16 | B6, partea 28 (căutarea după nume și oprirea desenului) | `document.numeleFormularului`; pagina nu se desenează până nu vin stilurile și scripturile care o cer (`blocking=render`, `rel=expect`). Prima cifră, înainte de cod: `html/dom` **135 / 244 = 55,3 %**. Ținta: cel puțin 70 % | gata: `html/dom` 55,3 → **77,9 %**. Un nume din pagină nu ascunde ce are documentul mereu (`document.forms`), cum vor și celelalte navigatoare |
| 2026-12-16 | B6, partea 29 (desenul din scripturi, `canvas` 2D) | `getContext('2d')`: forme, linii, umpleri cu culori, treceri de culoare și modele, transformări, decupaj, compunere, umbre, imagini, puncte citite și scrise; desenul se face în memorie, cu codul nostru, și pagina primește poza gata (graficele de la Kitco cer asta). Prima cifră, înainte de cod: `html/canvas/element` **37 / 1 365 = 2,7 %**. Ținta: cel puțin 50 % | gata: `html/canvas/element` 2,7 → **75,5 %**, `html/canvas/offscreen` (nemăsurat înainte de cod) **90,6 %**. Din cele 335 rămase, 168 cer desenarea elementelor HTML pe `canvas`, o propunere |
| 2026-12-16 | B6, partea 30 (fonturile din scripturi) | `FontFace`, `document.fonts` după standard, scrisul pe `canvas` cu litere adevărate. Prima cifră (codul de la începutul sesiunii): `css/css-font-loading` + `css/geometry` **6 / 57 = 10,5 %**. Ținta nu a fost scrisă înainte de cod: lotul a pornit din testele de scris pe `canvas` | gata: 10,5 → **73,7 %** |
| 2026-12-16 | B6, partea 31 (animațiile din scripturi) | `element.animate()` și tot ce ține de el (Web Animations): pornire, pauză, sfârșit, promisiuni, evenimente, valorile dintre cadre; pagina primește stilul fiecărui cadru. Prima cifră, înainte de cod: `web-animations` **1 / 144 = 0,7 %**. Ținta: cel puțin 40 % | gata: 0,7 → **45,1 %**. Pe drum, un defect al motorului: `a?.(b).c` nu se oprea când `a` lipsește, iar `delete a?.b` nu era înțeles; reparate, cu test propriu |
| 2026-12-16 | B6, partea 32 (obiectele SVG din scripturi) | desenele SVG (pictograme, grafice, hărți) văzute din scripturi: lungimi, liste, transformări, lungimea unui traseu și punctul de pe el, dreptunghiul unei forme, matricele spre ecran, măsurile textului, `SVGAElement.href` și restul. Prima cifră, înainte de cod: `svg` fără `svg/animations` **49 / 532 = 9,2 %** (vreo 130 dintre ele cer citirea proprietăților CSS, a paginii, nu a legăturii). Ținta: cel puțin 40 % | gata: 9,2 → **56,4 %** (300 din 532). Întreg dosarul `svg`: 6,3 → **70,3 %** |
| 2026-12-16 | B6, partea 33 (animațiile scrise în SVG) | `<animate>`, `<set>`, `<animateTransform>`, `<animateMotion>`: semnele „se încarcă” de pe multe site-uri. Prima cifră, înainte de cod: `svg/animations` **3 / 295 = 1,0 %**. Ținta: cel puțin 45 % | gata: 1,0 → **95,3 %** (281 din 295) |
| 2026-12-16 | B6, partea 34 (resturi din `shadow-dom` și `fetch`) | sloturile puse unul în altul și conținutul lor de rezervă, sloturile date din script, căutarea după punct și selecția în arborii din umbră; resturile mărunte din `fetch`, `fetchLater` (cererea care pleacă la închiderea paginii, folosită de statistici). Cifrele de la începutul sesiunii: `shadow-dom` 165 / 351 = 47,0 %, `fetch` 252 / 521 = 48,4 %. Ținta, scrisă înainte de cod: cel puțin 52 % și 54 % (75 din testele `shadow-dom` picate cer așezarea în pagină, 35 o propunere; 34 din `fetch` sunt șabloane, nu teste) | gata: `shadow-dom` 47,0 → **52,1 %**, `fetch` 48,4 → **58,2 %** |
| 2026-12-16 | B6, partea 35 (`WebAssembly`) | programele gata compilate ale jocurilor: citirea și verificarea unui modul, executarea lui (în motor, `js/src/wasm/`), obiectele `Module`, `Instance`, `Memory`, `Table`, `Global`, erorile proprii, `compileStreaming` / `instantiateStreaming`; fără instrucțiunile pe vectori (SIMD), fără obiectele cu curățare automată (GC) și fără excepții — rămân pentru mai târziu. Cifra de la început: dosarul `wasm` 2 / 413 = 0,5 %. Ținta, scrisă înainte de cod: cel puțin 45 % din `wasm` (186 din 413) | gata: 0,5 → **56,9 %** (235 din 413) doar cu partea asta; cu părțile 36 și 37, **75,3 %** (311 din 413). Testele oficiale ale limbajului, fără cele trei familii lăsate pe dinafară: 97 din 97 în dosarul de sus, 41 din 41 la mai multe memorii, 22 din 25 la memoriile de 64 de biți |
| 2026-12-16 | B6, partea 36 (`WebAssembly`: vectorii) | instrucțiunile pe vectori de 128 de biți (SIMD), cerute de jocurile construite în ultimii ani, și cele „relaxate”. Cifra de la început: `wasm/core/simd` + `wasm/core/relaxed-simd` 0 / 66. Ținta, scrisă înainte de cod: cel puțin 90 % (60 din 66) | gata: 0 → **65 din 66** |
| 2026-12-16 | B6, partea 37 (`WebAssembly`: excepțiile) | erorile aruncate și prinse într-un program compilat (jocurile scrise în C++ le folosesc), în forma nouă a standardului și în cea veche, încă folosită; obiectul `Exception`, `JSTag`. Cifra de la început: `wasm/core/exceptions` + `wasm/jsapi/exception` + `wasm/jsapi/tag` 4 / 15. Ținta, scrisă înainte de cod: cel puțin 11 din 15 | gata: 4 → **13 din 15**; unul cere obiectele cu curățare automată, celălalt o propunere |

Lipsesc, știut: WebGL (`canvas` cu 3D; fără el, jocurile 3D nu desenează), din `WebAssembly` memoria împărțită între fire, obiectele cu curățare automată și modulele aduse cu `import`, `ServiceWorker`, ecranul întreg (`requestFullscreen`), obiectul `navigation`, atributul `csp` al cadrelor, „worklet”-urile, `WebTransport`, `byobRequest` la fluxurile de octeți. Un worker rulează pe rând cu pagina, nu în paralel cu ea.

Pragul lotului B6 (site-urile din grupul 1) nu e măsurat: cere pagina adevărată, adică legarea de `web/`.

## Biblioteci adevărate încercate (doar ca probă, nu stau în hub)
React 18, Vue 3, jQuery, Alpine, D3, AngularJS, lit-html, Preact, Bootstrap, Mithril, Knockout, lodash, moment, Handlebars, marked, DOMPurify, axios: paginile mici de probă merg. htmx se încarcă. Pe 16 dec, din nou sau în plus: React 18, Vue 3, jQuery, Alpine, D3, Dexie (peste `indexedDB`), Lit cu `importmap`, Shoelace (elemente proprii într-un formular) — toate merg. În sesiunea 13, din nou: React 18, Vue 3, jQuery, Alpine, htmx, Lit; în plus, o probă de „intră în cont cu alt site” (fereastră deschisă de pagină, care trimite răspunsul înapoi și se închide): merge. În sesiunea 16, grafice: Chart.js 4, ECharts 6, uPlot și lightweight-charts (graficele cu lumânări de pe site-urile de bursă) își desenează graficele întregi, cu litere românești (proba: `FONT=<font.ttf> cargo run --release --example pagina -- pagina.html`).

## Viteza
Mașina din cloud variază mult de la o zi la alta, deci contează comparația făcută în aceeași sesiune.
- **Pornirea unei pagini** (cu preludiul ținut minte): ~29 ms la sfârșitul sesiunii 9, ~21 ms acum, deși legătura a crescut. Prima pagină: ~95–130 ms.
- **Setul fix** de 8 scripturi (`bench/`, `cargo run --release --example viteza`), 16 dec, ambele variante construite și rulate la fel, una după alta (milisecunde):

| Script | Înainte | Acum |
|---|---|---|
| 01 elemente noi | 1 145 | 236 |
| 02 evenimente | 1 147 | 263 |
| 03 clicuri | 749 | 177 |
| 04 atribute, clase, stil | 1 148 | 409 |
| 05 mers prin arbore | 185 | 131 |
| 06 bucăți de HTML | 123 | 81 |
| 07 tabel de 1 000 de rânduri | 558 | 270 |
| 08 așteptări și observatori | 231 | 90 |
| **Total** | **5 287** | **1 655 (−69 %)** |

- **Sesiunea 12**, același set, ambele variante construite azi: 1 335 ms la sfârșitul sesiunii 11, 1 357 ms acum (media a trei rulări; +2 %, în marja mașinii). De două ori un lot a încetinit paginile (cu 20 %, apoi cu 13 % la elemente noi) și a fost îndreptat înainte de predare.
- **Sesiunea 13**, același set, ambele variante construite azi: 1 439 ms la sfârșitul sesiunii 12, 1 459 ms acum (media a trei rulări; +1 %, în marja mașinii). Setul motorului: 987 → 850 ms.
- **Sesiunea 14**, același set, ambele variante construite azi: 1 566–1 687 ms la sfârșitul sesiunii 13, 1 552–1 569 ms acum: nicio încetinire, deși fiecare încărcare trece acum și prin politica paginii. Setul motorului: 987 / 1 055 → 1 007 / 1 103 ms, în marja mașinii.
- **Sesiunea 15**, același set, ambele variante construite azi: 1 861–1 911 ms la sfârșitul sesiunii 14, 1 880–1 915 ms acum (+0,5 %, în marja mașinii). La ultimele două uniri sesiunea OS a măsurat +5 % și +3 %: de urmărit.
- **Sesiunea 16**, același set, ambele variante construite azi: 1 397–1 429 ms la sfârșitul sesiunii 15, 1 399–1 427 ms acum: nicio încetinire. De două ori un lot a încetinit tot setul cu ~17 %, fără legătură cu ce făcea (codul rar folosit stătea în drumul celui des folosit), și a fost îndreptat înainte de predare.
- **Pe bucăți:** element nou ~13 → ~4–5 µs; eveniment care urcă prin zece niveluri ~140 → ~9 µs; copia unui șablon de 20 de noduri ~130 → ~20 µs. Un nod scos din pagină când cineva o urmărește: ~97 → ~21 µs.
- **De ținut minte la unire:** construcția de acum se oprește la eroare (`panic = "abort"`), ca ținta OS-ului. Fără asta, pe calculatorul de probă, cifrele ies mai mari cu ~5–10 %, pentru ambele variante.
- **Listele lungi** (10 000 de rânduri într-o listă, 16 dec):

| Ce | Înainte | Acum |
|---|---|---|
| 1 000 de schimbări de atribut printr-o listă vie | 4 300 ms | 9 ms |
| 300 de schimbări prin `children[i]` | 2 420 ms | 4 ms |
| 1 000 de adăugări, cu `childNodes.length` după fiecare | 4 570 ms | 520 ms |
| 2 000 de căutări `getElementById`, cu o schimbare după fiecare | 930 ms | 12 ms |

- **Memoria:** 300 de cadre făcute și închise, cu 20 000 de înlocuiri de conținut: rămân sub 200 de noduri (test propriu). Înainte, nimic nu se elibera, iar după 64 de cadre pagina nu mai putea deschide altele.
- Încă încet: crearea unui obiect eveniment (~3–4 µs), schimbarea unui stil (~7 µs), parcurgerea listelor vii cu `for … of`.
