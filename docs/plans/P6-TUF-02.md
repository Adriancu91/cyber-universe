# P6-TUF-02 — Panoul v1: aspect, file, stare live în teste / antrenări, chat Kronos, telecomanda OS, catalogul

> Sarcina: `laborator-tuf/SARCINA-02-panou-v1.md` din hub (Adrian, 5 dec 2026 08:40). Se continuă P6-TUF-01, pe aceeași ramură
> `wip/tuf-panou`; sesiunea OS verifică și unește. Partea de chat cu Kronos (§3) e **doar plan** până o citesc centrul și
> supraveghetorul Kronos.

## Scop
Panoul de pe TUF trebuie să arate bine și să fie organizat pe file: **Acum · Placa · Kronos · OS · Aplicații și unelte · Jurnale**.
Pe telefon e o singură coloană.
- Arată **live** ce face placa: liberă, test OS sau antrenare Kronos.
- Are un loc pentru chatul cu Kronos.
- Are telecomanda OS-ului, cu toate funcțiile pe categorii și semnele 🟢 / 🟡 / 🔴, și catalogul aplicațiilor și uneltelor.
- Nimic din panou nu pornește, nu oprește și nu schimbă testele sau antrenările.

## Pași
1. **Planul** (acesta).
2. **Aspectul și filele.** Paleta din sarcină (`#060B1A`, `#0D1A36`, `#22D3EE`, `#3B82F6`, `#F5B942`, `#E6F1FF`, `#7C8BA8`), fără
   roz, cu un meniu de file sus (pe telefon, o bandă care se derulează). Rămâne o singură pagină HTML scrisă de noi, fără
   cadre, cu filele în același fișier. Fila aleasă se ține minte în adresă (`#placa`), ca un semn de carte.
3. **Stare live pe placă** (filele „Acum” și „Placa”), cu sursele noi citite de server (tot cu ETag, la 60 s):
   - **Rândurile centrului** de la sfârșitul `placa/COADA.md` (`- HH:MM, D dec (centru): …`): ultimele 8, cele mai noi
     primele. Tabelul vechi de sus e restrâns jos. *(Cerut de centru la 08:37.)*
   - **Ultimele rapoarte ale OS-ului de azi**, din `rezultate/os-automat/<azi>/`:
     - cel mai nou `ciclu-auto-*.txt`, din care se iau ora, linia „in lucru”, `REZULTAT …`, `-- gata in N ms` (lipsa ei = încă
       rulează) și rândurile cu `simboluri/s`;
     - cel mai nou `gpu-jurnal-N`, doar numele.
   - **Recordul:** cel mai nou „record N (P %)” din rândurile centrului.
   - **Kronos:** secțiunile „Acum” și „Urmează” din `stare/kronos.md`.
   - **Banda mare de stare: LIBER / TEST OS / ANTRENARE KRONOS / OS PORNIT.** E **dedusă** după reguli scrise în cod și arată
     mereu rândul din care a dedus-o, ca Adrian să vadă de ce:
     - un `ciclu-auto` de azi fără `-- gata`, mai nou de 2 h → **TEST OS**;
     - altfel, cel mai nou rând al centrului (mai nou de 3 h) care pune Kronos pe placă → **ANTRENARE KRONOS**;
     - altfel, OS-ul trimite (agentul sau canalul rapid) → **OS PORNIT**;
     - altfel → **LIBER**.
     Estimarea „cât mai e” se ia din durata din tabelul cozii, dacă există.
   - **Ce lipsește și se cere centrului:** pentru antrenarea Kronos nu există în hub nimic live (minutul / pasul, pierderea,
     memoria și temperatura plăcii). Cererea: un fișier mic `live/kronos.json`, rescris de executant la ~1 min.
4. **Fila OS — telecomanda.** Lista tuturor comenzilor OS-ului (din ajutorul shell-ului, `help`), pe categorii: **Sistem ·
   Placă video · Rețea · Fișiere și stick · Actualizări · Teste · Agent și hub**. Fiecare are numele, o propoziție și semnul:
   - 🟢 = doar citire (lista albă din `auto.rs`);
   - 🟡 = schimbă ceva;
   - 🔴 = atinge placa / testele / repornește.
   **În v1 niciun buton nu trimite nimic.** Și pentru 🟢 drumul spre OS trebuie semnat (P6-TUF-03), deci în v1 butoanele 🟢
   arată doar ce face comanda și unde se vede rezultatul în panou; 🟡 / 🔴 sunt gri, cu „după P6-TUF-03”. Lista stă într-un
   fișier în repo, `tools/panou/catalog.json`, ținut la zi cu fiecare comandă nouă. Un test verifică două lucruri:
   - fiecare comandă din `help` e în catalog;
   - fiecare comandă 🟢 e pe lista albă.
