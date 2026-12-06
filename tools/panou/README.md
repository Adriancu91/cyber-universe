# Panoul live (P6-TUF-01)

O pagină în browser (pe laptopul TUF sau pe telefon, prin Tailscale) care arată ce face Cyber Universe OS.
Planul: `docs/plans/P6-TUF-01.md`. Comenzile C-179 („panou”) și C-181 (varianta A) din hub.

## Ce face (pasul 2: doar citire, din hub)
- `panou.py` citește din Cyber Hub la ~60 s, cu cereri condiționate (ETag; un fișier neschimbat nu costă nimic):
  `live/os-agent.md` (agentul de bord), `placa/COADA.md` (coada plăcii), `live/<sesiunea cea mai nouă>/puls.json` și
  `live/telefon/stare.md` (ramura `os/live`).
- Pagina (`pagina/index.html`) cere `/stare.json` la 30 s și arată cartonașe: Acum, Memorie și temperatură, Placa — coada,
  Jurnalul sistemului, Sesiunea vie, Starea pentru telefon. Fiecare cartonaș are vârsta datelor. Dacă agentul și pulsul
  tac peste 5 minute, pastila de sus devine roșie: „OS-ul nu mai trimite”.
- Adresele IP și MAC din textele OS-ului sunt ascunse (`…`) înainte de afișare.
- Doar citire: nu scrie nimic nicăieri (comenzile au venit abia în P6-TUF-03, mai jos).

## v1 (P6-TUF-02): file, stare live, telecomanda, catalogul
- File: **Acum · Placa · Kronos · OS · Aplicații și unelte · Jurnale** (fila aleasă rămâne în adresă, ex. `#placa`).
  Paleta sci-fi din SARCINA-02 și o singură coloană pe telefon.
- **Banda de stare e doar despre workstation** (WINDOWS · LIBER / TEST OS PE PLACĂ / WINDOWS · KRONOS / OS PORNIT PE
  WORKSTATION) și e **dedusă** din rândurile centrului de la sfârșitul `placa/COADA.md`, din rapoartele `ciclu-auto-*` de
  azi (`rezultate/os-automat/<azi>/`; câte unul la sfârșitul fiecărui rând, 3 rânduri pe test) și din starea live a
  executantului Kronos (`live/kronos.json` pe ramura `kronos/live`, proaspătă de cel mult 5 min). Arată mereu de unde a
  dedus. **OS-ul din QEMU de pe TUF** (stările lui vin de la 127.0.0.1) are sursa lui, `os_qemu`, și un cartonaș mov
  separat („TUF · OS de test în QEMU”); nu schimbă niciodată banda sau pastila workstation-ului. Fiecare cartonaș spune
  în titlu despre ce calculator e (centrul, 5 dec 18:53).
- Recordul (cel mai nou „record N (P %)” al centrului) e mereu sus. Kronos: `stare/kronos.md`; chatul e închis până la
  aprobarea planului.
- **Telecomanda** (fila OS) și **catalogul** (fila Aplicații) vin din `catalog.json`. În v1 niciun buton nu trimite nimic.
  `test_panou.py` verifică două lucruri: că orice comandă din `help` e în catalog și că orice comandă 🟢 e pe lista albă din
  `auto.rs`.

## Pasul 3: starea trimisă direct de OS
- În OS: `panou 5` (vezi `docs/LIVE.md`, „Panoul live”) trimite starea la 5 s, semnată cu `panou.cheie`.
- Pe TUF: `python3 tools/panou/panou.py --adresa-os <adresa TUF de acasă> --cheie ~/.config/cyber-panou/panou.cheie`
  primește stările pe portul 8766, doar `POST /os/stare` (pe acea adresă nu se dă nici pagina, nici starea).
- Pagina primește noutățile pe loc prin `/evenimente` (text/event-stream, scris de noi) și apare cartonașul
  „Direct de la OS (la câteva secunde)” cu temperatura, memoria, tabloul plăcii și jurnalul.
- Proba în QEMU: `CYBER_NET=1 tools/test.sh panou` (serverul în modul `--test-os`, pornit de `tools/before-panou.sh`).

