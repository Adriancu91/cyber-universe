# P6-TUF-82 — Kronos învață din documentele tale, acasă (coada #81 a Laboratorului TUF = U13) — DOAR PLAN

## Scop
Kronos ajunge să scrie în stilul tău și cu cuvintele tale, după o antrenare mică pe documentele de pe stick. Antrenarea
se face pe placa noastră, acasă, fără cloud. **Laboratorul scrie doar partea din OS:**
- strânge documentele de pe stick;
- le curăță (fără secrete, fără dubluri);
- le pune în formatul de date al lui Kronos;
- le pregătește pentru drum.

**Antrenarea propriu-zisă** trece obligatoriu prin coada Kronos (`plan/coada.md` din proiectul cyberspace). Acolo se
decide când rulează pe placă, ca să nu se suprapună cu testele de viteză, și cum (cât, cu ce rată, cu sau fără adaptor).

## Ce există deja (refolosit, nu rescris)
- **Formatul de date al lui Kronos** (bucăți int16 + `index.json`, fișa `integrare/kronos/FISA_ANTRENARE.md` §3). OS-ul îl citește și îl verifică exact ca Kronos (P6-150, `shell/date_bucati.rs`). Ferestrele se aleg ca la Kronos (P6-153).
- **Tokenizerul KGR1 al lui Kronos**, scris de noi (`user/src/bpe.rs`, P6-27b).
- **Cititoarele de documente:** text și Markdown; documentele noastre (`doc.rs`); PDF cu text (`pdf.rs`, P6-TUF-23); CSV (`csv.rs`).
- **Ascunderea secretelor din rapoarte** (`raport::hide_secrets`).
- **Lista neagră de la #39:** `firmware/`, `claude.cheie*`, `github.token`, `cyber.rw`, `*.cheie`.
- **„Acasă”** (P6-TUF-81): documentele tale sunt sub `acasa()/documente`.

## Pași (partea din OS)
1. **Comanda `kronos invata strange [dosar...]`.** Implicit pornește din `acasa()/documente` și `acasa()/scris`.
   - Ia fișierele `.txt`, `.md`, documentele noastre și PDF-urile cu text. Fiecare document devine text curat, UTF-8.
   - **Nu intră niciodată:**
     - lista neagră de la #39;
     - seiful;
     - `config/`, `hub/`, `.cos/`, `copii/`;
     - fișierele mai mari de 20 MB;
     - fișierele binare.
2. **Curățarea:**
   - textul se normalizează (sfârșit de rând `\n`, fără caractere de control, diacriticele ș/ț cu virgulă);
   - documentele identice sau aproape identice (aceeași amprentă pe paragrafe) se scot;
   - liniile care arată a secret se înlocuiesc cu `[ascuns]`, cu aceeași regulă ca la rapoarte: tokenuri, chei, parole, șiruri lungi hex/base64.
3. **Lista pentru tine, înainte de orice drum.** Comanda scrie `kronos-invata/LISTA.txt`, cu o linie pentru fiecare document:
   - calea;
   - câte cuvinte are;
   - ce s-a ascuns;
   - „inclus” sau „scos: <motiv>”.

   **Nimic nu pleacă de pe stick fără ca lista să fi fost văzută și aprobată:** `kronos invata aprob`, cu „Sigur?”.
4. **Datele în formatul lui Kronos.** Tokenizarea se face cu tokenizerul modelului ales (`tokenizer.bpe` din `.kgr`).
   - Rezultatul: bucăți int16 `bucata_NNNNN.bin` + `index.json` + SHA-256, exact ca §3. Verificarea se face cu `antrenare date`, care există deja.
   - Se scriu pe stick, în `kronos-invata/date/`.
   - Seturile mari se împart în bucăți (FAT32, `fs::bucati`).
5. **Separarea pentru verificare:** un procent mic, implicit 5 %, din documente se pune deoparte ca set de probă. Așa se poate vedea după antrenare dacă Kronos chiar a învățat stilul, nu doar textele pe de rost.
6. **Pachetul pentru coada Kronos:** `kronos-invata/CERERE.md` spune:
   - câte documente și câte simboluri sunt;
   - amprenta datelor;
   - modelul de plecare;
   - setul de probă.

   Laboratorul doar îl pregătește. Ajunge în coada Kronos pe drumul stabilit de centru, nu direct pe placă.
7. **Înapoi în OS:** când Kronos dă un model nou (de exemplu `kronos-stil.kgr`), OS-ul îl încarcă ca pe orice model și îl verifică, cu comparația „răspuns înainte / după” pe setul de probă. Asta e comanda `kronos invata compara`.

## Fișiere
- Nou:
  - `kernel/src/shell/invata.rs` (strângere, curățare, listă), sau `user/src/bin/kronos-invata.rs`, unde sunt cititoarele PDF / documente;
  - `boot/initrd/ajutor/kronos-invata.txt`.
- Schimbat: `user/src/bin/kronos.rs` (comanda `compara`).

## Test (QEMU)
- **`kronos-invata`:** un stick de probă cu 6 documente. Le are:
  - un `.txt`, un `.md`, un document de-al nostru și un PDF;
  - un fișier cu un token fals;
  - un duplicat;
  - un `github.token`.

  Testul verifică:
  - `LISTA.txt` exactă: 4 incluse, duplicatul scos, `github.token` neatins, tokenul fals `[ascuns]`;
  - bucățile + `index.json` trec `antrenare date`, iar tokenizarea dă aceleași id-uri ca tokenizerul Kronos pe un text de referință, adică `bpe.rs`, deja verificat;
  - fără `aprob`, nu se scrie `CERERE.md`.

## Riscuri
- **Secrete scăpate în date.** Riscul cel mai mare: un model învățat pe o parolă o poate repeta. Apărarea are trei niveluri:
  - lista neagră;
  - ascunderea pe tipare;
  - lista văzută de tine înainte de orice drum.

  Seiful nu se citește niciodată.
- **Prea puține documente.** Sub câteva zeci de mii de cuvinte, o antrenare nu schimbă stilul. Comanda spune cât ai și cât ar trebui, nu pornește nimic.
- **Placa ocupată.** Antrenarea e decizia cozii Kronos, nu a OS-ului. OS-ul nu pornește nimic pe placă.

## Surse (doar idei)
- **„Fine-tuning” pe date personale, din literatura publică.** De acolo vin setul de probă separat și curățarea dublurilor.
- **Fișa noastră de antrenare.**

Fără cod copiat.

## Întrebări pentru centru (în `raport.md`)
1. **Ce dosare intră implicit?** Propun `documente/` și `scris/`. Notițele și agenda le propun doar la cerere, pentru că sunt mai personale.
2. **Pe ce drum ajung datele aprobate la coada Kronos?** Variante:
   - stick-ul dus la placă;
   - TUF prin Tailscale, ca arhiva #89;
   - hubul, exclus, pentru că datele sunt private.

   Propun TUF prin Tailscale, cu manifest SHA-256.
3. **Modelul de plecare și cine decide forma antrenării** (întreg sau adaptor mic). Propun: coada Kronos decide; OS-ul doar dă datele și compară după.
