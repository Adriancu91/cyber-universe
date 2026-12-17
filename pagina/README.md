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
| a mai venit o bucată din pagină (ai dat-o analizorului tău) | `more` |
| omul pleacă, dar vrei să ții pagina vie pentru Înapoi | `freeze` în loc de `leave` (`false` = nu se poate, cheamă `leave`); la întoarcere, `thaw` |
| desenezi un cadru nou | întâi `may_paint` (`false` = pagina își așteaptă stilurile; mai întreabă la cadrul următor), apoi `painted`; `canvases_changed` și `canvas` dau ce s-a desenat pe `<canvas>` |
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

- **Pagina pe bucăți** (nou, sesiunea 15): analizorul tău poate primi doar începutul textului. Când a citit tot ce are, `parser_resume` dă `ParserStop::More` (variantă nouă, de tratat); când mai vine ceva, îi dai bucata și chemi `page.more()`. Omul vede pagina pe măsură ce vine. Pentru cadre face legătura totul, prin `open_part` și `parser_feed`; cu corpurile implicite, textul se adună și se dă întreg, ca înainte.
- **`parser_rest`** (nou): textul pe care analizorul îl are și nu l-a citit încă. Cât pagina așteaptă un script, legătura caută în el scripturile, stilurile și pozele de mai jos și le cere din timp: pagina se încarcă mai repede. Fără ea (`None`), se cer pe rând.
- **`encoding`** (nou): în ce codificare a venit pagina. `encoding::find` o spune din primii 1 024 de octeți, iar `encoding::decode_part` citește și pe bucăți; toate codificările standardului, și cele din Asia de Est. Atenție: o pagină HTML care nu își spune codificarea e windows-1252, chiar dacă arată a UTF-8 (așa cere standardul).
- **`navigation_began`** (nou): când a pornit drumul spre pagină (clicul, adresa scrisă); de acolo numără `performance`. Fără ea, de la construirea paginii.
- **`freeze` / `thaw`** (nou): `Page`-ul ținut viu nu mai are ceasuri (`next_timer` dă `None`); răspunsurile din rețea i le poți da, le ține pentru când se întoarce. Câte pagini ții și cât timp hotărăști tu.
- **`show_image`** vine acum și pentru posterul unui `<video>`, pentru `<input type=image>` și pentru `<image>` din SVG.
- **`field_text`** (nou, nu e grabă): ce ai primit ultima dată prin `set_field`; îl folosește doar `:dir()` la câmpurile cu `dir=auto`.
- **`computed_style`** contează acum și pentru `innerText` (`display`, `visibility`, `white-space`, `text-transform`, `float`, `position`): fără răspuns, legătura merge după numele elementului.

- **`<canvas>`** (nou, sesiunea 16): desenul îl facem noi, în memorie (`src/desen.rs`). Când desenezi pagina, `page.canvases_changed()` spune care `<canvas>` s-au schimbat, iar `page.canvas(nod)` dă lățimea, înălțimea și punctele (roșu, verde, albastru, transparență; culorile sunt deja înmulțite cu transparența). Mărimea lui obișnuită în pagină e cea din atributele `width` și `height` (300 × 150 dacă lipsesc).
- **`picture_of`, `decode_picture`** (nou): punctele unei poze arătate de un element, respectiv ale unui fișier. Fără ele, `drawImage` cu poze nu desenează nimic (din alt `<canvas>` merge).
- **`text_shape`** (nou): scrisul de pe `<canvas>`: cât de lat e un rând și conturul literelor, în fontul CSS primit. Fără el, lățimea e ghicită și literele nu se văd.
- **`loads_fonts`, `add_font`, `drop_font`, `local_font`** (nou): fonturile. Dacă aduci singur fonturile din `@font-face`, lasă `loads_fonts` pe `true`; cu `false`, le aducem noi pe toate și ți le dăm prin `add_font`. Fonturile cerute de scripturi (`new FontFace`, `document.fonts.load`) vin oricum prin `add_font`.
- **`set_animated_style`** (nou): stilul pe care animațiile din scripturi (`element.animate()`) îl dau unui element în clipa asta; "" = nu mai e niciunul. E mai tare decât foile de stil și decât atributul `style`, dar nu decât `!important`. `computed_style` răspunde fără el. Animațiile și tranzițiile scrise în CSS rămân ale tale.
- **`may_paint`** (nou): nu desena pagina cât dă `false`: ar clipi fără stiluri. Nu ține mai mult de zece secunde. `painted` dă `performance` cele două momente pe care le citesc multe site-uri.

