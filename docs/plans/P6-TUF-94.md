# P6-TUF-94 — Editorul pentru cod (PLAN 4.2) — coada laboratorului, rândul 5

> Cerut în `PLAN-15DEC.md` 4.2: „culori pe limbaj (Rust, Python, Markdown), căutare în tot proiectul, arbore de fișiere,
> diferențe; terminal cu file”. Ramura: `wip/tuf-editor-cod`.

## Ce exista deja
- `editor` (P6-TUF-20, P6-TUF-45): file (până la 5), numere de rând, Ctrl+F / Ctrl+H, culori Rust și Markdown, Deschide / Salvează ca
  cu lista dosarului, varianta veche în coș.
- **Terminalul cu file** există din P6-TUF-21 (`terminal`, Ctrl+T / W / J / K, istoric comun; scenariul `terminal2`):
  partea aceasta din 4.2 e deja făcută.

## Scop
- **Culori pentru Python**: comentarii `#`, șiruri cu una sau trei ghilimele (cele triple merg pe mai multe rânduri),
  prefixele `r b f u rb br fr rf`, numere, cuvintele cheie, decoratorii (`@nume`), numele de după `def` / `class`.
- **Proiectul** fișierului curent: primul dosar de deasupra (pe același stick sau disc) care are `Cargo.toml`,
  `pyproject.toml`, `setup.py`, `.git` sau `.proiect`; altfel dosarul fișierului.
- **Ctrl+B — arborele proiectului**: un panou în stânga (textul rămâne vizibil). Sus / Jos, Dreapta / Stânga deschide și
  închide un dosar, Enter deschide fișierul; ce e ascuns (numele care încep cu `.`, coșul) nu apare.
- **Ctrl+E — căutarea în tot proiectul**: textul exact (ca la Ctrl+F) în toate fișierele salvate ale proiectului, rând cu rând,
  fără fișierele binare; cel mult 2000 de fișiere și 1000 de locuri păstrate. Rezultatele sunt o listă: Enter deschide
  fișierul (sau trece la fila lui) la rândul și coloana găsite.
- **Ctrl+D — diferențele** față de fișierul așa cum e salvat acum: rândurile scoase (roșu), cele noi (verde), câte 2 rânduri
  în jur, fiecare parte cu rândul ei de început; Enter merge la rândul acela în text.

## Pași
1. Culorile Python (`python_colours`, `Carry.quote` pentru ghilimelele triple).
2. Rădăcina proiectului, arborele (rânduri cu adâncime; deschiderea unui dosar inserează copiii lui sub el).
3. Lista fișierelor proiectului cu o stivă (nu recursiv: stiva programelor e mică), căutarea și lista de rezultate.
4. Diferențele: întâi se scot începutul și sfârșitul comune, apoi mijlocul cu drumul „cel mai departe pe fiecare diagonală”
   (ideea lui Myers, 1986, scrisă de la zero); se păstrează doar diagonalele atinse la fiecare pas. Peste 1000 de schimbări:
   „tot mijlocul scos, apoi tot adăugat” (corect, doar nu cel mai scurt).
5. Proba: `editor-cod` în QEMU; diferențele verificate și pe calculator, pe 5000 de perechi la întâmplare, față de cea mai
   lungă subsecvență comună (listă validă și cea mai scurtă).

## Fișiere
- `user/src/bin/editor.rs`
- `kernel/src/main.rs` (`test_editor_code`), `kernel/Cargo.toml` (`test-editor-cod`), `tests/scenarios.txt`
- `tests/disk/editor-cod/proiect/` (un mic proiect Python), `tests/screens/editor-cod.png`
- `boot/initrd/ajutor/editor.txt`, `docs/MANUAL.md` (refăcut cu `tools/fa-manual.py`), `user/README.md`

## Test
`tools/test.sh editor-cod editor2`:
- arborele are 4 intrări, deschide `src` (2 intrări), apoi `src/util.py`;
- căutarea „calculeaza” găsește 5 locuri în 3 fișiere (din 5), primul `README.md:3`; Enter pe al doilea duce la `src/main.py`, rândul 2;
- după un rând schimbat și unul adăugat, Ctrl+D dă `+2 -1`; după Ctrl+S, `+0 -0`, iar fișierul de pe disc e exact cel așteptat.

## Riscuri
- Proiecte mari: căutarea citește fiecare fișier (până la 1 MiB); limita de 2000 de fișiere o ține în câteva secunde.
- Căutarea vede fișierele salvate, nu ce e nesalvat în file (spus în ajutor prin „fișierele proiectului”).

## Surse (doar idei)
- E. W. Myers, „An O(ND) Difference Algorithm and Its Variations”, Algorithmica 1 (1986).
- Regulile de scriere ale limbajului Python (documentația publică „Lexical analysis”): șiruri, prefixe, cuvinte cheie.
- Editoarele de cod obișnuite: arborele din stânga, căutarea în proiect cu listă de rezultate, diferențele roșu / verde.
