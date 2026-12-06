# P6-TUF-84 — Imprimantă prin rețea, IPP / IPP Everywhere (coada #83 a Laboratorului TUF = A6) — PLAN

## Scop
Tipărești din OS un PDF, un text sau o poză pe imprimanta de acasă, prin rețea, fără driver de la producător.
Folosim doar standardele publice:
- **IPP 2.0:** RFC 8010 (codarea) și RFC 8011 (operațiile);
- **IPP Everywhere:** PWG 5100.14;
- **PWG Raster:** PWG 5102.4;
- **găsirea imprimantei:** DNS-SD peste mDNS (RFC 6762 / 6763, serviciile `_ipp._tcp` și `_ipps._tcp`).

Întâi în QEMU, cu o imprimantă virtuală pe TUF. Apoi pe hardware, după ce centrul spune ce imprimantă e.

## Ce există deja
- **Rețeaua:** TCP/UDP, DNS (P-uri vechi) și clientul HTTP (`user/src/http_client.rs`); IPP merge peste HTTP `POST`.
- **TLS** (pentru `ipps`), din `https.rs`.
- **Decodoare de imagini:** PNG, JPEG, BMP (`png.rs`, `jpeg.rs`, `bmp.rs`).
- **Fontul și desenarea textului** (`gfx`).
- **Cititorul PDF** (`pdf.rs`): structura, textul și poziția fiecărei litere. **Nu** desenează fonturile.
- **Lipsește:** mDNS (multicast UDP) și formatul PWG Raster.

## Pași
1. **Codarea IPP** (`user/src/ipp.rs`): cererea și răspunsul binar (versiune, operație, id, grupuri de atribute, tag-uri de valoare, apoi datele), făcute de la zero după RFC 8010. Cu teste de codare dus-întors.
2. **Operațiile:**
   - `Get-Printer-Attributes`: ce formate primește imprimanta, color sau nu, față-verso, mărimi de hârtie, rezoluții și starea ei (hârtie, toner);
   - `Validate-Job`;
   - `Print-Job`;
   - `Get-Jobs` / `Get-Job-Attributes`, pentru coada de tipărire;
   - `Cancel-Job`.
3. **Formatele, după ce spune imprimanta** (`document-format-supported`):
   - **PDF:** dacă imprimanta primește `application/pdf`, fișierul pleacă **neatins**. Altfel se desenează doar textul paginii (din `pdf.rs`), cu un avertisment că imaginile din PDF lipsesc.
   - **Poze:** dacă imprimanta primește `image/jpeg`, poza JPEG pleacă direct. Altfel poza e decodată, scalată pe pagină și trimisă ca **PWG Raster**.
   - **Text:** e așezat pe pagină A4 cu fontul nostru (margini, rupere de rânduri, numerotarea paginilor) și trimis ca PWG Raster, sau ca PDF simplu scris de noi dacă imprimanta preferă PDF.
4. **PWG Raster** (`user/src/pwg.rs`): antetul de pagină (PWG 5102.4) și liniile comprimate cu schema PackBits a formatului. Variantele: gri 8 biți și sRGB 24 biți, la 300 dpi.
5. **Găsirea imprimantei:**
   - **(a)** mDNS: o întrebare PTR pentru `_ipp._tcp.local` pe 224.0.0.251:5353; răspunsurile SRV / TXT / A dau numele, adresa și `rp=` (calea). Asta cere multicast UDP în nucleu (primire pe grupul 224.0.0.251), care e nou.
   - **(b)** adresa scrisă de mână în setări: `imprimanta = "ipp://<nume-sau-adresă>/ipp/print"`. Setarea stă pe stick; în repo nu se pune nicio adresă.
6. **Programul `tiparire`:**
   - Comenzi: `tiparire gaseste`, `tiparire stare`, `tiparire <fisier> [--copii N] [--fata-verso] [--gri]`, `tiparire coada`, `tiparire anuleaza <nr>`.
   - Din Fișiere: butonul „Tipărește” (cu „Sigur?”, care arată imprimanta, paginile și formatul).
   - Pagină de ajutor.
7. **Siguranța:**
   - se trimite doar fișierul ales, doar la imprimanta aleasă;
   - `ipps` (TLS) când imprimanta îl are;
   - jurnalul tipăririlor e în `config/tiparire.txt`;
   - nimic nu pleacă automat.

## Fișiere
- Nou:
  - `user/src/ipp.rs`
  - `user/src/pwg.rs`
  - `user/src/bin/tiparire.rs`
  - `kernel/src/net/mdns.rs` (multicast)
  - `boot/initrd/ajutor/tiparire.txt`
  - `tools/before-tiparire.sh` / `tools/after-tiparire.sh`
- Schimbat:
  - `kernel/src/net/udp.rs` (grupul multicast)
  - `user/src/bin/files.rs` (butonul)
  - `user/src/bin/lansator.rs`

## Test (QEMU)
- **Imprimanta virtuală:** `ippeveprinter`, din pachetul `cups-ipp-utils`, deja instalat pe TUF. Rulează pe gazdă ca imprimantă de test, iar OS-ul o vede la 10.0.2.2:<port>. Folosim doar programul, nu și codul lui. Ea salvează fiecare lucrare primită într-un dosar.
- **Scenariul `tiparire`:**
  - `Get-Printer-Attributes` citit corect: formatele și starea;
  - un text de 2 pagini trimis ca PWG Raster; `after-tiparire.sh` verifică fișierul primit (antetul PWG, 2 pagini, 300 dpi) și îl transformă în PNG pentru o comparație;
  - un PDF trimis neatins, dacă imprimanta de test primește PDF: sumele SHA-256 sunt egale;
  - un JPEG trimis direct;
  - `Get-Jobs` arată lucrările, iar `Cancel-Job` pe una oprită merge.
- **Teste de unitate:** codarea IPP dus-întors; un pachet mDNS de răspuns, înregistrat de la o imprimantă reală, fără adrese reale (se înlocuiesc cu 192.0.2.x), care se citește corect.
- mDNS nu poate fi testat în QEMU cu rețeaua „user” (fără multicast). Se testează pe hardware, cu imprimanta reală.

## Riscuri
- **PDF-urile cu imagini, pe o imprimantă care nu primește PDF.** Fără un desenator PDF complet, ies doar cu text. Avertismentul spune asta înainte de tipărire.
- **Imprimante vechi, fără IPP Everywhere.** Doar PCL / PostScript de la producător; nu le suportăm în v1, iar `tiparire gaseste` spune asta clar.
- **Multicast în nucleu:** e partea nouă din rețea. Se face mic: un singur grup, doar primire pe portul 5353.

## Surse (doar standarde publice și idei)
RFC 8010, RFC 8011, PWG 5100.14, PWG 5102.4, RFC 6762, RFC 6763. `ippeveprinter` e folosit doar ca imprimantă de test. Nu citim și nu copiem cod CUPS.

## Întrebări pentru centru (în `raport.md`)
1. **Ce imprimantă are Adrian (marca și modelul)?** Dacă știe IPP Everywhere / AirPrint, merge fără nimic în plus. Dacă primește PDF, PDF-urile ies întregi.
2. **Ordinea în care se fac formatele:** text + poze întâi, PDF după? Propun asta, pentru că PDF-ul neatins merge doar dacă imprimanta îl primește.
3. **Găsirea imprimantei:** mDNS automat, sau ajunge adresa scrisă în setări? Propun ambele: întâi adresa în setări, apoi mDNS.