## Panoul complet (P6-TUF-03): butoanele și chatul Kronos
Planul: `docs/plans/P6-TUF-03.md`.
- **Butoanele** din fila OS lucrează pe OS-ul din QEMU de pe TUF (pagina arată mereu pe ce OS):
  - 🟢 rulează pe loc;
  - 🟡 doar lista mică v2 (`ora`, `tastatura ro|us`, `ping`, `host`, `lucrare opreste|reia`, `hub opreste`, `trimite`)
    și doar după „Sigur? Da”, cu un jeton de 60 s;
  - 🔴 și celelalte 🟡 sunt gri („blocat în v2”).
- **Drumul:** pagina → `POST /panou/comanda` (antetul `X-Cyber-Panou: 1`, cel mult 1/s) → coada din `panou.py`.
  OS-ul își ia singur comanda (`POST /os/comenzi`, după fiecare stare) și trimite răspunsul (`POST /os/raspuns`).
  Comanda e semnată cu cheia separată `panou-comenzi.cheie` și trece prin poarta canalului viu din nucleu, cu jurnalul
  `panou-jurnal.txt`. Nucleul verifică singur nivelul și refuză tot când placa e ocupată.
- **Jurnalul** comenzilor: `~/.local/share/cyber-panou/jurnal-comenzi.txt`.
- **Chatul Kronos** (fila Kronos): `run kronos --n 48 --fara-ecran --intreaba <text>`, pe procesor, în OS-ul din QEMU.
  Fără `--gpu`, deci placa nu e atinsă.
- **OS-ul din QEMU:** `os-qemu.sh pregateste <iso>` face cheile (600) și discul de lucru;
  `os-qemu.sh model <fișier> <sha256>` pune modelul, doar după ce suma se potrivește;
  `cyber-os-qemu.service` îl pornește la fiecare pornire a TUF.
  Modelul stă doar în `~/.local/share/cyber-panou/os/`, niciodată în repo sau hub.
- **Probă:**
  - `test_panou.py` (clasa `Buttons`);
  - `CYBER_NET=1 tools/test.sh panou`: 🟢 rulat, 🔴 refuzat de OS, cheie greșită, număr repetat, „ocupat”.
- **Surse:** cozile de comenzi semnate și numerotate ale laboratoarelor de test hardware și confirmarea în doi pași a
  aplicațiilor de telecomandă. Doar ideea, codul e scris de noi.

## Fila Jurnale (P6-TUF-37)

- Serverul păstrează **tot istoricul jurnalului OS-ului**: fiecare stare aduce doar ultimele ~20 de rânduri, deci
  rândurile care se suprapun cu cele deja păstrate se sar (fiecare rând apare o singură dată). Ultimele 5000 de rânduri
  stau în memorie și în `~/.local/share/cyber-panou/jurnal-os.txt` (tăiat înapoi la 5000 de rânduri peste 2 MiB),
  deci o repornire a panoului nu pierde istoricul.
- `GET /jurnal.json?sursa=os|comenzi&nivel=toate|avertismente|erori&modul=&cauta=&n=` — rândurile filtrate (cel mult
  2000), totalul și lista modulelor; `GET /jurnal.txt?…` — aceleași rânduri ca fișier de descărcat. Adresele IP/MAC
  sunt ascunse în ambele.
- Pagina: sursa (jurnalul OS-ului sau butoanele panoului), nivelul, modulul, căutare după cuvinte (toate trebuie să
  apară), butonul **Descarcă**; avertismentele galbene, erorile roșii. La butoane, un refuz sau o comandă fără
  răspuns contează ca eroare.

## Conversația cu Kronos (P6-TUF-39)

Chatul se păstrează pe TUF în `~/.local/share/cyber-panou/kronos-istoric.jsonl` (doar pe acest laptop) și rămâne după o
repornire a panoului. Butonul „Șterge conversația” cere „Sigur?” și șterge fișierul.

## Notificările (P6-TUF-38)

Clopoțelul din antet: record nou, test pe placă terminat, OS-ul oprit / pornit, laboratorul TUF tăcut peste 3 ore.
Doar în pagină (nimic nu pleacă din TUF). Serverul le găsește la fiecare citire a hub-ului și le ține în
`~/.local/share/cyber-panou/notificari.json` (ultimele 50).

## Exportul comenzilor și al notificărilor (P6-TUF-58)

