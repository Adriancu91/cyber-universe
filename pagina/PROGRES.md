# Progresul legăturii cu pagina (`cyber_pagina`, treapta N3b)

Planul și pragurile: `navigator/js/docs/PLAN-N3b.md` (aprobat de centru, C-199, nota din 15 dec 20:55). Aici stau loturile și cifrele.

## Măsura (scrisă pe 15 dec 2026, înaintea oricărei cifre)
- WPT la commit-ul `77889c948cfaee768a59a901275acebc3f0ff3fe` (același ca bara navigatorului), clonat la fiecare sesiune, în afara hub-ului.
- Se numără **fișiere** (ca în bara navigatorului), doar cele scrise cu `testharness.js`: `.html`, `.htm`, `.xhtml`, `.xht`, `.xml`, `.svg` care îl încarcă, plus `.any.js` și `.window.js` (rulate în pagină). Nu se numără: fișierele ajutătoare (`support/`, `resources/`, cele care nu încarcă `testharness.js`), testele de desen („reftest”) și testele care cer doar „să nu cadă” (`crash`) — desenul e al laboratorului, iar „nu cade” ar umfla cifra.
- Un fișier **trece** doar dacă se termină, fără eroare de rulare, și toate testele din el trec, în cel mult 20 s. Orice altceva = picat: funcție lipsă, `iframe`, ajutoare WPT care cer un server, timp depășit, cădere.
- Separat, informativ: câte teste mici din interiorul fișierelor trec, din câte au apucat să ruleze.
- Comanda, din `navigator/pagina/`: `cargo run --release --example wpt -- <copia WPT> dom/nodes`.
- Pragurile: B1 = `dom/nodes` ≥ 50 %; B2 = `dom/events` ≥ 50 %.

## Ultima măsurătoare (15 dec 2026, commit `121e377b`)
Prima cifră e cea de la prima rulare a dosarului; ultima e cea de la sfârșitul sesiunii 9. 0 căderi ale motorului.

| Dosar WPT | Prag | Prima | Ultima | Atins? |
|---|---|---|---|---|
| `dom/nodes` | 50 % (B1) | 274 / 419 = 65,4 % | **332 / 419 = 79,2 %** | da |
| `dom/events` | 50 % (B2) | 69 / 182 = 37,9 % | **120 / 182 = 65,9 %** | da (și fără cele 9 teste de mai jos) |
| `fetch` (tot) | 30 % (B4) | 71 / 521 = 13,6 % | **77 / 521 = 14,8 %** | **nu**: cele mai multe cer serverul WPT (mai jos) |
| `fetch/api` (partea fără politici de server) | — | 59 / 190 = 31,1 % | 66 / 190 = 34,7 % | — |
| `cookies` + `webstorage` | 60 % (B5) | — | **47 / 143 = 32,9 %** (`webstorage` 43 / 54 = 79,6 %, `cookies` 4 / 89) | **nu**: `cookies` cere serverul WPT |
| restul lui `dom` (`ranges`, `traversal`, `collections`, `lists`, `abort`) | — | — | 78–79 / 109 (un test stă la limita de 20 s) | — |
| `url` | — | — | 30 / 35 = 85,7 % | — |
| `streams` | — | 41 / 87 = 47,1 % | 52 / 87 = 59,8 % | — |
| `FileAPI` | — | 33 / 69 = 47,8 % | 38 / 69 = 55,1 % | — |
| `xhr` | — | 115 / 334 | 115 / 334 = 34,4 % | — |

### De știut despre cifre
- **Fără serverul WPT.** Multe teste din `fetch`, `cookies` și `xhr` cer un server care răspunde după scripturi Python. Pornirea serverului oficial (`wptserve`) a fost oprită de paza sesiunii. Rulatorul dă doar fișiere de pe disc, plus înlocuirile din fișierele `.sub.`; tot ce cere un script de server primește 404 și se numără ca picat. Nu am scris un server înlocuitor. Pragurile B4 și B5 rămân deci **nemăsurate cinstit**, nu atinse.
- **Fără așezare în pagină.** Arborele de probă nu știe unde stau elementele. Ca testele cu mouse-ul să poată rula, el răspunde că orice element din pagină umple ecranul. 9 teste din `dom/events` trec numai datorită acestei simplificări (măsurat când cifra fără ele era 107 / 182).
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

Lipsesc, știut: `Worker`, `indexedDB`, `canvas`, `WebAssembly`, `EventSource`, animațiile, `popover`, codificările din Asia de Est, răspunsurile primite pe bucăți (azi vin întregi), `byobRequest` la fluxurile de octeți.

## Biblioteci adevărate încercate (doar ca probă, nu stau în hub)
React 18, Vue 3, jQuery, Alpine, D3, AngularJS, lit-html, Preact, Bootstrap, Mithril, Knockout, lodash, moment, Handlebars, marked, DOMPurify, axios: paginile mici de probă merg. htmx se încarcă. Chart.js cere `canvas`.

## Viteza
Prima pagină: ~80 ms pentru pornirea legăturii; următoarele, ~17 ms (`Page::with_prelude`; măsurat înainte de ultimele adăugiri).
Probă mică, pe mașina din cloud: 100 000 `getAttribute` 630 → 105 ms; 20 000 de elemente create și puse în pagină 842 → 471 ms; 20 000 de evenimente trimise 1 730 → 1 210 ms.
