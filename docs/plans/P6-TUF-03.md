# P6-TUF-03 — Panoul complet: butoanele (comenzi semnate) și chatul Kronos

> Sarcina: `laborator-tuf/SARCINA-03-panou-complet.md` din hub (Adrian, 5 dec 2026, 12:23: „Deocamdată e doar
> vizualizare”). Ramura `wip/tuf-panou-comenzi`, pornită din `wip/tuf-panou`. Sesiunea OS verifică și unește.
> Planul îl citește centrul înainte de cod. După aceea, 🟢 și 🟡 se fac fără alte aprobări; 🔴 rămâne blocat.

## Scop
- Butoanele din fila OS a panoului lucrează:
  - 🟢 se apasă și răspunsul apare în panou;
  - 🟡 cere „Sigur? Da / Nu” pe telefon;
  - 🔴 rămâne blocat.
- Chatul Kronos din fila Kronos răspunde, din OS-ul care rulează în QEMU pe TUF, pe procesor. Placa nu e atinsă niciodată.

## Ce există deja
- **Canalul rapid** (P6-TUF-01, pasul 3): OS-ul trimite starea, singur, cu `POST /os/stare` spre `panou.py`.
  - Semnătura e HMAC-SHA-256 cu cheia `<hub>/panou.cheie`.
  - Adresa e în `<hub>/panou.conf`.
  - Nimic nu se conectează în OS.
- **Poarta canalului viu** (`live.rs`, forma `cyber-live-1`): JSON exact, semnătura HMAC, numărul următor. Fiecare număr e scris în jurnal ÎNAINTE să ruleze, deci nu se repetă niciodată. Răspunsul are ecoul exact a ceea ce a primit.
- **Lista albă** (`auto::allowed`): comenzile 🟢, cele care doar citesc.
- **Catalogul panoului** (`tools/panou/catalog.json`): 26 de comenzi 🟢, 23 🟡, 11 🔴.

## Drumul unei comenzi (fără nimic nou care să intre în OS)
1. Adrian apasă un buton. Pagina trimite `POST /panou/comanda` la `panou.py`, doar pe ascultătorul paginii (Tailscale / localhost), nu pe cel pentru OS.
   - Cererea are antetul `X-Cyber-Panou: 1`, deci un formular de pe alt site nu o poate trimite.
   - Limită: cel mult 1 comandă pe secundă.
2. `panou.py` verifică dacă comanda e în catalog și ce nivel are:
   - 🔴 → refuz pe loc („blocat în v2”);
   - 🟡 → „Sigur? Da / Nu”. Serverul păstrează comanda 60 s, cu un jeton folosit o singură dată, și abia după „Da” o pune în coadă.
3. `panou.py` face fișierul `c-N` în forma `cyber-live-1`, semnat cu **o cheie nouă, separată: `panou-comenzi.cheie`**:
   - pe TUF, în `~/.config/cyber-panou/`, cu drepturi 600;
   - în OS, `<hub>/panou-comenzi.cheie`, citit doar de nucleu.
   - Nu e `live.cheie` (a centrului) și nici `panou.cheie` (prin ea OS-ul trimite starea, deci nu poate da comenzi).
4. **OS-ul își ia singur comenzile.** Firul `panou` care trimite starea întreabă, după fiecare stare, `POST /os/comenzi` cu „aștept nr N” (semnat cu `panou.cheie`). Primește cel mult o comandă.
5. Comanda trece prin **aceeași poartă** din `live.rs`, cu cheia panoului și jurnalul ei separat (`<hub>/panou-jurnal.txt`): numărul următor, scris înainte să ruleze, niciodată repetat. Apoi trece printr-o listă în nucleu:
   - **🟢** = `auto::allowed` (aceeași listă ca a buclei automate);
   - **🟡 v2** = o listă mică și exactă în cod, `PANOU_GALBEN`. Propun:
     - `ora <fus>`, `tastatura ro|us`;
     - `ping <nume>`, `host <nume>`;
     - `lucrare opreste <nume>`, `lucrare reia <nume>`;
     - `hub opreste`, `trimite`.
     Celelalte 🟡 (`run` cu orice program, `remote`, `fetch`, `http`, `desktop`, `exit`, `test tot`, `mod`, `usb …`, `disc`) rămân gri până le cere Adrian.
   - **🔴** = refuzat de OS, oricum ar veni („blocat în v2: placa, testele, repornirea rămân la centru și la paznic”).
   - Nucleul nu se bazează pe panou: verifică singur fiecare nivel.
6. **Cât placa e ocupată**, OS-ul de pe workstation nu ia nicio comandă: nici 🟢, pentru că o citire de registre în timpul unui test poate strica măsurătoarea. Placa e ocupată când `swap_refused` spune ocupat: `laborator-ocupat.txt` ≠ LIBER, `auto/teste.txt`, o versiune în încercare, sau o `lucrare` în curs. Răspunsul e „ocupat: test pe placă, revin după”. OS-ul din QEMU de pe TUF nu are placă, deci ia comenzi oricând.
7. Răspunsul `r-N`, cu ecoul și textul afișat (cel mult 16 KiB), merge înapoi prin `POST /os/raspuns`, semnat cu `panou.cheie`. Pagina îl primește pe loc, prin fluxul `text/event-stream` care există deja.
8. **Jurnalul panoului:** `~/.local/share/cyber-panou/jurnal-comenzi.txt`, câte un rând pe comandă: ora, nr, nivelul, textul, confirmat da/nu, rezultatul (OK / REFUZAT / ocupat / fără răspuns în 60 s). Pagina îl arată în fila Jurnale.