Un fișier text de păstrat, cu jurnalul butoanelor și / sau notificările, cele vechi primele, fără adrese:
- în pagină: în clopoțel „Descarcă toate notificările”, în fila Jurnale „Export comenzi + notificări”
  (`/export.txt?ce=toate|comenzi|notificari`);
- pe TUF, din terminal: `python3 tools/panou/panou.py --exporta ~/panou-export.txt [--ce comenzi|notificari]`.
Merge și când butoanele sunt oprite (jurnalul vechi rămâne în fișierul lui).

## Sincronizarea (P6-TUF-35)

`sinc.py`: jumătatea de pe TUF a sincronizării `/usb/sincron` (OS) ↔ `~/CyberSync` (TUF). Pornește doar cu
`~/.config/cyber-panou/sinc.cheie` (o face `os-qemu.sh pregateste`). Primește `POST /os/sinc/*` doar pe ascultătorul
pentru OS; clicurile din fila „Sincronizare” vin pe `POST /panou/sinc` (antetul `X-Cyber-Panou`). Conflictele și
ștergerile așteaptă un clic; „Păstrează OS / TUF” și „Șterge” cer întâi „Sigur?”. Nimic nu se pierde: coșul e
`~/CyberSync/.sinc-cos/`. Teste: `python3 tools/panou/test_sinc.py`. Detalii: `docs/plans/P6-TUF-35.md`.

## Pornește și arată (P6-TUF-43)
Fila „Aplicații și unelte” are cardul „Pornește și arată”: un buton pentru fiecare aplicație din lista `arata` a
catalogului (aceeași ca `APPS` din `kernel/src/shell/arata.rs`). Clicul trimite `arata <nume>`. OS-ul pornește
aplicația, face captura ecranului cu `/bin/captura`, o închide și trimite PNG-ul semnat la `POST /os/captura`.
Panoul păstrează ultima captură a fiecărei aplicații în `~/.local/share/cyber-panou/capturi/`, iar pagina o ia de la
`/captura/<nume>.png`. Plan: `docs/plans/P6-TUF-43.md`.

## Copii de rezervă pe TUF (P6-TUF-41 treapta 3)
- **Cum ajung:** fiecare copie făcută de OS (`copii acum` sau cea programată) vine și aici, fără seif:
  - bucăți de 1 MiB la `POST /os/copii/bucata`, apoi `POST /os/copii/gata`;
  - totul e semnat cu o cheie derivată din `copii.cheie`, care e alta decât cheile panoului și ale sincronizării.
- **Ce verifică panoul:** deschide copia, verifică fiecare fișier cu sumele din `CUPRINS.txt` și refuză seiful și lista neagră. Abia apoi o păstrează în `~/CyberCopii/`, ca pe stick: 7, plus una pe săptămână timp de 4 săptămâni; restul merge în `~/CyberCopii/.cos/`.
- **Proba săptămânală:** o dată pe săptămână, cea mai nouă copie se verifică din nou. Dacă pică, apare o notificare.
- **Unde se vede:** fila „Sincronizare și copii”.
- **Cheia:** `~/.config/cyber-panou/copii.cheie`, făcută de `os-qemu.sh pregateste`.
- **Deschiderea pe orice calculator:** `tools/copii-deschide.py <copie> <cheie>`.
- **Teste:** `test_copii.py` și scenariul QEMU `copii-tuf`.

## Sănătatea OS-ului la pornire (P6-TUF-47)
- **Ce trimite OS-ul:** o dată la fiecare pornire, după prima stare primită, raportul `sanatate` (disc, stick, memorie, rețea, ceas, temperatură, căderi, erori din jurnal, servicii oprite); fiecare rând e „bun”, „atenție” sau „rău”.
- **Cum ajunge:** `POST /os/sanatate`, semnat cu aceeași cheie ca stările (`panou.cheie`), peste `cyber-sanatate-1\n` + corp.
- **Unde se vede:** fila „Acum”, cardul „Sănătatea OS-ului la pornire”, plus pornirile de dinainte; un rând „rău” dă o notificare.
- **Unde se ține:** `~/.local/share/cyber-panou/sanatate.json` (ultimul raport și câte o linie pentru ultimele 30 de porniri).
- **Teste:** `test_sanatate.py` și scenariul QEMU `sanatate`.

