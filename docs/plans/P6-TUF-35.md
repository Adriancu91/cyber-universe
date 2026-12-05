# P6-TUF-35 — Sincronizarea fișierelor OS ↔ TUF (coada #33 a laboratorului TUF, O2) — PLAN

> Ramura `wip/tuf-sinc`, plecată din `wip/tuf-panou-comenzi`, pentru că folosește canalul rapid al panoului. Întâi
> planul. Codul începe după ce centrul îl citește, pentru că aici se scriu fișiere și pe TUF, nu doar în OS.

## Scop
Un singur dosar ales rămâne la fel pe stick (OS) și pe TUF.
- Pe stick: `/usb/sincron/`. Pe TUF: `~/CyberSync/`.
- Merge doar în rețeaua de acasă (sau OS-ul din QEMU de pe TUF), prin canalul rapid.
- Conflictele se arată; nu se rezolvă singure.
- **Nu se șterge nimic automat:** o ștergere de pe o parte se arată, iar pe cealaltă parte se face doar după un clic al lui Adrian.

## Ce există deja
- **Canalul rapid** (P6-TUF-01/03): OS-ul trimite singur `POST` spre `panou.py` (adresa din `<hub>/panou.conf`). Nimic nu se conectează în OS.
  - Semnătura e HMAC-SHA-256, cu chei ținute doar de nucleu.
  - Ascultătorul pentru OS e separat de cel al paginii.
- **În `crypto/`:** SHA-256, HMAC, ChaCha20-Poly1305. În nucleu: TCP, FAT32 cu scriere pe stickul marcat `cyber.rw`.

## Cum merge o rundă (OS-ul începe mereu)
1. **Lista.** OS-ul trimite `POST /os/sinc/lista`, cu dosarul lui: pentru fiecare fișier calea relativă, mărimea și SHA-256, plus **starea de bază**. Baza e suma fiecărui fișier la ultima rundă reușită și stă în `/usb/sincron/.sinc-stare`.
   - `panou.py` face aceeași listă pe TUF și compară pe trei căi (OS, TUF, baza):

   | OS față de bază | TUF față de bază | ce se face |
   |---|---|---|
   | schimbat | neschimbat | OS → TUF |
   | neschimbat | schimbat | TUF → OS |
   | schimbat | schimbat, altfel | **conflict**: nimic suprascris, apare în panou |
   | schimbat | schimbat la fel | doar baza se pune la zi |
   | șters | neschimbat | **„șters pe OS”**: nimic șters pe TUF; în panou, butoanele „Șterge și pe TUF” (🟡) / „Pune la loc pe OS” |
   | nou | lipsă | copiat pe partea cealaltă |
   | nou | nou, altfel | conflict |

2. **Mutările.**
   - `POST /os/sinc/ia`: OS-ul ia un fișier de pe TUF, în bucăți de cel mult 256 KiB.
   - `POST /os/sinc/trimite`: OS-ul trimite unul.

   Fiecare fișier:
   - se scrie întâi ca `.sinc-nou`;
   - se verifică cu SHA-256 de la un capăt la altul;
   - abia apoi ia numele adevărat, iar cel vechi se mută în coș (pe stick `/usb/.cos`; pe TUF `~/CyberSync/.sinc-cos/`). Nimic nu dispare.
3. **Baza** se scrie pe ambele părți abia la sfârșitul rundei. O rundă întreruptă se reia de la listă.
4. **Conflictele și ștergerile** apar în fila nouă „Sincronizare” din panou. Butoanele:
   - „Păstrează OS” / „Păstrează TUF”;
   - „Amândouă”: cel de pe TUF devine `nume (TUF).ext`;
   - „Șterge și pe cealaltă parte”.

   Alegerea se aplică la runda următoare. Un clic 🟡 („Sigur? Da / Nu”) e cerut pentru ștergeri și pentru „Păstrează X” când X suprascrie.