- **Desenele SVG din scripturi** (nou, sesiunea 17): legătura socotește singură lungimi, trasee, matrice, dreptunghiul unei forme și măsurile textului. De la tine folosește `computed_style` pentru proprietățile SVG (`fill`, `stroke-width`, `d`, `x`, `r`, `font-size`, `display`…) și `rects` pentru locul în pagină al desenului de sus. Analizorul tău trebuie să refacă literele mari ale numelor (`viewBox`, `preserveAspectRatio`, `linearGradient`), ca în standard; lista e în `src/html.rs` (`SVG_ATTRS`).
- **`set_animated_attribute(element, nume, valoare)`** (nou): valoarea pe care o animație scrisă în SVG (`<animate>`, `<set>`, `<animateTransform>`) o dă unui atribut în clipa asta; `None` = nu mai e niciuna, contează iar atributul. Desenezi cu ea, dar atributul rămâne neschimbat. `<animateMotion>` vine ca `transform`, înaintea celui al elementului. Fără ea, semnele „se încarcă” făcute din SVG stau pe loc. Pentru proprietățile CSS animate așa vine tot `set_animated_style`.
- **`fetchLater`** (nou): cererile ținute pentru la plecare pornesc din `leave` sau `freeze`, prin `request`; nu opri rețeaua înainte să se termine apelul.
- **`WebAssembly`** (nou): îl are motorul, fără nimic de scris la tine. De știut: memoria unui joc e o singură bucată care crește (la creștere se copiază), cel mult jumătate din `Limits::max_memory_bytes`; instrucțiunile lui se scad din `max_steps`, o ramură din patru. `compileStreaming` cere tipul `application/wasm` în antet. Politica paginii se aplică (`'wasm-unsafe-eval'`).