## Raportul uneltelor (P6-TUF-67)
`unelte.py` face, o dată pe săptămână (duminică 03:00, `cyber-unelte.timer`), raportul fiecărui rând din coada
laboratorului: plan, ramură, în `main` sau nu, scenariile QEMU ale rândului și dacă trec. Testele rulează într-un
worktree separat (`~/.cache/cyber-unelte/lucru`). Rezultatul, `~/.local/share/cyber-panou/unelte.json`, îl arată fila
„Unelte (raport)” (prin `GET /unelte.json`). De mână: `python3 unelte.py --text` (fără rulare, ~8 s) sau
`python3 unelte.py --ruleaza [--doar 15,56]`.

## Starea reală a aplicațiilor (P6-TUF-70)
Fila „Aplicații” pune lângă fiecare unealtă trei pastile:
- codul: „în main” / „doar pe ramură”;
- testele QEMU din `unelte.json`;
- hardware-ul adevărat: rândurile `unelte: <nume>: OK|PICA` scrise de `test-unelte` (P6-TUF-69) în rapoartele
  `ciclu-auto` ale unui test de placă.

## Siguranță
- Ascultă **doar pe adresa Tailscale a TUF** (aflată la pornire cu `tailscale ip -4`) și pe `127.0.0.1` (doar laptopul
  însuși; `--fara-local` o oprește); refuză `0.0.0.0`. Rețeaua de acasă
  și internetul nu-l văd.
- Token-ul GitHub e cel pe care `gh` îl ține deja pe TUF (`gh auth token`), doar în memorie; nu e scris în niciun fișier.
- Pagina pune datele numai ca text (`textContent`), deci un text venit din OS nu poate deveni cod în pagină; antete
  `Content-Security-Policy`, `no-store`, `nosniff`.

## Pornire pe TUF
```
python3 tools/panou/panou.py            # ascultă pe adresa Tailscale și pe 127.0.0.1, portul 8765
python3 tools/panou/panou.py --o-data   # o singură citire, tipărește starea (verificare)
```
Pe TUF însuși: **`http://127.0.0.1:8765/`** (nu `tuf:8765`: pe laptop numele `tuf` duce la 127.0.1.1, unde nu ascultă
nimic, iar un Firefox cu VPN / DNS propriu nu întreabă Tailscale).
Pe telefon (aplicația Tailscale pornită, același cont): `http://<adresa Tailscale a TUF>:8765/` (adresa o primește Adrian
în chat, nu stă în repo), sau `http://tuf:8765/` dacă MagicDNS e pornit în Tailscale.
Pornire singură la fiecare pornire a laptopului (Adrian: „da”, 5 dec): `cyber-panou.service`, serviciu de utilizator
(pașii de instalare în capul fișierului), cu `loginctl enable-linger`, deci pornește la boot, înainte de logare. Rulează
dintr-o copie (`~/.local/share/cyber-panou`), nu din copia de lucru. Până la logare token-ul `gh` e încuiat: panoul
pornește oricum, iar hub-ul se citește de la prima citire de după logare.
- oprit: `systemctl --user stop cyber-panou` · pornit: `systemctl --user start cyber-panou`
- fără pornire la boot: `systemctl --user disable cyber-panou` · starea și jurnalul: `systemctl --user status cyber-panou`,
  `journalctl --user -u cyber-panou`

## Test
`python3 test_unelte.py` (raportul uneltelor, pe un depozit git mic făcut în test).
`python3 tools/panou/test_panou.py` — fără rețea, pe datele inventate din `test-date/` (adrese din intervalele de
documentație 192.0.2.0/24 și un MAC local): cititorii, vârsta / tăcerea, ascunderea adreselor, fișiere stricate sau lipsă,
serverul HTTP (pagina, `/stare.json`, 404, antete) și refuzul lui `0.0.0.0`; pasul 3: semnătura (același vector ca în
nucleu), numerele (409), repornirea OS-ului, forma (400), limita (410), adresa de acasă care primește doar stări, fluxul live.

