# P6-TUF-65 — Kronos în OS: „rezumă documentul” din editor și din PDF (coada #63 a laboratorului TUF)

## Scop
Un document deschis în editor sau în cititorul PDF primește un rezumat, pe procesor, fără placă. Modelul Kronos de azi
doar continuă text și are un context mic, așa că rezumatul are două părți, spuse clar în fereastră:
- **Pe scurt (Kronos):** ce scrie modelul după începutul documentului care încape în context;
- **Frazele cheie:** cele mai importante fraze, luate chiar din text, din tot documentul, fără model (merg oricând).

## Pași
1. `user/src/rezumat.rs` (comun, verificat și nativ):
   - frazele textului (la `.`, `!`, `?` urmate de spațiu sau de capăt de rând, și la rândurile goale); titlurile (un rând
     scurt fără punct la capăt, singur sau deasupra altor rânduri) și bucățile sub 4 cuvinte nu intră;
   - frazele cheie: fiecare cuvânt care nu e unul comun (o listă scurtă, română + engleză, fără diacritice) valorează
     de câte ori apare în tot textul (doar cele care apar de cel puțin 2 ori); scorul frazei = suma / rădăcina lungimii,
     prima frază +25%; cele mai bune 3–6, în ordinea din text (ideea de frecvență a lui H. P. Luhn, 1958);
   - promptul: `Textul:\n<începutul>\n\nRezumatul textului de mai sus, pe scurt:\n`; răspunsul se oprește la primul rând
     gol, cel mult 3 rânduri.
2. `kronos --rezuma <cale>` (terminal) și `--rezuma=<cale>` (un singur argument, fereastra): textul unui PDF (paginile,
   cu `src/pdf.rs`) sau al oricărui fișier text (unul binar e refuzat, cel mult 16 MiB); începutul care încape în context
   lângă cele 64 de simboluri de răspuns (sau `--n`); `s` salvează `<nume>-rezumat.txt` lângă document.
   Dacă modelul lipsește sau nu se poate citi, fereastra spune asta și așteaptă Esc (nu dispare).
3. Editorul: Ctrl+R pe fișierul salvat (unul nesalvat: „Ctrl+S întâi”). Cititorul PDF: `k`.
4. Ajutor: paginile Kronos, Editor și PDF.

## Fișiere
`user/src/rezumat.rs`, `user/src/bin/{kronos.rs,editor.rs,pdf.rs}`, `boot/initrd/ajutor/{kronos,editor,pdf}.txt`,
`kernel/src/main.rs`, `kernel/Cargo.toml`, `tests/disk/kronos-rezumat/rezumat/`, `tests/scenarios.txt`.

## Test
- Pe TUF, nativ: frazele și frazele cheie pentru textul de probă (cu diacritice) și pentru textul PDF-ului de probă
  (scos cu `pdftotext`): aceleași 3 fraze pe care le dă și OS-ul.
- Scenariul QEMU `kronos-rezumat` (modelul mic de control, greutăți la întâmplare: textul lui Kronos nu are sens, se
  verifică drumul): rezumatul în terminal pentru `gradina.txt` și `gradina.pdf` (frazele cheie știute dinainte), un fișier
  binar refuzat (cod 2); fereastra pentru PDF, `s` scrie `gradina-rezumat.txt` (captura `kronos-rezumat.png`), Esc;
  editorul cu Ctrl+R pornește fereastra singur (pe discul de test alege `mini-f32.kgr`, care nu are tokenizer: fereastra
  „Kronos nu a pornit”, Esc). Trec `kronos-fereastra`, `pdf`, `editor-fisiere`, `ajutor`, `f1`, `lansator`.

## Riscuri
- Contextul modelului real e mic: Kronos vede doar începutul unui document lung (fereastra spune câte cuvinte a citit).
- Modelul nu e antrenat pentru rezumate: „Pe scurt” poate fi fără legătură; frazele cheie rămân corecte oricum.
- Căile cu spații merg (argumentul `--rezuma=` e unul singur).

## Surse
H. P. Luhn, „The Automatic Creation of Literature Abstracts” (IBM Journal, 1958), ca idee: frazele cu cuvintele cele mai
frecvente. Cod scris de la zero.