- **WebGL** (nou, sesiunea 18): desenul 3D pe `<canvas>` îl facem noi, cu procesorul. La tine nu se schimbă nimic: aceleași `page.canvases_changed()` și `page.canvas(nod)` ca la desenul 2D. O scenă mică (320 × 240, cu umbre) cere ~50 ms pe mașina din cloud, una de 800 × 600 cu 300 de obiecte ~140 ms: jocurile grele vor merge greu fără placa video.
- **Sunetul făcut de scripturi** (nou, Web Audio): calculul e al nostru. **`play_sound(context, rata, canale)`** îți dă mostre între −1 și 1, cu ~50 ms înainte de a fi auzite, bucată după bucată; **`stop_sound(context)`** = uită ce n-ai redat. **`sound_rate`** = câte mostre pe secundă ia placa de sunet (implicit 48 000). **`may_sound`** = are voie pagina să se audă înainte de primul clic (implicit da; ca la celelalte navigatoare ar fi nu). **`decode_sound(fișier)`** = mostrele unui MP3, AAC, Ogg…; WAV citim noi.
- **`<audio>` și `<video>`** (nou): regulile (timpul, evenimentele, `play()`, subtitrările) sunt ale noastre, doar cu `requests_all`; imaginea și sunetul sunt ale tale. **`can_play(tip)`**: 0 = nu, 1 = poate, 2 = sigur. Răspunsul implicit e 0: spune altceva **doar** pentru ce poți reda cu adevărat, altfel paginile pornesc filme care nu se văd. `media::known` știe tipurile obișnuite. **`open_media(element, adresă, fișier)`**: lungimea și mărimea (`media::read` le citește din MP4, WebM, Ogg, MP3, AAC, FLAC, WAV); `None` = nu îl poți reda. **`media_state(element, stare)`** vine la fiecare pornire, oprire, mutare sau schimbare de volum; între ele, filmul merge singur de la `at`, cu viteza `rate`.
- **Filme aduse pe bucăți** (nou, Media Source Extensions; YouTube, Twitch și cele mai multe site-uri de filme): **`feed_media(cititor, octeți, decalaj)`** îți dă fiecare bucată, **`unfeed_media(cititor, de la, până la)`** spune ce s-a șters, **`media_feeds(element, cititori)`** leagă bucățile de element. Cer tot `can_play`.
- **Subtitrările** se citesc și se țin la timp; de desenat peste film încă nu le dăm: `track.activeCues` le au doar scripturile.
- **Coordonatele, schimbate pe 17 dec (sesiunea 19; de citit întâi):** `mouse`, `touch` și `wheel` primesc `x, y` în fereastra **paginii întregi**, nu a cadrului; legătura scade singură locul cadrului. Dă-le pe cele adevărate: de ele țin acum selecția textului, trasul, lista din care se alege un rând.
- **`mouse`**: două feluri noi. **„stay”**: mouse-ul stă, dar sub el s-a schimbat pagina (după o derulare sau o așezare nouă). **„leave”**: a ieșit din fereastră. **`touch`** are și **„scroll”**: degetul derulează pagina, de acum ea nu mai primește mișcarea.
- **Ecranul întreg** (nou): `can_fullscreen`, `set_fullscreen(element, escape)`; semnul `fullscreen` vine prin `set_marks`, iar foaia ta de stil trebuie să aibă regulile standardului pentru `:fullscreen` (peste tot, fără margini). Când omul iese singur, chemi `page.leave_fullscreen()`. Escape îl tratează legătura, dacă îi dai tasta.
- **Mouse-ul prins** (nou, jocuri): `catch_mouse(da, brut)` ascunde și ține mouse-ul; cât e prins, dai mișcarea cu `page.mouse_by(dx, dy)`; dacă sistemul îl ia înapoi, `page.mouse_lost()`.
- **`permission(site, nume)`** (nou): ce a hotărât omul: 0 = nu, 1 = să fie întrebat, 2 = da. După o schimbare, `page.permissions_changed()`.
- **`clipboard` / `set_clipboard`** (nou): ce e copiat în tot sistemul, ca perechi (tip, octeți). Fără ele, paginile împart între ele ultimul lucru copiat. Ctrl+C / X / V / A le face legătura din `key`; nu le trata și tu. O pagină citește singură clipboardul doar cu permisiunea `clipboard-read`.
- **Scrisul în pagină** (nou): în `contenteditable` tastele, Enter, ștergerea, lipirea și comenzile (`execCommand`) le face legătura; tu desenezi cursorul și selecția. Locul lor: `getSelection()` din scripturi.
- **Selecția și trasul cu mouse-ul** (nou) le face legătura din `mouse`. Le trebuie **`text_rects(text, de la, până la)`**: dreptunghiurile unei bucăți de text, în fereastra documentului ei. Fără el, textul nu se poate selecta cu mouse-ul.
- **`hit_test_in(document, x, y)`**, **`scroll_size(element)`**, **`frame_shows(cadru, document)`** (nou): ce e sub un punct al unui cadru, cât are de derulat o casetă, ce document arată un cadru. `scroll` și `set_scroll` cu nodul unui document de cadru = pagina acelui cadru.
- **`computed_style`** trebuie să dea, pentru margini și spații (`border-…-width`, `padding-…`), valoarea folosită, în `px`. La o adresă cu `#loc`, pagina o derulează legătura: nu o derula și tu.
- **Câmpurile** (nou): `set_field` dă textul curățat după tipul câmpului (o dată greșită devine gol); semnele `valid`, `invalid`, `in-range`, `out-of-range`, `user-valid`, `user-invalid` vin prin `set_marks` de la sfârșitul citirii paginii. Cursorul, calendarul și tabla de culori le desenezi tu.
- **`focused`** vine și cu `None` chiar înainte de `blur`; `:focus-visible` e acum altceva decât `:focus` (chenarul se arată doar la tastatură și în câmpurile de scris).