## Cât durează o comandă
| drum | de la apăsare la răspuns | când merge |
|---|---|---|
| canalul rapid, OS-ul din QEMU pe TUF | ~1–3 s + cât rulează comanda (OS-ul întreabă la fiecare 2 s) | oricând (e serviciu pe TUF) |
| canalul rapid, OS-ul de pe workstation | la fel, ~1–3 s | doar cât OS-ul e pornit, are `panou 2` în listă și placa e LIBERĂ |
| hub (canalul viu `live`, `os/live`) | ~10–30 s cât e deschisă o sesiune vie; altfel ~2 min (agentul) | rămâne al centrului: panoul nu scrie în hub |

**Ce merge acum:** canalul rapid cu OS-ul din QEMU pe TUF, oricând. Cu workstation-ul merge doar când OS-ul e pornit acolo și placa e liberă, adică rar. De aceea, în v2, butoanele lucrează implicit pe OS-ul din QEMU de pe TUF. Pagina arată mereu pe ce OS lucrează.

## Chatul Kronos (B)
- **Serviciul `cyber-os-qemu`** (`systemd --user`, pe TUF):
  - pornește OS-ul în QEMU (KVM, 8 fire, 4 GiB), fără ecran;
  - folosește un disc de lucru doar pentru el (`~/.local/share/cyber-panou/os/`), cu modelul și cele două chei;
  - la pornire, OS-ul rulează `panou 2` (starea + comenzile).
- **Calea mesajului:**
  1. Pagina trimite `POST /panou/kronos`, cu textul.
  2. `panou.py` îl pune în coadă ca fel nou `kronos`, semnat la fel ca o comandă.
  3. OS-ul rulează `run kronos --n <simboluri> <text>` pe procesor, cu modelul de pe discul de lucru.
  4. Răspunsul vine înapoi ca `r-N`.
  Fila Kronos arată istoricul sesiunii, „Kronos se gândește…” și timpul de răspuns.
- **Fără model încă:** se folosește un model mic de test, făcut pe TUF din codul nostru. Când vine #513 de la Adrian (Taildrop), se verifică SHA-256 (`66f734b3…5c5859`; rezervă #477) și abia apoi se pune pe discul de lucru. Modelul stă doar pe TUF, nimic în repo sau hub.
- `kronos` din chat nu are niciodată `--gpu`: nucleul refuză deja `--gpu` și `--conversatie` pe lista albă.

## Pași
1. Planul (acesta).
2. **🟢:**
   - în OS: `POST /os/comenzi` și `POST /os/raspuns` în firul `panou`, poarta cu cheia panoului și jurnalul ei, regula „ocupat”;
   - în `panou.py`: coada, semnarea, cheia nouă, jurnalul;
   - în pagină: butoanele 🟢 și răspunsul.
3. **🟡:** confirmarea „Sigur? Da / Nu” cu jeton de 60 s, plus `PANOU_GALBEN` în nucleu.
4. **Serviciul `cyber-os-qemu` și chatul**, cu modelul de test. Când vine #513: verificarea SHA-256 și mutarea pe discul de lucru.
5. Raportul „PANOU COMPLET — de văzut de Adrian”.

## Fișiere
- `kernel/src/shell/panou.rs`: comenzile, răspunsurile, ocupat.
- `kernel/src/shell/live.rs`: poarta, cu cheia și jurnalul date ca parametri.
- `tools/panou/panou.py`, `tools/panou/pagina/index.html`, `tools/panou/test_panou.py`, `tools/panou/cyber-os-qemu.service`.
- `docs/plans/P6-TUF-03.md`, `tools/panou/README.md`.

## Test
- **`test_panou.py`**, fără rețea:
  - semnătura comenzii;
  - 🔴 refuzat de server;
  - 🟡 fără „Da” nu intră în coadă, iar jetonul expiră la 60 s;
  - fără `X-Cyber-Panou`, cererea e refuzată;
  - jurnalul;
  - răspunsul ajunge la pagină.
- **Scenariul QEMU `panou`**, lărgit, cu serverul de test:
  - o comandă 🟢 rulează și răspunsul are ecoul;
  - una 🔴 e refuzată de OS chiar semnată corect;
  - una semnată cu `panou.cheie` sau `live.cheie`, nu cu `panou-comenzi.cheie`, e refuzată;
  - un număr repetat e refuzat;
  - cu `laborator-ocupat.txt` = OCUPAT nicio comandă nu rulează;
  - `kronos` cu modelul mic răspunde.
- **Pe TUF**: un buton 🟢 apăsat în browser, la lățimea de telefon, cu răspunsul afișat; chatul cu modelul de test.

## Riscuri
- **Cheia de comenzi** e o cheie nouă de păstrat. Stă doar pe TUF (600) și pe stick, la fel ca `live.cheie`. Dacă scapă, cineva poate da doar comenzi 🟢 / 🟡 din listele din nucleu, numai cât OS-ul ascultă, și niciodată în timpul unui test.
- **Kronos pe procesor e lent.** 64 de simboluri pot dura zeci de secunde. Pagina arată „se gândește” și timpul, cu limita de 120 s.
- **Panoul ascultă pe Tailscale.** Oricine are acces la rețeaua Tailscale a lui Adrian vede butoanele, iar 🟡 tot cere „Da”. Rămâne cum e acum: doar dispozitivele lui Adrian.

## Surse
- Planurile P6-TUF-01 și P6-TUF-02, `docs/LIVE.md` (forma `cyber-live-1`).
- Ideea vine din cozile de comenzi semnate și numerotate ale laboratoarelor de testare hardware, plus confirmarea în doi pași a aplicațiilor de telecomandă. Codul e scris de noi, de la zero.
