# `cyber_pagina` — pagina văzută din JavaScript

Pentru cine leagă crate-ul de `web/` (laboratorul, sesiunea OS). `no_std` + `alloc`, fără dependențe externe; folosește `cyber_js` din `../js`.

## Ce ai de făcut
1. Pui în practică trăsătura `Pagina` (`src/tree.rs`) peste arborele tău. Ce are un corp implicit poate aștepta.
2. Faci pagina: `Page::with_prelude(pagina, limite, &mut memorie)` — aceeași `memorie` (`Option<Prelude>`) pentru toate paginile, ca următoarele să pornească repede. Apoi `page.load()`.
3. În bucla ta: `next_timer()` spune peste câte milisecunde e de lucru, `run_timer()` face o sarcină.
4. Dai mai departe ce se întâmplă:

| Ce | Funcția din `Page` |
|---|---|
| mouse, degete, rotiță, taste | `mouse`, `touch`, `wheel`, `key` |
| omul a derulat pagina sau o casetă | `scrolled` |
| fereastra are altă mărime | `resized` |
| a venit răspunsul unei cereri | `response` (tot o dată) sau `response_start`, `response_data`, `response_end` (pe bucăți) |
| a venit o imagine sau o foaie de stil | `resource_loaded` |
| a venit un script, un cadru sau un modul cerut prin `load_later` (`None` = nu s-a putut) | `loaded` |
| ceva pe un WebSocket | `socket` |
| Înapoi / Înainte | `go` (`false` = încarcă tu pagina) |
| omul pleacă din pagină | `may_leave`, apoi `leave` |
| o foaie de stil cere o poză, un font sau altă foaie (`url(…)`, `@import`) | `may_load` **înainte** de cerere; `false` = nu o aduci |
| calculatorul are nevoie de memorie | `free_unused` |

Model de urmat: `src/arbore.rs` (arborele de probă) și `examples/pagina.rs`.