## Siguranța
- **Cheie nouă, separată:** `<hub>/sinc.cheie` în OS (citită doar de nucleu) și `~/.config/cyber-panou/sinc.cheie` pe TUF (600). Nu e nici `panou.cheie` (doar starea), nici `panou-comenzi.cheie`.
- **Conținutul fișierelor e criptat**, nu doar semnat: ChaCha20-Poly1305 cu cheia sincronizării și un nonce nou la fiecare cerere. În rețeaua de acasă canalul e HTTP simplu, deci fără criptare oricine din rețea ar vedea fișierele. Prin Tailscale ar fi criptat oricum, dar OS-ul de pe workstation nu are Tailscale.
- **Numerele cererilor** cresc și se scriu în jurnal: o cerere veche, repetată, e refuzată (ca la `live.rs`).
- **Doar rețeaua de acasă.** OS-ul refuză dacă adresa din `panou.conf` nu e privată: 10/8, 172.16/12, 192.168/16, 100.64/10 (Tailscale), 127/8 (QEMU pe TUF). `panou.py` primește `/os/sinc/*` doar pe ascultătorul pentru OS.
- **Căile:**
  - fără `..`, fără căi absolute, fără `\`;
  - numai în dosarul ales; pe TUF verificate cu `realpath`, iar legăturile simbolice nu se urmează niciodată;
  - fișierele `.sinc-*` și coșul nu se sincronizează.
- **Limite:** cel mult 64 MiB pe fișier, cel mult 2 000 de fișiere și 1 GiB pe rundă. Ce trece de limite se sare și apare în panou.
- **Placa:** pe workstation, nicio rundă cât placa e ocupată (aceeași regulă `busy` ca la comenzi), pentru că scrierea pe stick în timpul unui test poate strica măsurătoarea. OS-ul din QEMU pe TUF nu are placă.

## În OS
- Comanda `sinc` (shell): `sinc acum`, `sinc <minute>` (o rundă la N minute), `sinc opreste`, `sinc stare` (ultima rundă, câte s-au mutat, conflictele).
- Firul de lucru stă lângă firul `panou`, cu același drum. Fără program nou în `/bin`: cheia o folosește doar nucleul.

## Pe TUF (`panou.py`)
- `/os/sinc/lista`, `/os/sinc/ia`, `/os/sinc/trimite`, semnate și criptate.
- Dosarul și limitele vin din `~/.config/cyber-panou/sinc.conf`.
- Fila „Sincronizare” arată ultima rundă, ce s-a mutat, conflictele cu butoanele lor, ștergerile în așteptare și ce s-a sărit.

## Test
- **`test_panou.py`, fără rețea:**
  - comparația pe trei căi, toate rândurile din tabel;
  - căi rele (`..`, absolute, legătură simbolică) refuzate;
  - cererea repetată refuzată;
  - criptarea și semnătura;
  - limitele.
- **QEMU `sinc`** (OS-ul în QEMU, `panou.py` pe TUF cu un dosar temporar):
  - un fișier nou pe OS apare pe TUF;
  - unul schimbat pe TUF ajunge pe OS;
  - schimbat pe ambele părți: conflict, nimic suprascris;
  - șters pe OS: rămâne pe TUF și apare ca „șters pe OS”;
  - o semnătură greșită e refuzată;
  - un fișier prea mare e sărit;
  - o rundă întreruptă se reia corect.
- Captura filei „Sincronizare”.

## Riscuri
- **Viteza:** TCP-ul nostru pe rețeaua de acasă. Estimare: câțiva MB/s. Un dosar mare durează la prima rundă; rundele următoare mută doar ce s-a schimbat.
- **Ceasurile** nu contează: totul merge după SHA-256 și bază, nu după oră.
- **Stickul scos în mijlocul rundei:** fișierul `.sinc-nou` rămâne, iar runda următoare îl șterge și reia. Fișierul adevărat nu e atins până la verificare.

## Întrebări pentru centru
1. Dosarele implicite sunt `/usb/sincron/` și `~/CyberSync/`?
2. Criptarea conținutului cu ChaCha20-Poly1305 (propunerea mea), sau doar semnătura, ca la stare?
3. Ștergerea de pe cealaltă parte doar după clic 🟡 în panou: așa rămâne?

## Surse
Idei din documentația publică a uneltelor de sincronizare: comparația pe trei căi cu o stare de bază, ca la Unison și Syncthing (conflictele păstrate ca fișiere separate). Codul e al nostru.

## Răspunsurile centrului (5 dec, 14:39)
1. Da: `/usb/sincron/` și `~/CyberSync/`.
2. Criptat ChaCha20-Poly1305, cu cheie proprie (`sinc.cheie`); se mută în seiful #26 când seiful ajunge pe aceeași ramură.
3. Ștergerile trec pe partea cealaltă doar după clic 🟡 și ajung întâi în coș.

## Cum s-a făcut (abateri de la plan)
- **Baza stă doar pe TUF** (`~/.local/share/cyber-panou/sinc/baza.json`), nu și pe stick: compararea o face oricum
  `panou.py`. Un stick nou sau formatat nu poate șterge nimic: fișierele lipsă apar doar ca „șterse pe OS”.
- **Repetarea cererilor:** `lista` dă un jeton de rundă (15 min). Fiecare `trimite` / `ia` / `gata` are jetonul și un
  număr care crește. O `lista` repetată doar primește un plan nou, sigilat, deci nu strică nimic.
- **Forma pe fir:** corp = nonce (12) || text criptat || etichetă (16); textul = antet JSON pe un rând, „\n”, octeții
  fișierului; aad = `cyber-sinc-1 <cale>` (răspunsurile: `cyber-sinc-1 raspuns <cale>`, deci un răspuns nu poate fi
  trimis înapoi drept cerere); cheia AEAD = HMAC-SHA-256(sinc.cheie, `cyber-sinc-1 cheie`).
- **Coșul:** pe stick `/usb/.cos/sinc/<ora>/`, pe TUF `~/CyberSync/.sinc-cos/<ora>/`.
- Comanda `sinc` e 🔴 în catalogul panoului (scrie pe stick): se pornește din shell-ul OS-ului, nu din butoane.

## Fișiere
`kernel/src/shell/sinc.rs`, `tools/panou/sinc.py`, `tools/panou/panou.py`, `tools/panou/pagina/index.html`,
`tools/panou/test_sinc.py`, `tools/before-sinc.sh`, `tools/after-sinc.sh`, `tests/scenarios.txt` (`sinc`),
`tools/panou/os-qemu.sh` (face `sinc.cheie`).

## Stare
- **5 dec:** planul.
- **5 dec, după răspunsuri:** codul. `test_sinc.py` 10/10 (tabelul întreg, clicurile, căi rele, cheie greșită,
  cerere repetată, limite, legături simbolice, rundă întreruptă, repornirea panoului, cele două ascultătoare).
  QEMU `sinc` TRECUT (8 verificări + `after-sinc.sh`). Fila „Sincronizare” verificată în browser pe un panou de probă.
- **Pornire pe TUF:** după ce ramura intră în OS-ul din QEMU: `tools/panou/os-qemu.sh pregateste` (face
  `sinc.cheie` pe TUF și pe stick, plus `/sincron`), repornirea `cyber-panou`, apoi `sinc acum` în OS.
