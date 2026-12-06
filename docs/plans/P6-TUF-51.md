# P6-TUF-51 — Navigator simplu în fereastră, de la zero (coada #49, O4 a) — PLAN

## Scop
Adrian deschide pagini simple (documentație, știri text, Wikipedia, forumuri statice) într-o fereastră: citește,
dă clic pe legături, vede imaginile, descarcă fișiere. Fără JavaScript.

## Ce există deja (refolosit, nu rescris)
- `user/src/html.rs` (990 de rânduri): HTML → text cu titluri, paragrafe, liste, tabele, legături numerotate,
  formulare, CSS de bază pentru ce e ascuns; tolerant la HTML stricat.
- `user/src/http_client.rs` + `user/src/https.rs`: HTTP/1.1 și TLS 1.3 cu certificatul verificat față de rădăcinile
  din `/etc/certs`; redirecționări (cel mult 5).
- `/bin/web` (P6-53, P6-61): navigatorul din terminal (`web <adresa>`, `web <N>`, formulare, imagini PNG într-o
  fereastră separată). Rămâne pentru terminal și agent.
- Decodoare de imagini: `png.rs`, `jpeg.rs`, `bmp.rs`.

## Ce se construiește
Un program nou, `/bin/navigator` (fereastră 960×640), care folosește aceleași module:
1. **Bara de sus:** adresa (scrisă sau lipită), butoanele Înapoi / Înainte / Reîncarcă / Acasă; Enter deschide.
2. **Pagina:** `html.rs` primește un mod „blocuri” (aceeași analiză, altă ieșire): fiecare rând știe ce e (titlu,
   text, legătură N, imagine N, câmp de formular), ca fereastra să deseneze titlurile mai mari, legăturile albastre
   și subliniate, imaginile la locul lor. Modul text actual rămâne neschimbat pentru `/bin/web`.
3. **Clic pe legătură** = deschide; legăturile spre fișiere (zip, pdf, png, mp3...) sau cu `Content-Disposition:
   attachment` = **descărcare** (pasul 6). Tab / Shift+Tab trec prin legături, Enter o deschide.
4. **Derulare:** rotița nu există încă în server → Sus/Jos, PageUp/PageDown (de adăugat la tastatură, ca F1 la #48),
   Spațiu; bară de derulare cu clic.
5. **Imagini:** PNG, JPEG, BMP descărcate după text (pagina apare întâi, imaginile vin pe rând), micșorate la
   lățimea ferestrei; cel mult 4 MiB pe imagine, cel mult 40 de imagini pe pagină; GIF/WebP/SVG = textul `alt`.
6. **Descărcări:** în `/usb/descarcari/` (sau `/disk/descarcari/`), cu bară de progres, fără suprascriere (nume.2),
   limită 512 MiB; fișierele executabile nu se pornesc niciodată din navigator.
7. **Formulare:** câmpurile se completează în fereastră (căutări, login-uri simple); trimiterea e la fel ca în
   `web --formular`. Parolele nu se salvează.
8. **Istoric și semne de carte:** `config/navigator-istoric.txt` (ultimele 200), `config/semne.txt`; F1 → pagina
   lui din manual; tema și textul mare (#46) respectate.
9. **Siguranță:** doar http/https; HTTPS cu certificat greșit = pagină de avertizare fără „continuă oricum”;
   cookie-uri doar pentru sesiunea curentă, în memorie; fără JavaScript, fără pluginuri, fără autoplay.
   Rețeaua prin dreptul P_NET (aplicațiile instalate o cer explicit).

## Pași de implementare (fiecare cu test QEMU, pe pagini servite local din `tools/`)
1. `html.rs`: modul blocuri + test pe paginile de test existente (text identic cu modul vechi).
2. `/bin/navigator`: fereastra, adresa, pagina text, legături cu clic, Înapoi/Înainte (captura).
3. Imagini în pagină (PNG/JPEG) + limitele de mărime.
4. Descărcări (bară, dosar, nume fără suprascriere, limită) + PageUp/PageDown.
5. Formulare în fereastră; istoric, semne de carte; ajutor, lansator, catalog.

## Test
Serverul local de test al scenariilor `web*` (pagini, imagini, un fișier de descărcat, o redirecționare, un
certificat greșit); captura ferestrei după fiecare pas; scenariile `web` vechi trec neschimbate.

## Riscuri
- Paginile moderne (JavaScript) rămân goale sau incomplete — se spune pe pagină, nu se ascunde.
- Memorie: o pagină mare cu imagini poate cere zeci de MiB; limitele de la pasul 5 o țin sub ~64 MiB.
- Fără rotița mouse-ului derularea e doar din taste și bară (rotița = sarcină separată în serverul grafic).

## Întrebări pentru centru (în raport)
1. Dosarul descărcărilor: `/usb/descarcari/` e bun? Pe disc când stickul nu se poate scrie?
2. Pagina de pornire („Acasă”): o pagină locală cu semnele de carte, sau o adresă anume?
3. Cookie-urile: doar pe sesiune (propunerea mea) sau păstrate pe stick pentru site-urile alese?
4. Navigatorul nou înlocuiește în lansator „Navigator web” (cel din terminal rămâne `web`)?

## Surse
Ideile din navigatoarele text și grafice simple; specificația publică WHATWG HTML (doar ca referință de nume, ca la
`html.rs`), RFC 9110/9112 (HTTP), RFC 6266 (Content-Disposition). Fără cod din alte navigatoare.

## Răspunsurile centrului (aplicate)
1. Descărcările: `/usb/descarcari/`, pe disc (`/disk/descarcari/`) dacă stickul nu se poate scrie; nu pornesc singure;
   fiecare e notată în `.de-pe-internet.txt` (nume, adresă, ora).
2. „Acasă” = pagină locală cu semnele de carte (`semne.txt` în `/usb/config` sau `/disk/config`).
3. Cookie-uri doar în memorie — în v1 nu se folosesc deloc (nici în memorie); vin cu prima nevoie reală.
4. În lansator „Navigator web” deschide `navigator`; `web` rămâne comandă de terminal (ascunsă din lansator).

## Ce s-a făcut (v1)
- `user/src/bin/navigator.rs`: fereastră 960×660, bară cu < > Reîncarcă Acasă Semn și adresă; titluri mari,
  legături subliniate, imagini PNG/JPEG/BMP (cel mult 40 pe pagină, 4 MiB fiecare) încărcate pe rând după text;
  Tab prin legături, câmpuri și butoane; formulare GET/POST; istoric înainte/înapoi; pagină de eroare fără
  „continuă oricum”; descărcări de cel mult 16 MiB, cu nume unic (`fisier-2.zip`).
- `user/src/web_get.rs`: cererea HTTP/HTTPS comună cu `web`; `html.rs`: modul „marcat” (titluri, legături, imagini).
- Test `navigator` (pagină, imagine, legătură, înapoi, două descărcări, formular, semn, Acasă, adresă greșită).

## Limite v1 (cunoscute)
Descărcarea se ține întreagă în memorie (≤16 MiB), fără bară de progres; fără cookie-uri; fără rotița mouse-ului;
fără JavaScript și CSS (doar structura paginii).
