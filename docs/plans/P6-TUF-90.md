# P6-TUF-90 — Navigatorul web v2 (coada #95 a Laboratorului TUF, cerută de Adrian pe 7 dec, 04:53)

## Scop
Navigatorul din fereastră (`/bin/navigator`, P6-TUF-51) să arate paginile simple mai aproape de cum le-a gândit autorul lor:
- culori, litere îngroșate / înclinate / subliniate, fundaluri, text centrat;
- tabele așezate pe coloane;
- mai multe pagini deschise în file (tab-uri);
- descărcările merg în dosarul `primite/`.

Ce exista deja din v1 rămâne: imagini PNG / JPEG / BMP, formulare GET / POST, istoric, semne de carte, HTTPS doar cu certificat verificat. **Fără JavaScript și fără parole salvate** (regula #49).

## Ce se construiește
1. **CSS de bază**, în `user/src/html.rs`, doar în modul cu semne (`render_marked`). Modul text, folosit de `/bin/web`, rămâne neschimbat.
   - **De unde vin stilurile:**
     - etichetele cu stil implicit: `b` / `strong`, `i` / `em`, `u`, `s` / `del`, `code` / `kbd`, `mark`, `center`, `th`, `font color=`;
     - atributul `style="..."`;
     - regulile din `<style>` cu selectori simpli: `tag`, `.clasa`, `#id`, `tag.clasa`, liste cu virgulă. Aceiași selectori ca pentru „ascuns” din v1.
     - Selectorii cu spații (`.meniu a`) se ignoră, ca să nu se coloreze greșit toată pagina.
   - **Proprietăți:** `color`, `background-color` / `background` (doar culoarea), `font-weight`, `font-style`, `text-decoration` (subliniat / tăiat), `text-align` (stânga / centru / dreapta), `font-family: monospace`.
     - Culori ca `#abc`, `#aabbcc`, `rgb(...)` sau ~20 de nume.
   - **Moștenire:** stilul trece de la părinte la copil, ca în CSS. Elementele se urmăresc pe o stivă care tolerează etichetele neînchise.
   - **Cum ajung la fereastră:** ca semne invizibile în rânduri, cu o tabelă de stiluri în `Doc`.
     - Semnele nu ocupă loc, deci împărțirea pe rânduri rămâne aceeași.
     - Un rând de bloc își poartă stilul: fundalul pe toată lățimea și alinierea.
   - **Lizibilitatea are prioritate:** un text de aceeași culoare cu fundalul lui (de exemplu text alb pe un fundal pe care nu-l desenăm) se arată în culoarea normală.
   - Fontul e unul singur, cu lățime fixă. „Înclinat” se desenează aplecat, iar mărimile de literă (`font-size`) rămân doar la titluri.
2. **Tabele pe coloane**, tot în modul cu semne.
   - Celulele se adună pe rânduri. Lățimea fiecărei coloane e cea a textului ei, iar dacă tabelul nu încape, coloanele se strâng și textul se rupe pe mai multe rânduri.
   - Capul tabelului (`th`) e îngroșat, pe fundal deschis. Fereastra trage linii între celule și între rânduri.
   - **Tabelele prea complicate se pun pe rând, celulă după celulă**, ca înainte: tabele în tabele, peste 8 coloane, imagini în celule sau prea late chiar și strânse. Paginile vechi construite din tabele rămân citibile.
3. **File (tab-uri):** o bandă sub bara de adresă, cu cel mult 6 file.
   - Fiecare filă își ține pagina, istoricul Înapoi / Înainte și derularea.
   - Taste: Ctrl+T = filă nouă (Acasă), Ctrl+W = închide fila, Ctrl+Tab nu există încă, deci Ctrl+J / Ctrl+K = fila următoare / anterioară.
   - Mouse: clic pe filă = mergi la ea, `x` = închide, `+` = filă nouă. Clic dreapta pe o legătură = o deschide într-o filă nouă.
4. **Descărcările** merg în `/usb/primite/`, sau `/disk/primite/` dacă stickul nu se poate scrie, ca cerut la #95. Restul nu se schimbă:
   - niciun fișier nu se scrie peste altul;
   - descărcările nu se pornesc niciodată singure;
   - fiecare e notată în `.de-pe-internet.txt`.

## Pași
1. `html.rs`: stilurile și tabelele, cu teste pe pagini locale.
2. `navigator.rs`: desenarea stilurilor și a tabelelor, filele, descărcările în `primite/`.
3. Un scenariu nou, `navigator-stil`: pagina de test `/stil2` (culori, fundaluri, tabel, text centrat), cu o captură de ecran și verificarea în jurnal (numărul de stiluri și de tabele așezate). Filele se probează tot aici: două file, schimbat între ele, închise.
4. Scenariul `navigator` existent se mută pe `primite/`. Scenariile `web*` trebuie să treacă neschimbate.
5. Un scenariu `navigator-public`, marcat `internet`, care rulează doar cu `CYBER_NET=1`: 3 site-uri publice simple deschise prin HTTPS verificat, fiecare cu titlul și cel puțin o legătură.

## Fișiere
- `user/src/html.rs`
- `user/src/bin/navigator.rs`
- `user/src/gfx.rs` (textul înclinat)
- `tools/web-test-server.py`
- `kernel/src/main.rs` (testele)
- `tests/scenarios.txt`
- `boot/initrd/ajutor/navigator.txt`

## Test
- QEMU, pe serverul local de test (`tools/web-test-server.py`): `navigator`, `navigator-stil`, plus regresiile `web`, `web-formular` și `web-stil`.
- `navigator-public` cu internet adevărat (pe TUF și în CI).

## Riscuri
- **Paginile moderne** își fac aspectul cu CSS complicat (grile, poziționare) și JavaScript. Acolo rămâne „text curat cu ceva culoare”, nu aspectul autorului. Se spune deschis în ajutor.
- **Memorie:** fiecare filă își ține pagina și imaginile. La 6 file × ~40 de imagini mici, limita de 56 MiB a programului ajunge; fila care nu se vede își eliberează imaginile și le reîncarcă la întoarcere.

## Surse
Specificațiile publice W3C CSS 2.1 (cascada, moștenirea, `display`, culorile) și WHATWG HTML (tabelele, stilurile implicite ale etichetelor), doar ca referință. Nu e cod copiat din alte navigatoare.

## Stare
- **7 dec (Laboratorul TUF):** pașii 1–5 făcuți, pe ramura `wip/tuf-navigator-v2`.
  - Trec în QEMU: `navigator-stil` (nou: 16 stiluri, 2 tabele pe coloane, file deschise / schimbate / închise, imaginea reîncărcată la întoarcere), `navigator` (descărcările acum în `/disk/primite`) și `web` (`/bin/web` neschimbat).
  - `navigator-public` (example.com, www.debian.org, www.gnu.org, prin TLS 1.3 verificat): vezi raportul laboratorului.
  - Neprobat automat: clic dreapta pe legătură (filă nouă) și clicurile pe banda de file; testele merg doar cu tastele.