- **`random_u64`, de acum obligatoriu bun pentru secrete** (sesiunea 20; de citit întâi): din el se fac cheile de criptare ale paginilor (`crypto.subtle`: AES, RSA, curbe). Valoarea implicită e fixă, doar pentru probe: cu ea, orice cheie poate fi ghicită. Dă-i aceeași sursă ca la TLS.
- **Criptarea din pagini** (nou): calculul e al nostru (`src/cripto/`), scris ca timpul să nu țină de cheie; nimic de făcut la tine. Cheile păstrate de site în `indexedDB` ajung pe disc prin `set_database`, ca restul bazei: cât timp discul nu e criptat, nici ele nu sunt.
- **Trusted Types** (nou): se aplică singur, din politica paginii (antetele prin `page_headers`).
- **`navigation`** (nou): Înapoi / Înainte trec întâi pe la pagină (poate opri doar ce a cerut chiar ea). Când pagina e oprită din încărcare de om, cheamă ca până acum; nimic nou de scris. La Înapoi în aceeași pagină, legătura derulează singură la locul vechi (`set_scroll`): nu o derula și tu.
- **Escape** (nou): închide și ferestrele desenate de pagină (`CloseWatcher`), după aceleași reguli ca dialogurile; dă-i tasta prin `key`.
- **`notify(site, titlu, text, poză, etichetă)`** (nou): o notificare pe ecran; vine doar dacă `permission(site, "notifications")` dă 2. `false` = nu o poți arăta.
- **`place(precis)`** (nou): unde e omul, doar cu voia lui (`"geolocation"`). `Later` = încă nu știi; când afli sau când se mută, `page.place_changed()`.
- **`keep_awake(da)`** (nou): ecranul să nu se stingă (filme, rețete, prezentări).
- **`share(titlu, text, adresă, câte fișiere)`** (nou): pagina dă ceva altui program; `false` = omul a renunțat.
- **`set_highlights(document, bucăți)`** (nou): bucăți de text colorate după nume, cu `::highlight(nume)` din foaia de stil; vin toate, de fiecare dată când se schimbă ceva, înainte de cadrul următor. Cele cu prioritate mai mare stau deasupra.
- **HTML curățat și HTML pe bucăți** (nou, sesiunea 21): `setHTML`, `Sanitizer`, `parseHTML`, `appendHTML`, `beforeHTML`, `streamHTML` și celelalte sunt citite de analizorul nostru (`src/html.rs`, `src/curat.rs`), peste trăsătura ta; nimic de scris la tine. Elementele scoase nu ajung niciodată în pagină, nici măcar pentru o clipă. Nodurile puse așa în pagină nu vin prin `parser_inserted`: legătura le știe deja.
- **Analizorul de HTML** (nou, sesiunea 21): `html::Parser` urmează acum tot standardul și merge peste orice `Pagina`; îl poți folosi și tu. Implementarea lui `parse_fragment` e în `src/arbore.rs` (`html::fragment`). De știut dacă îl păstrezi pe al tău: `<?nume date?>` face acum o instrucțiune (`NewNode::Pi`), nu un comentariu, iar `parse_document` citește fără scripturi (ce e în `<noscript>` contează).
- **`caches`** (nou, sesiunea 21): fișierele păstrate de site merg pe disc prin `set_database`, cu nume care încep cu `c/`; nimic nou de scris. Numără-le la spațiul site-ului și șterge-le odată cu datele lui.
- **`service_workers()`** (sesiunea 21; implicit `false`): lasă site-urile să aibă un program al lor care răspunde în locul rețelei (`navigator.serviceWorker`). Lucrătorii se păstrează tot prin `set_database`, cu nume care încep cu `w/`. Merge pentru tot ce cere pagina: cadre, poze, scripturi, `fetch`, workeri. Notificările trimise de server (push) și lucrul în fundal, cu pagina închisă, lipsesc. **Poate fi `true` de acum**, dacă faci și punctul următor.
- **Pagina principală adusă de programul site-ului** (nou, sesiunea 22; așa pornește un site fără internet). Înainte să aduci o adresă: `Page::has_service(&mut pagina, adresa)` — răspunde pe loc, din ce e păstrat. Dacă e `false`, totul merge ca până acum. Dacă e `true`: faci `Page`-ul peste un arbore gol care are deja adresa aceea, chemi `open_through(&navigare, reîncărcare)` (navigarea e chiar cea primită prin `navigate`; la o adresă scrisă de om ajung `url` și `method`) și lași bucla obișnuită să meargă (`run_timer`, `request`, `response`) până când `opened()` spune ceva: **`Page`** = pagina e aici: pui antetele, codificarea și tipul ei, dai textul analizorului în același arbore, apoi `arrived()` și `load()`; **`Network`** = lucrătorul nu are nimic de spus: o aduci din rețea ca de obicei, apoi tot `arrived()` și `load()`; **`Redirect`** = o iei de la capăt cu adresa dată; **`Failed`** = nu se poate arăta. Adresa paginii rămâne cea cerută. Model întreg: proba `a_site_that_starts_without_the_network` din `tests/pagina.rs`.
- **Fișiere verificate** (nou, sesiunea 22): suma de control (`integrity`) contează acum și la foile de stil, nu doar la scripturi; merg și `Integrity-Policy`, `Unencoded-Digest` și fișierele semnate. Toate numai pentru ce trece prin `request` (`requests_all`) și numai dacă `page_headers` dă antetele paginii.

