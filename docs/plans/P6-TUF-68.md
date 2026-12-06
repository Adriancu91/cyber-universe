# P6-TUF-68 — Telecomanda OS-ului (remote desktop), de la zero (coada #65 a laboratorului TUF) — PLAN, de citit de centru înainte de cod

## Scop
Ecranul OS-ului, live, în panoul de pe TUF și pe telefon (prin Tailscale-ul TUF), apoi și cu mouse și tastatură:
„ca și cum ai fi la workstation”. OS-ul trimite el imaginea; nimic de la alții (fără VNC / RDP / noVNC), protocolul și
codul sunt ale noastre.

## Ce există deja (refolosit, nu copiat)
- **Consola text la distanță** (`kernel/src/net/remote.rs`, P6-49 / P6-54): TCP 2323, `CYBER-REMOTE 2`, X25519 + cheile
  derivate din cheia comună (HKDF), înregistrări ChaCha20-Poly1305 (`remote_crypto.rs`), pauză după chei greșite,
  oprire după 10, o sesiune o dată, jurnal. Clientul Python fără nimic instalat: `tools/remote-client.py`.
- **Captura ecranului** în nucleu (`ui::capture`, P6-TUF-18) și codorul PNG nostru (`user/src/png_fa.rs::encode`).
- **Tastele și mouse-ul injectate** deja de teste (`drivers::keyboard::push_key`; mouse-ul are coada lui).
- **Panoul de pe TUF** (`tools/panou/panou.py`): pagina pe Tailscale, starea OS-ului primită pe 8766 doar din rețeaua
  de acasă, butoanele cu cheia lor separată (`panou-comenzi.cheie`), fila „Aplicații” cu capturi (P6-TUF-43).

## Cum merge (propunere)
```
OS (workstation sau QEMU)  ── TCP 2324, criptat ──>  panoul de pe TUF  ── HTTP pe Tailscale ──>  navigator / telefon
   ecranul în plăci 64×64        (TUF se conectează la OS,              fila „Ecran OS”: <canvas>, plăcile
   doar plăcile schimbate         ca la consola text)                     desenate pe măsură ce vin
```
- **Serviciul `telecomanda` în OS** ascultă pe **2324** (alt port, altă cheie decât consola text: `telecomanda.cheie`,
  pe stick, niciodată în repo). Același schimb de chei și aceleași înregistrări ca `remote_crypto.rs`, cu un salut
  propriu (`CYBER-ECRAN 1`), ca o cheie a consolei să nu deschidă ecranul și invers.
- **Doar din rețeaua de acasă**: lista albă de adrese a consolei (TUF), nimic pe Internet; telefonul vede ecranul
  doar prin panoul de pe TUF (Tailscale), nu direct.
- **Imaginea**: ecranul împărțit în plăci de 64×64; la fiecare cadru (implicit cel mult 5 pe secundă) OS-ul compară
  fiecare placă cu cea trimisă înainte (o sumă pe placă) și trimite doar plăcile schimbate, fiecare ca PNG mic
  (`png_fa`) — navigatorul le decodează singur, fără cod în plus. Cadrul are un număr; la conectare se trimite tot
  ecranul. Dacă TUF nu ține pasul, OS-ul sare cadre (trimite doar starea cea mai nouă), nu pune în coadă.
- **Pe TUF** (`panou.py`, un fir nou): se conectează la OS doar cât fila „Ecran OS” e deschisă de cineva, păstrează
  ultimul ecran întreg și îl dă paginii (`GET /ecran.png` la intrare, apoi plăcile noi prin fluxul `evenimente` sau o
  cerere lungă `GET /ecran/placi?dupa=N`). Pagina: `<canvas>` care se potrivește pe telefon, ora ultimului cadru,
  „vizualizare” / „control” scris mare.

## Pași (fiecare cu testul lui)
1. **Plăcile și codarea, nativ** (`user/src/ecran.rs`, pur): împărțirea, sumele, alegerea plăcilor schimbate, mesajul
   de cadru. Test pe TUF: 200 de perechi de ecrane aleatoare → ecranul refăcut din plăci e identic cu al doilea.