## Depinde de
Python 3 (doar biblioteca standard, fără pachete `pip`), `gh` autentificat, `tailscale` pe TUF.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Panourile de stare ale fermelor de test hardware (cartonașe, vârsta datelor, roșu la tăcere); System Monitor din Ubuntu
(ideea #6 din `laborator-tuf/idei-ubuntu.md`, doar ca afișare); API-ul public „contents” al GitHub (documentația GitHub).

## Profilul utilizatorului (P6-TUF-74, coada #73)
Pulsul sesiunii live a OS-ului (`puls.json`) are câmpul `profil: {nume, culoare}` (sau `null` când profilul din OS spune
„Nume în panou: nu”). Panoul îl arată în antet: un cerc cu inițialele pe culoarea aleasă, lângă nume. Poza nu pleacă
niciodată din OS. Culorile sunt aceleași ca în `user/src/profil.rs`; o culoare necunoscută devine „albastru”, numele
se taie la 32 de caractere. Test: `test_puls_profile`.

## Viteza pasului în timp (P6-TUF-79, coada #78)

Fila **Placa** are graficul vitezei pasului de antrenare (simboluri/s) în timp:
- un punct pentru fiecare dosar `rezultate/<data>-…/REZULTAT.md`: cea mai mare valoare din tabelele care au o coloană
  `simb/s` (sau `simboluri/s`) și una despre pas; celelalte tabele (milisecunde de inferență, produse pe procesor) nu se iau;
- linia în trepte „cel mai bun până atunci”; liniile punctate: recordul oficial și reperul Windows din `placa/record.json`;
- trecând cu mouse-ul peste un punct apar data, dosarul, viteza, procentul față de Windows și rândul; sub grafic, același
  lucru ca tabel.
Dosarele se citesc o dată la 30 de minute: doar cele noi și cele din ultimele 2 zile (un rezultat poate primi o secțiune
mai târziu). Ce s-a citit stă în `~/.local/share/cyber-panou/viteze.json`, ca o repornire să nu ceară iar ~200 de fișiere.
Test: `test_panou.py` (`SpeedHistory`: tabelele, memoria pe disc, sursa `viteze`).

## Telefon ↔ OS (P6-TUF-83, coada #82 = A1)
`telefon.py` adaugă în fila „Sincronizare, telefon și copii” cardul **Telefon ↔ OS**. Se deschide de pe telefon, prin Tailscale, ca restul panoului.

**De la telefon spre OS**
- Butonul „Trimite în OS” face `POST /panou/telefon/trimite`, cu antetul `X-Cyber-Panou: 1`, numele în `X-Cyber-Nume` și fișierul în corp.
- Fișierul ajunge **doar** în `~/CyberSync/primite/`. Sincronizarea existentă (P6-TUF-35, criptată, pornită de OS) îl duce pe stick, în `/usb/sincron/primite/`.
- **Limite:** cel mult 25 MB pe fișier și 500 MB în tot dosarul.
- **Numele:** se păstrează doar ultima parte, curățată (fără căi, fără nume ascunse, fără caractere de control). Dacă numele există deja, primește „ (2)”, „ (3)” și așa mai departe; nimic nu se suprascrie.
- **Scrierea:** fișierul se scrie întâi întreg, sub un nume `.sinc-…` pe care sincronizarea îl sare, și abia apoi primește numele adevărat.
- **Nimic nu se rulează:** fișierul nu primește niciodată drept de executare. Nici panoul, nici OS-ul nu-l rulează. Un nume care arată a program apare marcat „pare un program”.
- Fără sincronizare (lipsește `sinc.cheie`), trimiterea e refuzată, pentru că fișierul n-ar ajunge în OS.
- Ruta nu există pe ascultătorul OS-ului; e doar pe cel Tailscale.

**De la OS spre telefon**
- Ce pune OS-ul în `/usb/sincron/trimise/` ajunge în `~/CyberSync/trimise/`.
- Telefonul îl ia de la `GET /telefon/fisier/<nume>`. Fișierul vine mereu ca descărcare, niciodată deschis în pagină.
- Nu se dau fișierele ascunse, legăturile sau căile din afara dosarului.

**Jurnal:** fiecare fișier primit intră în notificările panoului.

**Test:** `python3 -m unittest test_telefon` are 6 teste: numele, limitele, fără suprascriere, fără drept de executare, rutele, antetul cerut, descărcarea.