## De știut
- **`parser_inserted`** trebuie să dea toate nodurile puse de analizor de la ultima întrebare. Fără ele, cadrele, elementele proprii și `MutationObserver` nu merg.
- **`parser_resume`** se oprește la fiecare `</script>`; legătura rulează scriptul și cheamă din nou.
- **`load_later`** (nou, 16 dec): legătura cere un fișier și merge mai departe; când îl ai, chemi `page.loaded(id, fișier)`. Așa pagina nu mai stă după scripturi. Cu corpul implicit (`false`), fișierul se cere prin `load`, care așteaptă. Ordinea scripturilor (`defer`, `async`, module) o ține legătura.
- **`script_line`** (nou): rândul din HTML la care începe scriptul de acum; îl folosesc mesajele de eroare. Fără el, rândurile din scripturile scrise în pagină se numără de la începutul lor.
- **`set_top_layer`** (nou): elementele care stau peste toată pagina, ultimul deasupra: meniurile `popover` și dialogurile. Semnele `popover-open` și `modal` vin prin `set_marks`. Foaia ta de stil de bază trebuie să ascundă `[popover]` fără semnul `popover-open` (afară de un `dialog` cu `open`) și `dialog` fără `open`; cele cu `modal` au și `::backdrop`. Clicurile le hotărăște tot `hit_test`.
- **`shadowrootcustomelementregistry`** și **`customelementregistry`**: analizorul le lasă ca atribute obișnuite; legătura le înțelege singură. În `parser_inserted` trebuie date toate nodurile, ca până acum.
- **`parser_write`** (nou, 16 dec): `document.write` în timpul citirii paginii. Pune textul la locul de inserare și citește cât face bucăți întregi; o jumătate de etichetă așteaptă restul. Cu corpul implicit (`None`), textul e citit separat, ca o bucată de HTML: merge pentru cazurile simple, nu și pentru scripturi sau etichete tăiate. Model: `write` și `whole` din `src/html.rs`.
- **`open_document(doc, "")`** se cheamă acum și pentru `document.open()`; urmează `parser_write`, iar la `document.close()` vine `parser_resume`.
- **`<template shadowrootmode>`**: analizorul îl lasă șablon obișnuit, cu copiii în `template_content`, și îl dă în `parser_inserted`; legătura îl face arbore din umbră.
- **`request`** trimite exact ce primește, fără să urmeze redirecționările: regulile (același site, CORS, redirecționări) sunt ale legăturii. La `load` (scripturi, cadre) le urmezi tu.
- **`cookies`** din `Request` spune dacă cererea trimite și păstrează cookie-uri; borcanul gata scris e `cookies::Jar`.
- **`set_field`** spune ce arată acum un câmp (textul, bifa, opțiunea aleasă), când un script sau omul l-a schimbat; de atunci nu mai contează atributele. **`focused`** spune cine primește tastele.
- **`set_marks`** dă stilurilor ce știe numai legătura despre elementele proprii: `:defined` (multe site-uri își ascund elementele până atunci), `:disabled`, `:invalid`, `:state(x)`.
- **`forget`**: nodul, cu tot ce e sub el, nu va mai fi folosit; locul lui se poate da altui nod. Fără el, paginile lungi cresc mereu.
- **`database`, `set_database`, `drop_database`** țin `indexedDB` pe disc, pe site-uri. Fără ele, bazele țin cât pagina.
- **`load`** aduce și scripturile workerilor; tipul (`text/javascript`) trebuie să fie cel trimis de server, altfel workerul nu pornește.
- **`random_u64`** trebuie să vină dintr-o sursă bună pentru secrete. Valoarea implicită e fixă, doar pentru probe.
- **`hit_test`** hotărăște ce element primește clicul; arborele de probă dă un răspuns simplificat, deci nu îl copia.
- **Adresele `blob:` și `data:`** din imagini, stiluri și descărcări: `page.local(url)` dă conținutul.
- **`requests_all`** (nou, sesiunea 13; cel mai important): dacă dă `true`, **tot** ce cere pagina prin `http` vine prin `request`: scripturi, module, cadre, workeri, imagini, foi de stil. Legătura ține regulile (redirecționări, CORS, `Referer`, `Sec-Fetch-*`, `SameSite`, tipuri, conținut amestecat), iar tu faci doar schimbul HTTP. Imaginile ajung la tine prin `show_image` (răspunzi cu mărimea lor), foile prin `set_style_sheet`; evenimentul `load` al paginii le așteaptă. Cu `false` (implicit) merge ca înainte. Recomandat: `true`.
- **`Request.from`**: ce cookie-uri pot pleca (`SameSite`); se dă mai departe la `cookies::Jar::get` și `set`. **`Request.cache`** și **`partition`**: pentru memoria de pagini, `cache::Cache` (gata scrisă, RFC 9111): `look` înainte de cerere, `came` după răspuns. Model complet: `examples/wpt.rs`.
- **`open_tab`, `tab_shows`, `close_tab`** (nou): o fereastră deschisă de un script (autentificarea cu Google sau Facebook, de exemplu) e o filă care arată alt document al **aceleiași** `Page`. Dacă închide omul fila: `Page::tab_closed`. Cu corpul implicit, adresa vine prin `navigate`, ca înainte, dar cele două pagini nu își pot vorbi.
- **`forbid_style`** (nou, sesiunea 14): politica paginii (CSP) nu lasă stilul scris într-un element să conteze: pentru un `<style>`, foaia lui; pentru orice alt element, atributul `style`. `true` = nu îl aplici, `false` = îl aplici din nou. Fără ea, paginile cu politică arată stiluri pe care site-ul le-a interzis.
- **`may_load`** (nou): `page.may_load(element, "image" | "font" | "style", adresa)`, pentru ce aduci tu singur din foile de stil. Restul cererilor trec oricum prin regulile legăturii.
- **Antetele paginii** dau și politica de conținut: fără `page_headers`, `Content-Security-Policy` și `Reporting-Endpoints` din antet nu se aplică (cele din `<meta>` da).
- **`<object>` și `<embed>`** (nou, doar cu `requests_all`): pozele vin prin `show_image`, paginile se deschid ca un cadru (`open_document`); cât nu arată nimic, `<object>` își arată copiii.
- **`parser_inserted`** trebuie să dea și `<meta>`, `<style>`, `<base>` și elementele cu `style` sau `nonce`, adică tot, ca până acum.
- **Scripturile așteaptă foile de stil** scrise în pagină înaintea lor (doar cu `requests_all`).
- **`page_headers`**, **`referrer`**: antetele cu care a venit pagina și de unde a venit omul.
- **`cookies_from`, `set_cookie_from`, `socket_open_from`** (nou): la fel ca cele vechi, plus ce cookie-uri se văd dintr-un cadru al altui site.
- **`Navigation.referrer`** și **`from`** (nou): pentru prima cerere a paginii următoare.
- **`history_changed`** vine acum și când un cadru din pagină merge mai departe: butonul Înapoi trebuie să cheme întâi `Page::go`.
- Limitele (pași pe sarcină, memorie) sunt cele din `cyber_js::Limits`; o pagină care le depășește primește o eroare, nu oprește motorul.

## Construire și teste
`cargo test` · `cargo build --release --lib --target x86_64-unknown-none` · `cargo run --release --example pagina -- pagina.html` · măsurătoarea WPT: `PROGRES.md`.