- **`visible(filă, da)`** (nou, sesiunea 22; **de chemat neapărat**): spune-i paginii când omul nu o mai vede (altă filă în față, fereastra mică sau acoperită) și când o vede din nou. `0` = pagina însăși, altfel numărul filei deschise de ea. Fără el, filmele și animațiile merg și în spate și consumă degeaba.
- **`clear_site(adresă, cookie-uri, memorie)`** (nou, sesiunea 22; **de scris neapărat**): site-ul cere să nu mai rămână nimic din el, de obicei când omul iese din cont. Două rânduri: `cookies::Jar::clear_site(adresă)` și, dacă al treilea e dat, `cache::Cache::clear_site(adresă, acel text)`. Stocarea, bazele și fișierele le șterge legătura singură, prin funcțiile de până acum (`set_storage` cu `None, None`, `drop_database`).
- **Cine are tastele** (schimbat, sesiunea 22): focusul trece acum prin cadre și prin ferestrele deschise de pagină; `focused` vine ca până acum, pentru elementul care primește tastele, oriunde ar fi. Tasta Tab intră în cadre și iese din ele singură. `inert` e ținut de legătură (focus, clicuri, scris); tu doar nu arăta nimic diferit.
- **Textul selectat** (schimbat, sesiunea 22): `getSelection().toString()` dă textul cum se vede (fără rândurile ascunse, fără spații în plus); îi trebuie `computed_style` pentru `display`, `white-space` și `user-select`. `window.find` caută în pagină.
- **`painted(conținut)`** (schimbat, sesiunea 22): cheamă-l după **fiecare** cadru desenat, nu doar după primul. Legătura se uită ea ce e pe ecran (din `rects`, `text_rects`, `computed_style`, `viewport`) și spune site-urilor când s-a văzut prima literă și cel mai mare lucru din pagină; costă puțin și se oprește singură la prima apăsare a omului sau după un sfert de secundă de lucru cu totul.
- **Timpul de răspuns** (nou, sesiunea 22): cât a durat de la apăsare până la cadrul următor se socotește de când chemi `mouse`, `touch`, `key`: cheamă-le imediat ce vine apăsarea.
- **Clicul făcut cu tastatura** (reparat, sesiunea 22): Enter sau spațiu pe un buton dă acum un clic „al omului” (`isTrusted`), ca în celelalte navigatoare; înainte, unele site-uri îl puteau refuza.
- **`pseudo_style(element, '::before', proprietate)`** (nou, sesiunea 23): stilul calculat al lui `::before`, `::after`, `::marker`…; `None` = elementul nu îl are. Până acum `getComputedStyle(el, '::before')` dădea, greșit, stilul elementului. Multe site-uri își citesc de acolo pragurile ecranului.
- **`image_density(element, număr)`** (nou, sesiunea 23; **de scris**): poza aleasă din `srcset` e făcută pentru ecrane mai dese; fără mărime proprie se arată de atâtea ori mai mică. Vine mereu chiar înainte de `show_image`. Fără el, astfel de poze apar de două ori mai mari.
- **Pozele leneșe** (nou, sesiunea 23): `loading="lazy"` e ținut de legătură, când tu ai `requests_all`: poza se cere abia când ajunge la cel mult 1 250 px de ce se vede. Îi trebuie `rects` pentru poze încă neaduse (și goale au un loc în pagină) și `scrolled` la derulare.
- **`br`** (nou, sesiunea 23): `brotli::Unbrotli` desface pe bucăți răspunsurile cu `Content-Encoding: br` (`add` → octeții ieșiți și dacă datele sunt bune; `more` = mai cheamă-l cu nimic; `ended` = s-a terminat întreg). Abia după ce îl folosești poți cere `Accept-Encoding: gzip, deflate, br`, și numai pe `https`.
- **Stilurile scrise de scripturi** (schimbat, sesiunea 23): atributul `style` vine acum scris ca în celelalte navigatoare: prescurtările desfăcute și strânse la loc (`margin: 1px 2px`), culorile ca `rgb(…)`, `webkitTransform` ca `transform`; valorile greșite nu mai ajung la tine. Textul unei foi schimbate (`set_style_sheet`) păstrează exact cum a fost scris orice regulă neatinsă.
- **O proprietate nouă în motorul tău de stiluri** trebuie să fie și în lista din `src/js/29-css.js` (`GRAMMAR`), altfel scripturile nu o pot scrie, iar `CSS.supports` spune „nu”.

## Construire și teste
`cargo test` · `cargo build --release --lib --target x86_64-unknown-none` · `cargo run --release --example pagina -- pagina.html` · analizorul de HTML față de html5lib: `cargo run --release --example html5lib -- <copia WPT>/html/syntax/parsing/resources` · măsurătoarea WPT: `PROGRES.md`.