2. **Serviciul în OS, doar vizualizare**: `telecomanda porneste|opreste|stare` (în shell, ca `remote`), pornire
   automată doar dacă există `telecomanda.porneste` lângă cheie (ca la consolă). Test QEMU `telecomanda`: un client de
   test Python (`tools/telecomanda-client.py`, aceeași criptografie ca `remote-client.py`) se conectează, primește
   ecranul întreg + plăcile după ce testul deschide o fereastră, și imaginea refăcută e identică cu captura OS-ului;
   cheie greșită → `GRESIT`, pauză, oprire după 10; altă adresă decât cea permisă → refuz.
3. **Fila „Ecran OS” în panou**: TUF ca și client, imaginea în navigator. Test: `test_panou.py` cu un OS de imitație +
   capturi văzute în navigator pe TUF.
4. **Mouse și tastatură** (🟡, după răspunsul centrului): mesaje `tasta` / `mouse` de la client, injectate în cozile
   nucleului ca de la tastatura adevărată. **Cheie separată** (`telecomanda-control.cheie`), și **confirmarea lui
   Adrian la prima conectare a unui dispozitiv**: pe ecranul OS-ului apare „Dispozitivul <nume> vrea să controleze
   calculatorul. Enter = da, Esc = nu”; dispozitivele aprobate se țin pe stick (`telecomanda-dispozitive.txt`, doar
   amprenta cheii lor publice, ce poate fi șters oricând). Fără confirmare locală nimic nu se apasă.
5. **Blocat cât placa e ocupată**: cât rulează un test de placă sau o antrenare Kronos, intrarea e refuzată (doar
   vizualizare), cu mesajul „placa e ocupată de test / antrenare” în pagină; și cadrele scad la 1 pe secundă, ca să nu
   ia procesor testului.
6. **Pe telefon**: atingere = clic, tastatura telefonului = taste, gest de mărire; ajutor `telecomanda.txt`.

## Ce NU face
- Nu iese pe Internet direct și nu deschide porturi în router; nu trece prin servere străine.
- Nu trimite sunet sau fișiere (pentru fișiere există sincronizarea, P6-TUF-35).
- Nu pornește singur pe workstation: doar cu fișierul `telecomanda.porneste` pus de Adrian.

## Întrebări pentru centru
1. **Portul 2324 și cheia separată `telecomanda.cheie`** (alta decât `remote.cheie`) — de acord? Cine o pune pe
   stick: Adrian, ca pe celelalte chei?
2. **Controlul (pasul 4)**: doar din panoul de pe TUF (navigator pe TUF și telefon prin Tailscale-ul TUF), cu
   confirmare pe ecranul OS-ului la primul dispozitiv — e suficient, sau vreți și o parolă la fiecare sesiune?
3. **Ce înseamnă „placa e ocupată”** pentru pasul 5: un test de placă în curs (`ciclu-auto`) și antrenarea Kronos —
   și pe workstation în Windows (atunci OS-ul nici nu rulează), deci regula e doar pentru OS-ul pornit pe
   workstation. De acord?
4. **Pe workstation sau doar în QEMU întâi?** Propun: pașii 1–3 testați doar în QEMU pe TUF; pe workstation numai
   după ce centrul vede filele în navigator.

## Riscuri
- Ecran mare (2560×1440 pe workstation) = multe plăci la o schimbare mare; de aceea cel mult 5 cadre/s, sărirea
  cadrelor vechi și PNG-ul pe plăci (fundalurile uniforme se comprimă foarte bine).
- O cheie scăpată ar da vedere asupra ecranului: cheie separată, doar rețeaua de acasă, jurnal la fiecare conectare,
  oprire după chei greșite (ca la consolă).
- Injectarea tastelor e puternică: de aceea e pasul separat, cu cheie separată, confirmare locală și blocat cât placa
  lucrează.

## Fișiere (când se face)
`user/src/ecran.rs`, `kernel/src/net/telecomanda.rs` (+ shell), `tools/telecomanda-client.py`,
`tools/panou/{panou.py,pagina/index.html,test_panou.py}`, `boot/initrd/ajutor/telecomanda.txt`, scenariul `telecomanda`.

## Surse
Ideea de „plăci schimbate trimise ca imagini” e veche și publică (protocoalele de ecran la distanță în general;
RFC 6143 descrie un astfel de protocol — citit doar ca idee de împărțire în dreptunghiuri, nu folosit). Criptografia:
cea a consolei noastre (RFC 7748, 8439, 5869). Fără cod copiat.
