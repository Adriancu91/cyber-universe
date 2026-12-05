# P6-TUF-23 — Vizualizator PDF (coada #21 a Laboratorului TUF) — PLAN

## Scop
Citirea fișierelor PDF obișnuite (documente scrise în Word / LibreOffice / LaTeX și apoi exportate, facturi, manuale):
textul pe pagină, la locul lui, cu desenele simple și pozele. Doar citire: nu edităm și nu completăm formulare.
Formatul e mare (specificația ISO 32000 are ~1000 de pagini), așa că lucrul e împărțit în trepte. Fiecare treaptă
e utilă singură și are testul ei.

## Pași (trepte)
1. **v1 — structura și textul** (acum):
   - cititorul de fișier: antetul, tabela `xref` clasică și cea comprimată (PDF 1.5: `/XRef` și `/ObjStm`), actualizările
     adăugate la coadă (`/Prev`); dacă tabela e stricată, căutarea obiectelor `N 0 obj` prin tot fișierul;
   - obiectele: numere, șiruri (literale și hex), nume, liste, dicționare, fluxuri, referințe;
   - filtrele: `FlateDecode` (cu predictorii PNG), `ASCIIHexDecode`, `ASCII85Decode`, `RunLengthDecode`;
     inflate e cel din `png.rs`, deja verificat;
   - arborele de pagini, cu moștenirea `Resources` / `MediaBox` / `Rotate`;
   - fluxul de conținut: operatorii de text (`BT ET Tf Td TD Tm T* Tj TJ ' " TL Tc Tw Tz Ts`) și de stare (`q Q cm`);
   - fonturile pentru *text*: codările WinAnsi / Standard / MacRoman cu `/Differences`, și fonturile compuse
     (`Type0`, `Identity-H`) prin `ToUnicode` (bfchar / bfrange). Literele sunt desenate cu fontul nostru, la mărimea și
     locul din pagină; nu desenăm încă formele fonturilor din fișier;
   - fereastra: pagina potrivită pe lățime, n / p sau PgDn / PgUp = pagina, + / - = mărirea, săgețile = mutarea, g = salt
     la pagină, Esc = închide;
   - linia de comandă: `pdf info <fisier>` și `pdf text <fisier> [pagina]`, pentru agent și pentru teste.
2. **v2 — desenul:** drumuri (`m l c v y h re`), umplere și contur (`f F f* S s B b n`), culori (`g G rg RG k K`, `cs/sc`
   de bază), grosimea liniei, decuparea doar dreptunghiulară; pozele (`Do` cu `XObject /Image`): JPEG prin decodorul
   nostru (`DCTDecode`), Flate RGB / gri / indexat, măștile ignorate la început; formele (`XObject /Form`).
3. **v3 — literele adevărate:** formele fonturilor din fișier (TrueType `glyf`; CFF / Type1C apoi), rasterizate cu
   netezire, în locul fontului nostru. Abia aici paginile arată ca în Adobe Reader.
4. **v4 (opțional):** căutarea în text, copierea textului, cuprinsul (`/Outlines`), legăturile interne.

Nu intră: JavaScript, formulare interactive, semnături, criptare (un PDF parolat e refuzat cu mesaj clar), 3D,
multimedia.

## Fișiere
`user/src/pdf.rs` (cititorul și interpretorul), `user/src/bin/pdf.rs` (fereastra și linia de comandă),
`kernel/src/main.rs` (test), `tests/scenarios.txt`, `tests/disk/pdf/` (PDF-uri de probă), `tools/fa-pdf-proba.py`
(face PDF-urile de probă), `user/README.md`, intrare în lansator.

## Test
- PDF-uri de probă făcute pe calculatorul de lucru, două feluri:
  - scrise direct de un script Python: xref clasic, text cu WinAnsi și `/Differences`;
  - produse de Ghostscript (`ps2pdf`), cu flux xref comprimat, `ObjStm`, Flate și fonturi cu `ToUnicode`.
- **Oracol:** `pdftotext` (Poppler) pe calculatorul de lucru. `pdf text` din OS trebuie să dea aceleași cuvinte, în aceeași ordine, pe fiecare pagină.
- În QEMU: `pdf info` și `pdf text` pe fiecare probă, un PDF stricat refuzat cu mesaj, unul criptat refuzat, apoi fereastra cu captură.
- Din v2: o comparație aproximativă a pozei paginii cu `pdftoppm`, pe o pagină doar cu dreptunghiuri și linii.

## Riscuri
- Fișierele reale au multe abateri de la specificație. Cititorul trebuie să fie îngăduitor (căutarea obiectelor când
  xref-ul minte) și să nu cadă niciodată: orice eroare devine un mesaj, iar pagina se arată cât s-a putut citi.
- Memoria: un PDF de 20 MiB cu poze mari. Fișierul și pozele se citesc prin `heap_mare!` (regiuni separate), iar pozele se
  decodează doar pentru pagina văzută.
- Fără formele fonturilor (v1–v2), textul are fontul nostru: e la locul lui, dar arată altfel decât în original.
- Durata: v1 este o zi de lucru; v2 încă una; v3 este cea mai grea (rasterizarea fonturilor).

## Surse
Specificația publică ISO 32000-1 (PDF 1.7, ediția gratuită Adobe) și PDF Reference 1.4; RFC 1950/1951 (Flate).
Doar idei de la cititoarele PDF libere (ce operatori contează mai întâi). Niciun cod copiat: Poppler / MuPDF sunt GPL / AGPL,
nici nu ne uităm la codul lor. Codul e scris de la zero.
