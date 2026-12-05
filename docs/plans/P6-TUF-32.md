# P6-TUF-32 — Căutare instantă în fișiere (coada #30 a Laboratorului TUF, idei #10)

## Scop
Adrian găsește un fișier după nume sau după cuvintele din el, iar rezultatele se schimbă la fiecare literă. Diacriticele
nu contează, pentru că tastatura le scrie rar. Fișierul găsit se deschide cu programul potrivit.

## Pași
1. **Indexul de nume:** o singură trecere prin `/usb` și `/disk`, cu cel mult 200 000 de intrări și 32 de niveluri.
   - Se păstrează în `/tmp/index-cauta.txt`, în memorie: deschiderile următoare sunt imediate și nu scriu pe stick.
   - Butonul „Index nou” sau `cauta index` refac trecerea.
2. **Indexul de conținut:** se face la prima trecere pe pagina „Conținut”.
   - Citește fișierele text (txt, md, rs, toml, csv, log, json, html…), cel mult 512 KiB fiecare și 32 MiB în total.
   - Ține un dicționar ordonat cuvânt → fișiere. Fiecare cuvânt tastat trebuie să fie începutul unui cuvânt din fișier,
     ceea ce dă rezultate imediate.
3. **Potrivirea:** litere mici, fără diacritice (ă/â→a, î→i, ș→s, ț→t). Ordinea la nume: numele întreg, începutul numelui,
   începutul unei părți, oriunde în nume.
4. **Fereastra:**
   - căsuța de căutare, paginile Nume / Conținut (Tab), rezultatele cu calea și rândul găsit;
   - Enter deschide cu programul potrivit (`user/src/opener.rs`, folosit acum și de Fișiere);
   - Dreapta deschide dosarul în Fișiere.
5. **Lansatorul:** Tab trimite textul tastat la căutare.
6. Comenzi pentru agent: `cauta nume`, `cauta continut`.

## Fișiere
`user/src/bin/cauta.rs`, `user/src/opener.rs`, `user/src/lib.rs`, `user/src/bin/{files,lansator}.rs`,
`kernel/src/main.rs` (testul), `tests/disk/cauta/`, `tests/scenarios.txt`.

## Test
Scenariul `cauta` în QEMU, cu o scrisoare, o rețetă, un program Rust, o poză și un sunet:
- după nume, cu programul care deschide fiecare (editor, player, imagini, dosar);
- după conținut: „craciun” găsește „Crăciun”, iar mai multe cuvinte micșorează lista;
- „zzzz” dă „nimic”;
- a doua pornire citește indexul din `/tmp`;
- Tab din lansator deschide căutarea cu textul tastat; captura paginii Conținut.

Trec și `log`, `lansator`, `desktop`, `editor`.

## Riscuri
- Un stick cu foarte multe fișiere face prima trecere lentă (o dată pe sesiune); la 200 000 de intrări se oprește și o spune.
- Indexul de conținut ține totul în memorie (cel mult 32 MiB de text citit); programul are 24 MiB pentru el.
- Indexul nu se actualizează singur când se schimbă fișierele: se folosește „Index nou”. Un index care urmărește
  scrierile ar fi un pas următor, cu plan separat.

## Surse
Idei (fără cod) din căutarea instantă a sistemelor desktop: index de nume și index inversat de cuvinte. Codul e scris de la zero.