5. **Fila „Aplicații și unelte”.** Catalogul programelor din `/bin` (`user/src/bin`) și al uneltelor din
   `laborator-tuf/COADA-UNELTE.md`, pe categorii (**Fișiere · Sistem · Rețea · Birou · Dezvoltare · Kronos**), cu starea:
   gata / în lucru / plănuit. Doar afișare. Sursa e tot `catalog.json`.
6. **Fila „Jurnale”.** Jurnalul sistemului (din agent și din canalul rapid), ultimele rânduri ale centrului și numele
   ultimelor rapoarte. Doar citire; vizualizatorul adevărat de jurnale e unealta #3 din coadă.
7. **Fila „Kronos”:** starea din `stare/kronos.md`; chatul e o fereastră vizibilă, dar **închisă** până la planul de mai jos
   aprobat (scrie „în pregătire”).

## Chatul cu Kronos (DOAR plan; de citit de centru și de supraveghetorul Kronos)
- **Unde răspunde Kronos — propunerea laboratorului: pe TUF, NU pe placă.** OS-ul are deja programul `kronos` (`run kronos
  --n 64 <text>`), care merge și pe procesor. Propun ca chatul să ruleze OS-ul **în QEMU pe TUF** (KVM, 16 fire) cu Kronos pe
  procesor. Placa nu e atinsă niciodată, deci chatul merge oricând, inclusiv în timpul testelor și antrenărilor. Butonul gri
  „Kronos e ocupat” nu mai e necesar.
- **Drumul mesajului:**
  1. Pagina trimite mesajul la `panou.py` (pe TUF, prin Tailscale).
  2. `panou.py` îl dă OS-ului din QEMU de pe același laptop, printr-un port local al QEMU (nimic din afară).
  3. OS-ul rulează `kronos` și trimite înapoi textul.
  Nimic nu trece prin workstation sau prin hub.
- **Ce trebuie de la Kronos:** greutățile modelului pe care îl vrea supraveghetorul (cel de pe stick, ales de el), copiate pe
  TUF de el sau cu acordul lui. Laboratorul nu modifică proiectul Kronos (`cyberspace`).
- **Mai târziu (opțional):** Kronos pe placă, în workstation, doar când placa e LIBERĂ, prin canalul semnat (P6-TUF-03) și
  cu regula „chatul se oprește singur când începe un test sau o antrenare”.

## Fișiere
`tools/panou/panou.py` (sursele noi, banda dedusă), `tools/panou/pagina/index.html` (aspectul, filele),
`tools/panou/catalog.json` (comenzile OS + aplicațiile și uneltele), `tools/panou/test_panou.py` (testele noi),
`tools/panou/test-date/` (o zi de rapoarte inventată), `tools/panou/README.md`.

## Test
`test_panou.py`, fără rețea:
- rândurile centrului (ordinea, ultimele 8);
- recordul;
- cel mai nou `ciclu-auto` (în curs / gata, `simboluri/s`);
- banda de stare în cele 4 cazuri;
- `stare/kronos.md`;
- catalogul complet față de `help` și 🟢 față de lista albă;
- pagina are cele 6 file.
Apoi, de mână, pagina pe TUF (`http://127.0.0.1:8765/`) și la lățimea unui telefon, cu o captură.

## Riscuri
- **Banda dedusă poate greși** dacă centrul scrie rândurile altfel. De aceea arată mereu rândul din care a dedus; un fișier
  live al plăcii (scris de OS / executant) ar înlocui deducerea.
- **Comenzile noi din OS pot lipsi din catalog:** testul compară catalogul cu `help` și pică dacă lipsește una.
- **Butoanele care par active când nu sunt:** în v1 niciunul nu trimite nimic, iar cele 🟡 / 🔴 sunt vizibil gri.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Panourile de stare ale laboratoarelor de test și ale centralelor de control (bandă de stare mare, file, culori pe niveluri
de risc); ideile #6 și #11 din `laborator-tuf/idei-ubuntu.md`; HTML / CSS / JS standard (WHATWG / W3C).
