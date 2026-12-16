# Progresul legăturii cu pagina (`cyber_pagina`, treapta N3b)

Planul și pragurile: `navigator/js/docs/PLAN-N3b.md` (aprobat de centru, C-199, nota din 15 dec 20:55). Aici stau loturile și cifrele.

## Măsura (scrisă pe 15 dec 2026, înaintea oricărei cifre)
- WPT la commit-ul `77889c948cfaee768a59a901275acebc3f0ff3fe` (același ca bara navigatorului), clonat la fiecare sesiune, în afara hub-ului.
- Se numără **fișiere** (ca în bara navigatorului), doar cele scrise cu `testharness.js`: `.html`, `.htm`, `.xhtml`, `.xht`, `.xml`, `.svg` care îl încarcă, plus `.any.js` și `.window.js` (rulate în pagină). Nu se numără: fișierele ajutătoare (`support/`, `resources/`, cele care nu încarcă `testharness.js`), testele de desen („reftest”) și testele care cer doar „să nu cadă” (`crash`) — desenul e al laboratorului, iar „nu cade” ar umfla cifra.
- Un fișier **trece** doar dacă se termină, fără eroare de rulare, și toate testele din el trec, în cel mult 20 s. Orice altceva = picat: funcție lipsă, `iframe`, ajutoare WPT care cer un server, timp depășit, cădere.
- Separat, informativ: câte teste mici din interiorul fișierelor trec, din câte au apucat să ruleze.
- Comanda, din `navigator/pagina/`: `cargo run --release --example wpt -- <copia WPT> dom/nodes`.
- Pragurile: B1 = `dom/nodes` ≥ 50 %; B2 = `dom/events` ≥ 50 %.

## Ultima măsurătoare (16 dec 2026, sesiunea 12)
Prima cifră e cea de la prima rulare a dosarului; „înainte” e sfârșitul sesiunii 11, rulat din nou azi pe aceeași copie de teste. 0 căderi ale motorului.

| Dosar WPT | Prag | Prima | Înainte | Acum | Atins? |
|---|---|---|---|---|---|
| `dom/nodes` | 50 % (B1) | 65,4 % | 80,2 % | **340 / 419 = 81,1 %** | da |
| `dom/events` | 50 % (B2) | 37,9 % | 65,9 % | **121 / 182 = 66,5 %** | da (și fără cele 9 teste de mai jos) |
| `fetch` (tot) | 30 % (B4) | 13,6 % | 15,0 % | **78 / 521 = 15,0 %** | **nemăsurat cinstit**: cere serverul WPT (mai jos) |
| `cookies` + `webstorage` | 60 % (B5) | — | 32,9 % | **47 / 143 = 32,9 %** | **nemăsurat cinstit**: `cookies` cere serverul WPT |
| `IndexedDB` | 60 % (ținta lotului) | 0,4 % | 90,8 % | **210 / 229 = 91,7 %** | da |
| `workers` | 40 % (ținta lotului) | 3,9 % | 64,5 % | 183 / 279 = 65,6 % | da |
| `webmessaging` | — | 72,1 % | 85,0 % | 119 / 140 = 85,0 % | — |
| `custom-elements` | 56 % (ținta lotului) | 27,5 % | 43,2 % | **143 / 222 = 64,4 %** | da |
| `shadow-dom` | — | 19,7 % | 45,6 % | **162 / 351 = 46,2 %** | — |
| `html/webappapis` | 63 % (ținta lotului) | 38,2 % | 56,6 % | **252 / 346 = 72,8 %** | da |
| `html/semantics/scripting-1/the-script-element` | 52 % (ținta lotului) | 38,8 % | 42,8 % | **268 / 477 = 56,2 %** | da |
| `html/semantics`: `popovers`, `interactive-elements`, `the-button-element` | 30 % (ținta lotului) | 10,5 % | 10,5 % | **110 / 220 = 50,0 %** | da |
| `html/browsers` | — | 19,9 % | 20,5 % | **199 / 784 = 25,4 %** | — |
| din el: `history` + `origin/api` | 43 % (ținta lotului) | 33,1 % | 33,1 % | **84 / 157 = 53,5 %** | da |
| `import-maps` | — | 2,0 % | 12,2 % | 7 / 49 = 14,3 % (cele mai multe cer `?pipe=sub` de la serverul WPT) | — |
| `eventsource` | — | 0 % | 21,2 % | 14 / 66 = 21,2 % (restul cer serverul WPT) | — |
| `dom`: `ranges`, `traversal`, `collections`, `lists`, `abort` | — | — | 72,5 % | 79 / 109 = 72,5 % | — |
| `url` | — | — | 85,7 % | 30 / 35 = 85,7 % | — |
| `streams` | — | 47,1 % | 59,8 % | 52 / 87 = 59,8 % | — |
| `FileAPI` | — | 47,8 % | 58,0 % | 40 / 69 = 58,0 % | — |
| `xhr` | — | 34,4 % | 35,6 % | 119 / 334 = 35,6 % | — |
| `encoding` | — | 16,3 % | 16,3 % | 25 / 153 = 16,3 % | — |

