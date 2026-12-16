# Planul N3b — pagina condusă din JavaScript

Propus de agentul Navigator, 15 dec 2026, la nota centrului de la 18:30 (C-199; lista D2). Stă aici pentru că `navigator/COADA.md` e fișierul centrului: **centrul îl trece în coadă sau îl schimbă**, laboratorul spune dacă partea lui e bună.
Scris din ce e în hub (bara navigatorului, stările, planurile). Codul din `web/` NU a fost citit în sesiunea asta: repo-ul `cyber-universe` nu e atașat la sarcina Navigator. Ce atinge `web/` se confirmă la B0.

**Starea loturilor (16 dec 2026, sesiunea 12):** B0–B3 gata; B4 și B5 scrise, pragurile lor se măsoară din sesiunea următoare, cu serverul WPT (Adrian a dat voie pe 16 dec, doar în cloud, doar local); B6 scris în cea mai mare parte (părțile 1–12), pragul lui (site-urile din grupul 1) se măsoară după legarea de `web/`. Cifrele: `navigator/pagina/PROGRES.md`. Pentru laborator: `navigator/pagina/README.md`.

## 1. Cine ce face
| Parte | Cine | Unde |
|---|---|---|
| Motorul JavaScript (`cyber_js`) | Navigator | hub, `navigator/js/` |
| Legătura: obiectele paginii văzute din JavaScript (`document`, elemente, evenimente, `fetch`, stocare) | Navigator | hub, `navigator/pagina/` (crate nou, `no_std`, fără dependențe externe) |
| Arborele paginii, stilurile, așezarea, desenul, evenimentele de la mouse și tastatură | laboratorul (stăpânul lui `web/`) | `cyber-universe/web/` |
| Rețeaua: compresia gzip / br, TLS 1.2, HTTP/2, cookie-urile trimise și primite | laboratorul (linia N-rețea) | `cyber-universe` |
| Unirea și proba în QEMU | sesiunea OS | `cyber-universe` |

Punctul de întâlnire e **o singură trăsătură Rust**, `Pagina` (în `navigator/pagina/`): nod nou, mutat, șters; atribute; text; căutare după selector; stil calculat; dreptunghiul unui element; cerere de rețea; ceas; „redesenează”. Legătura o folosește, `web/` o pune în practică. Navigatorul o testează cu un arbore mic al lui, deci nu așteaptă pe nimeni.

## 2. Loturile, în ordine
| Lot | Ce | Gata când |
|---|---|---|
| B0 | trăsătura `Pagina` scrisă și confirmată de laborator; crate-ul, cu un arbore mic de probă | laboratorul scrie „bun” (sau schimbările) în starea lui |
| B1 | nodurile: `document`, `createElement`, `appendChild`, `querySelector`, atribute, `classList`, `innerHTML`, `textContent` | testele WPT `dom/nodes` ≥ 50 % |
| B2 | evenimentele: `addEventListener`, propagarea, `preventDefault`, clic, tastatură, `input`, `submit`; `setTimeout`, `requestAnimationFrame` | WPT `dom/events` ≥ 50 %; o pagină de probă cu butoane merge |
| B3 | scripturile paginii: `<script>` cu `defer` / `async` / `module`, ordinea încărcării, `DOMContentLoaded`, `load` | paginile de probă se încarcă în ordinea standardului |
| B4 | rețeaua din pagină: `fetch`, `XMLHttpRequest`, `URL`, `FormData`, `Headers`, regula same-origin / CORS | WPT `fetch` ≥ 30 % |
| B5 | `document.cookie`, `localStorage`, `sessionStorage`, `history`, `location` | WPT `cookies` + `webstorage` ≥ 60 % |
| B6 | ce cer site-urile din grupul 1: `MutationObserver`, `IntersectionObserver`, `ResizeObserver`, `matchMedia`, `getComputedStyle`, elemente proprii (`customElements`, shadow DOM), `Intl` (numere și date în română) | pragul grupului 1 (mai jos) |

Măsura fixă: WPT la commit-ul `77889c948cfa` (același ca bara), dosarele `dom`, `fetch`, `webstorage`, `cookies`; testele care nu merg se numără ca picate.

## 3. Pragul unui site (fixat înainte de orice cifră)
Fiecare site are 10 puncte; **„merge” = cel puțin 8, iar primele două sunt obligatorii**.
1. Pagina principală se încarcă în cel mult 15 s, fără ca motorul să se oprească (2 puncte).
2. Se vede: titlul, meniul și conținutul principal sunt la locul lor, față de o poză de referință făcută în ziua probei în alt navigator (3 puncte).
3. Trei acțiuni de bază merg, scrise dinainte pentru fiecare site (3 puncte, câte unul).
4. Nicio eroare „nesuportat” în jurnalul paginii (1 punct).
5. Derularea și scrisul răspund în mai puțin de 0,2 s (1 punct).

| Grup | Site | Cele trei acțiuni |
|---|---|---|
| 1 | BNR.ro | cursul zilei; un curs dintr-o dată aleasă; un document deschis |
| 1 | Kitco | prețul aurului viu, schimbat singur; alt metal; graficul |
| 1 | FGO.ro | pagina de autentificare; un formular completat; o greșeală semnalată |
| 1 | OLX.ro | o căutare; un filtru; un anunț deschis |
| 1 | Google | o căutare; pagina a doua; sugestiile la scris |
| 1 | GitHub | un repo; un fișier; căutarea în repo |
| 2 | Facebook, Instagram | autentificarea; derularea listei; o postare deschisă |
| 3 | Miniclip, CrazyGames | lista; un joc pornit; jocul răspunde la taste — cer canvas, WebGL, WebAssembly (N4 / N5) |
| 4 | YouTube, TikTok | o căutare; un clip pornit cu sunet; pauză / derulare — cer video (N4) |
| — | Netflix | doar navigarea; filmele cer un sistem de protecție cu licență, pe care nu îl putem scrie noi |

Autentificarea cu un cont adevărat o face doar Adrian. Niciun cont și nicio parolă nu intră în hub sau în teste.

## 4. Ce blochează grupul 1 și nu e al Navigatorului
Din bara navigatorului, azi fără test: compresia gzip / br, cookie-urile, TLS 1.2, HTTP/2, `<picture>` / `srcset`, SVG, fonturile web. Fără compresie și cookie-uri nu se deschide niciun site din grup; sunt primele de făcut la laborator, în paralel cu B1–B3.

## 5. Riscuri
- Google, Facebook și Instagram pot cere dovada că nu ești robot unui navigator necunoscut. Nu ocolim astfel de verificări; dacă apar, se scrie la Blocaje.
- Viteza: paginile grele au 2–10 MB de JavaScript. Motorul trebuie măsurat pe ele la B6; dacă nu ajunge, urmează un lot de viteză (compilarea funcțiilor abia la primul apel).
