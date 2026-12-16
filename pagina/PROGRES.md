# Progresul legăturii cu pagina (`cyber_pagina`, treapta N3b)

Planul și pragurile: `navigator/js/docs/PLAN-N3b.md` (aprobat de centru, C-199, nota din 15 dec 20:55). Aici stau loturile și cifrele.

## Măsura (scrisă pe 15 dec 2026, înaintea oricărei cifre)
- WPT la commit-ul `77889c948cfaee768a59a901275acebc3f0ff3fe` (același ca bara navigatorului), clonat la fiecare sesiune, în afara hub-ului.
- Se numără **fișiere** (ca în bara navigatorului), doar cele scrise cu `testharness.js`: `.html`, `.htm`, `.xhtml`, `.xht`, `.xml`, `.svg` care îl încarcă, plus `.any.js` și `.window.js` (rulate în pagină). Nu se numără: fișierele ajutătoare (`support/`, `resources/`, cele care nu încarcă `testharness.js`), testele de desen („reftest”) și testele care cer doar „să nu cadă” (`crash`) — desenul e al laboratorului, iar „nu cade” ar umfla cifra.
- Un fișier **trece** doar dacă se termină, fără eroare de rulare, și toate testele din el trec, în cel mult 20 s. Orice altceva = picat: funcție lipsă, `iframe`, ajutoare WPT care cer un server, timp depășit, cădere.
- Separat, informativ: câte teste mici din interiorul fișierelor trec, din câte au apucat să ruleze.
- Comanda, din `navigator/pagina/`: `cargo run --release --example wpt -- <copia WPT> dom/nodes`.
- Pragurile: B1 = `dom/nodes` ≥ 50 %; B2 = `dom/events` ≥ 50 %.

## Ultima măsurătoare (16 dec 2026, sesiunea 13)
**De aici înainte măsurătoarea se face cu serverul WPT** (doar local, în cloud: `tools/SERVER_WPT.md`). Fișierele numărate sunt aceleași; se schimbă doar că acum răspund și programele serverului. De aceea sunt două coloane „înainte”: cifra veche, fără server, și codul de la începutul sesiunii rulat cu serverul. Doar ultimele două coloane se pot compara între ele. 0 căderi ale motorului în rularea de acum (codul de la începutul sesiunii cădea de 2 ori la `popovers`).

| Dosar WPT | Prag | Fără server (sesiunea 12) | Cu serverul, început de sesiune | Acum | Atins? |
|---|---|---|---|---|---|
| `dom/nodes` | 50 % (B1) | 81,1 % | 81,6 % | **343 / 419 = 81,9 %** | da |
| `dom/events` | 50 % (B2) | 66,5 % | 66,5 % | **122 / 182 = 67,0 %** | da |
| `fetch` | 30 % (B4) | 15,0 % | 29,6 % | **239 / 521 = 45,9 %** | **da, măsurat cinstit** |
| `cookies` + `webstorage` | 60 % (B5) | 32,9 % | 61,5 % | **126 / 143 = 88,1 %** | **da, măsurat cinstit** |
| `html/browsers` | 50 % (ținta lotului) | 25,4 % | 25,8 % | **503 / 784 = 64,2 %** | da |
| `html/webappapis` | — | 72,8 % | 74,0 % | **267 / 346 = 77,2 %** | — |
| `shadow-dom` | — | 46,2 % | 45,9 % | **163 / 351 = 46,4 %** | — |
| `IndexedDB` | — | 91,7 % | 92,1 % | **213 / 229 = 93,0 %** | — |
| `workers` | — | 65,6 % | 73,8 % | **213 / 279 = 76,3 %** | — |
| `webmessaging` | — | 85,0 % | 85,7 % | **122 / 140 = 87,1 %** | — |
| `custom-elements` | — | 64,4 % | 64,4 % | **144 / 222 = 64,9 %** | — |
| `html/semantics/scripting-1/the-script-element` | — | 56,2 % | 75,1 % | **367 / 477 = 76,9 %** | — |
| `html/semantics`: `popovers`, `interactive-elements`, `the-button-element` | — | 50,0 % | 52,3 % | **116 / 218 = 53,2 %** | — |
| `import-maps` | — | 14,3 % | 69,4 % | **38 / 49 = 77,6 %** | — |
| `eventsource` | — | 21,2 % | 90,9 % | **61 / 66 = 92,4 %** | — |
| `xhr` | — | 35,6 % | 75,4 % | **256 / 334 = 76,6 %** | — |
| `websockets` | — | nemăsurat | — (rulatorul nu știa WebSocket) | **188 / 214 = 87,9 %** | — |
| `dom`: `ranges`, `traversal`, `collections`, `lists`, `abort` | — | 72,5 % | 69,7 % | **75 / 109 = 68,8 %** | — |
| `url` | — | 85,7 % | 85,7 % | **30 / 35 = 85,7 %** | — |
| `streams` | — | 59,8 % | 59,8 % | **52 / 87 = 59,8 %** | — |
| `FileAPI` | — | 58,0 % | 63,8 % | **48 / 69 = 69,6 %** | — |
| `encoding` | — | 16,3 % | 17,0 % | **25 / 153 = 16,3 %** | — |