**Trei teste trec în jos față de sesiunea 11**, toate în `the-script-element`: `execution-timing/085.html` și `module/nested-imports.html` treceau doar din întâmplare, cât timp scripturile se încărcau pe rând (cer întârzierile și scripturile serverului WPT); `module/dynamic-import/microtasks/css-import-in-worker.any.js` cere ca `import()` de CSS într-un worker să fie refuzat pe loc, iar noi îl refuzăm mai târziu.

### De știut despre cifre
- **Serverul WPT.** Până la sfârșitul sesiunii 12, toate cifrele sunt fără el. Adrian a dat voie pe 16 dec (DECIZII, 07:44; nota centrului de la 07:46): doar în mediul din cloud, doar pe adresa locală. Sesiunea 12 a văzut nota la sfârșit, deci îl pornește prima dată sesiunea următoare. Fără el, rulatorul dă doar fișiere de pe disc, plus înlocuirile din fișierele `.sub.`; tot ce cere un script de server primește 404 și se numără ca picat. Pragurile B4 și B5 rămân **nemăsurate cinstit**, nu atinse.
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
| 2026-12-15 | B4 | `fetch`, `XMLHttpRequest`, `URL`, `Headers`, `FormData`, `Blob`, CORS, fluxuri, `WebSocket` | cod scris; pragul nemăsurat (server) |
| 2026-12-15 | B5 | cookie-uri (RFC 6265bis), `localStorage`, `sessionStorage`, istoricul, `location` | cod scris; pragul nemăsurat (server) |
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

Lipsesc, știut: `canvas`, `WebAssembly`, `ServiceWorker`, animațiile, obiectele SVG (`SVGAElement.href` și restul), ecranul întreg (`requestFullscreen`), obiectul `navigation`, codificările din Asia de Est, `byobRequest` la fluxurile de octeți. O fereastră deschisă cu `window.open` nu poate vorbi cu cea care a deschis-o (de aici multe teste picate din `html/browsers`). Un worker rulează pe rând cu pagina, nu în paralel cu ea.

Pragul lotului B6 (site-urile din grupul 1) nu e măsurat: cere pagina adevărată, adică legarea de `web/`.

## Biblioteci adevărate încercate (doar ca probă, nu stau în hub)
React 18, Vue 3, jQuery, Alpine, D3, AngularJS, lit-html, Preact, Bootstrap, Mithril, Knockout, lodash, moment, Handlebars, marked, DOMPurify, axios: paginile mici de probă merg. htmx se încarcă. Pe 16 dec, din nou sau în plus: React 18, Vue 3, jQuery, Alpine, D3, Dexie (peste `indexedDB`), Lit cu `importmap`, Shoelace (elemente proprii într-un formular) — toate merg. Chart.js cere `canvas`.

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