**Pierderi față de începutul sesiunii:** trei teste, găsite prin comparația fișier cu fișier.
- `encoding/json-document-utf8.html`: defect al nostru (o pagină JSON se citește mereu ca UTF-8, orice ar scrie în antet). Reparat după măsurătoarea mare; rulat singur, trece acum (5 din 5).
- `dom/ranges/Range-mutations-replaceData.html` (timp depășit) și `the-script-element/moving-between-documents/after-prepare-createHTMLDocument-success-external-module.html` (un script a rulat prea devreme): rulate singure, de două ori fiecare, trec. Cauza probabilă e mașina încărcată: în timpul rulării mari s-a și construit cod. Cifrele din tabel au rămas cele din rularea mare.

**`dom/ranges` și celelalte, 72,5 → 68,8 %:** nu s-a stricat funcția, ci timpul. `Range-insertNode`, `Range-mutations-dataChange` și `Range-surroundContents` durează 12–16 s și rulate singure, iar limita e 20 s; în rularea mare, cu multe teste deodată, o depășesc. Sunt totuși numărate ca picate. De făcut: mai repede aceste pagini.

**Două cifre de citit cu grijă:** la `cookies` + `webstorage`, codul de la începutul sesiunii avea 58,0 % la prima rulare cu serverul și 61,5 % după ce am îndreptat o greșeală a rulatorului (nu a legăturii) la cookie-uri; tabelul arată a doua cifră. La `popovers` și celelalte sunt 218 fișiere, cât are copia întreagă de teste; sesiunea 12 scrisese 220, iar de unde veneau cele două în plus nu am aflat.

### De știut despre cifre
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

Lipsesc, știut: `canvas`, `WebAssembly`, `ServiceWorker`, animațiile, obiectele SVG (`SVGAElement.href` și restul), ecranul întreg (`requestFullscreen`), obiectul `navigation`, `<object>` și `<embed>` ca pagini, paginile ținute vii la Înapoi („bfcache”), politica de conținut (CSP) în afară de `sandbox` și `frame-ancestors`, codificările din Asia de Est, `byobRequest` la fluxurile de octeți. Un worker rulează pe rând cu pagina, nu în paralel cu ea.

Pragul lotului B6 (site-urile din grupul 1) nu e măsurat: cere pagina adevărată, adică legarea de `web/`.

## Biblioteci adevărate încercate (doar ca probă, nu stau în hub)
React 18, Vue 3, jQuery, Alpine, D3, AngularJS, lit-html, Preact, Bootstrap, Mithril, Knockout, lodash, moment, Handlebars, marked, DOMPurify, axios: paginile mici de probă merg. htmx se încarcă. Pe 16 dec, din nou sau în plus: React 18, Vue 3, jQuery, Alpine, D3, Dexie (peste `indexedDB`), Lit cu `importmap`, Shoelace (elemente proprii într-un formular) — toate merg. Chart.js cere `canvas`. În sesiunea 13, din nou: React 18, Vue 3, jQuery, Alpine, htmx, Lit; în plus, o probă de „intră în cont cu alt site” (fereastră deschisă de pagină, care trimite răspunsul înapoi și se închide): merge.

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
