# Bucla automată pe workstation (P6-41, comanda C-53)

Scopul: workstation-ul testează singur versiunile noi ale sistemului, **fără Adrian de față**, doar cu teste care **citesc**
(viteza Kronos, citiri din placa video și din calculator, raportul). Scrierile în placa video rămân doar cu Adrian de față.
Doar ziua (08:00–22:00), nu în nopțile de antrenare Kronos.

## Cum merge o tură
1. În Windows, scriptul `bucla-automata.ps1 pregateste` (în fiecare Release, din `os-213`; sursa: `tools/windows/`) (rulat ca administrator) pune versiunea nouă pe stick
   (păstrează `kronos\`, `firmware\`, `cyber.rw`), scrie lista de teste `auto\teste.txt`, cere **o singură pornire** de pe stick
   și repornește calculatorul.
2. Cyber Universe pornește de pe stick, vede `auto\teste.txt` și rulează comenzile pe rând — doar pe cele din **lista albă**
   (orice altceva, inclusiv `gpu i6 --scrie`, e refuzat și notat). Raportul `auto\raport-<data>.txt` se scrie pe loc, după fiecare comandă.
3. La final lista devine `auto\teste-facut-<data>.txt` (nu se mai rulează) și calculatorul repornește singur → Windows.
4. Scriptul `bucla-automata.ps1 citeste` copiază rapoartele noi într-un dosar, cu nume gata de pus în hub (`rezultate\`).

**Ceasul de siguranță:** dacă lista nu termină în 10 minute (sau cât scrie la `ceas N` în listă, 1–120), sistemul repornește singur.
Raportul are tot până la comanda blocată (rândul „in lucru: …”). Dacă stick-ul ar porni din nou cu aceeași listă, sistemul nu o reia:
scrie „INTRERUPT” în raport, redenumește lista și repornește.

**Lista albă (modul automat):** `hw`, `lspci`, `lsusb`, `net`, `mem`, `uptime`, `log`, `ls`, `cat`, `raport`, `cpu …`,
`gpu`, `gpu identifica|gfw|vbios|fwsec|firmware|pregatire-i6|tur|plan`, `run kronos …`, `run kronos-calcul …`.
Refuzate mereu: tot ce conține `--scrie`, `gpu i6`, `gpu lant`, `reboot`, rețeaua, celelalte programe.

## Pregătirea cu Adrian (o singură dată, ~20 min, la întoarcere)
1. **BIOS-ul workstation-ului** (la pornire, tasta Del sau F2):
   - **Secure Boot: oprit** (Cyber Universe nu e semnat de Microsoft);
   - **ordinea de pornire: Windows primul** (stick-ul NU primul — pornirea de pe stick o cere scriptul, o singură dată);
   - salvezi și ieși (F10).
2. **Intrarea automată în Windows** (ca bucla să continue după repornire fără parolă tastată): o setăm împreună, cu varianta
   aleasă de Adrian (de ex. Windows „Sign-in options”). Parola nu se scrie niciodată în script sau în repo.
3. **Dreptul de administrator doar pentru script:** scriptul cere administrator doar pentru `bcdedit` („pornește o dată de pe stick”)
   și repornire. Îl pornim din „PowerShell (Administrator)”; dacă Windows refuză scripturile, o singură dată:
   `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned`.
4. **Prima tură, cu Adrian de față:** stick-ul în workstation, apoi
   `.\bucla-automata.ps1 pregateste -DosarRelease <dosarul cu Release-ul descărcat>`.
   Dacă scriptul spune „nu e clar care intrare e stick-ul”, alegem împreună ID-ul din listă și îl dăm cu `-IdStick {…}`.
   Urmărim: pornirea de pe stick, rândurile `auto: [1/n] …`, repornirea, revenirea în Windows.
5. Înapoi în Windows: `.\bucla-automata.ps1 citeste` → rapoartele în `cyber-bucla\rapoarte` (în dosarul utilizatorului),
   cu rândul „REZULTAT: … rulate, … refuzate”.

## Dacă ceva nu merge
- Calculatorul rămâne în Cyber Universe (ecran blocat): butonul de pornire ținut 10 s; la pornire intră în Windows (Windows e primul).
- Lista nu se rulează: verifică `auto\teste.txt` (text simplu, câte o comandă pe rând) și `cyber.rw` în rădăcina stick-ului.
- Marcajul `auto\in-lucru.txt` rămas (tură întreruptă): scriptul îl mută singur deoparte la următoarea `pregateste`.

## Limite cunoscute
- Ceasul de siguranță e un fir al sistemului: o blocare totală a nucleului (cu întreruperile oprite) nu o vede. Watchdog-ul
  chipsetului = pas următor, după ce vedem ce are placa de bază a workstation-ului.
- Scriptul PowerShell e verificat doar citindu-l (în cloud nu există PowerShell); prima rulare se face cu Adrian de față.

## Testul pe placă fără Adrian (P6-96, comanda C-143, din `os-307`)
Adrian a pus cheile (DECIZII.md 2026-11-18 17:48 „ciclu-test activat” + fișierul `hub\permite-test-placa` pe stick) și a aprobat
(18:35) prima tură chiar dacă nu e de față. Drumul e cel de mai sus, cu o singură pornire de pe stick și **fără repornire la mijloc**:
1. Din Windows (centrul de comandă prin aplicația Claude, sau sarcina „Cyber test paznic” la semnalul `C:\Kronos\cyber-test\porneste-test.txt`,
   doar când Kronos nu antrenează): `.\bucla-automata.ps1 pregateste -DosarRelease <os-307 sau mai nou> -TestPlaca`.
   Scriptul refuză dacă lipsește `hub\permite-test-placa`; lista scrisă e `ceas 40` + `test-placa`.
2. Cyber Universe pornește de pe stick și rulează `test-placa`: verifică **ambele chei** (fișierul + decizia citită prin rețea din hub);
   `gpu recupereaza` (Booter Unload, dacă WPR2 e ridicat); dacă după ea pregătirea I6 nu trece → **„CICLU OPRIT: trebuie pornire rece
   (Adrian)”**, fără altă încercare; altfel lanțul cu I9 `c135` și, dacă `kronos\kronos_513_q8_0.kgr` e pe stick,
   `kronos --gpu --n 16 Buna ziua` la `i14-simbol` (rezultatul și viteza = rândurile `kg` și `kv` din gpu-jurnal).
3. Raportul (`raport\ciclu-auto-<data>.txt`) și gpu-jurnalul urcă singure în hub (`rezultate/os-automat/<data>/`).
4. Lista se termină → calculatorul repornește → Windows (pornirea de pe stick a fost o singură dată). Windows vede placa normal
   după repornirea caldă (dovedit 18 nov); oprirea completă din Cyber Universe (ACPI S5) nu e necesară acum.
**Resetul din interior (P6-101, C-152 punctul 1):** DOAR lanțul al doilea al probei (`--flr-proba`) începe cu rândul
`kf …`; orice alt lanț e exact ca înainte (viteza și resetul se testează în Release-uri separate). Dacă WPR2 e deja ridicat (un lanț a rulat în aceeași pornire), OS-ul face FLR (resetul funcției
plăcii, `nvidia_ga104::flr_reset`, cyber-gpu `388351e`), așteaptă VBIOS-ul și recitește WPR2. `kf nu-era-nevoie` = nimic scris
(ca înainte); `kf wpr2-coborat` = lanțul merge; orice alt cod = oprire curată, fără a doua încercare (tabelul cu codurile:
nota Cyber-GPU `integration/cyber-universe/C-151_reset-flr.md`). **Proba:** în lista automată, `test-placa --flr-proba`
(sau `test-placa --i9 c135 --flr-proba`) = testul obișnuit, apoi lanțul a doua oară în aceeași pornire; rezultatul are
`PROBA FLR: kf …; al doilea lant: …`. De mână: `gpu lant --flr-proba` (cu DA). Gardul OS pentru FLR lasă scrieri doar în
antetul configurației (0x04–0x3c), în controlul PCIe (Device/Link Control 1 și 2) și în MSI; ecranul de pe placă se poate pierde.
**Mai multe teste pe placă într-o pornire (P6-139, C-158 punctul 5):** `auto\teste.txt` poate avea **2–4 rânduri `test-placa …`**
(fiecare cu opțiunile lui), de exemplu:
```
ceas 40
test-placa
test-placa --argmax-fara-copie --dieta2
test-placa --colsum
```
Primul test al pornirii începe cu `gpu recupereaza` (ca până acum); al 2-lea … al 4-lea **sar** peste ea și încep lanțul cu
resetul din interior (FLR, exact calea dovedită pe placă în proba os-323). Fiecare test are raportul lui
(`raport\ciclu-auto-<data>[-2,-3,-4].txt`, rândul „testul pe placa nr. K in aceasta pornire”) și urcă în hub ca înainte. Al
5-lea test e refuzat („cel mult 4”). Dacă un test lasă placa blocată (`gpu recupereaza` cere pornire rece sau resetul din
interior nu coboară WPR2), restul testelor din pornire sunt refuzate, fără altă încercare. Fiecare test împinge ceasul de
siguranță la cel puțin 20 min de la începutul lui. Rezumatul listei: `teste pe placa pornite: N`. Ciclul din hub și modul viu
numără în aceeași socoteală (de la os-359 modul viu nu mai are limita lui de o comandă pe sesiune, P6-143).

**Verifică rândul înainte să-l pui pe stick (P6-256):** `tools/verifica-rand.py "test-placa …"` spune pe loc, cu exact codul
listei automate (copiat din `kernel/src/shell/ciclu.rs`, compilat pe gazdă), dacă rândul e `PRIMIT` sau `REFUZAT` și de ce
(același motiv ca în raportul OS-ului). `tools/verifica-rand.py --din docs/STATE.md --ultima-sesiune` verifică toate rândurile
anunțate de ultima sesiune OS (CI-ul face asta la fiecare push); `--din <fișier.md>` merge pe orice fișier (de ex.
`stare/cyber-universe.md` din hub). Exemplu: rândul de la 27 nov 13:28 → `REFUZAT … --mm-tc-v5 nu poate sta dupa --mm-tc`.
**Viteza maximă (P6-106, C-148 completarea 1):** doar în ciclu (`test-placa`, `ciclu-test`), imediat după ce canalul de lucru
e deschis, placa e rugată să urce la viteza maximă (600 s, forma NVIDIA); la sfârșit cererea e ștearsă. În raport: rândul
`ks: viteza maxima ceruta …` (înainte, răspunsul, după, verdictul 0–3), `ks: inainte de stergere …` și blocul „viteza fata de
os-313”. Un refuz al plăcii e doar un rând; lanțul merge ca înainte. De mână (`gpu lant`, `run kronos --gpu`) nu se cere nimic.
**Tabloul de bord al plăcii (P6-105, C-152 punctul 5, C-151 punctul 1):** oprit implicit. Doar cu `test-placa --tablou`
(sau `test-placa --i9 c135 --tablou`, `test-placa --flr-proba --tablou`; `--tablou` mereu ultimul) — la sfârșitul lanțului
testului, după I14 și rândurile `ks` (deci după ce rezultatele sunt pe stick), OS-ul dă plăcii o pagină de 4 KiB de memorie,
cere citirile la 500 ms (temperatură, ceasuri, stare, încărcare, motive, putere), așteaptă 1,5 s, citește pagina o dată și
oprește zona. În raport: rândurile `kd …` (răspunsurile plăcii, temperatura, ceasurile, `sectiuni citite 0x7f` = toate). Un
refuz al plăcii = un rând, nimic altceva trimis. `gpu stare` arată ultimul tablou citit în această pornire (placa nu e atinsă).
De mână: `gpu lant --tablou` (cu DA). Lanțul al doilea al probei FLR nu citește tabloul.
Din hub, cu sistemul deja pornit de pe stick și `hub asculta`: `ciclu-test os-<N>` (implicit I9 `c135`; `--i9 c125|c133|c135|os302`).
Comenzile manuale `gpu lant` / `run kronos --gpu` cer în continuare DA la tastatură.

## Coada de teste din hub (P6-351, C-179 pasul 2; oprită până la comutator)
- Centrul scrie `placa/coada-os.md` (`- Q-<nr> · os-<N>|cand-<N><literă> · test-placa …`); OS-ul scrie doar `placa/coada-os-stare.md`
  (`PORNIT` → `GATA` / `ESUAT`). OS-ul se uită la coadă în `hub asculta` doar dacă pe stick există `/usb/hub/coada-pornita`
  și cele două chei ale ciclului (`permite-test-placa` + decizia din `DECIZII.md`).
- **Timpul maxim al unui ciclu (pasul 4):** 90 de minute, sau `timp_maxim_min=<N>` (15…600) în `/usb/hub/coada.conf`. Ora de
  început stă în `ciclu.txt` (`inceput=`). Dacă la pornire un ciclu din coadă e mai vechi decât limita (calculatorul a stat
  oprit, a repornit de mai multe ori): testul nu mai pornește, se pune la loc versiunea veche din `boot/vechi/` și rândul devine
  `ESUAT · CICLU ESUAT: timp depasit (<min> min de la inceput, maxim <N> min)`. Un ceas dat înapoi nu oprește ciclul.
- **2 eșecuri la rând** → `coada: OPRITA` (o dată); o pornește din nou doar Adrian, prin centru.

### O listă întreagă ca un singur rând (P6-549, C-203: nopțile fără stick schimbat de centru)
```
- Q-1 · cand-<NNN><literă> · lista
  ceas 60
  ore-max 7
  reia 2
  paznic
  antrenare punct-nou
  test-placa …
- Q-2 · cand-<NNN><literă> · lista
  ceas 90
  run kronos --model ultimul-513 --examen /usb/antrenare/validare/1/validare_curata.txt
```
- Rândurile listei stau imediat sub rând, cu cel puțin două spații în față; `#` = comentariu. Toate se verifică înainte de pornire (aceeași
  listă albă, aceleași chei); un rând greșit = `ESUAT · rand gresit`, nimic pornit. O rulare lungă cere `ore-max N`; cel mult 4 teste pe placă.
- OS-ul o pune singur în `auto/teste.txt` (cu `ramai`) și o rulează lista automată de mai sus: `ore-max`, `reia` după o pană, oprirea de urgență.
- `GATA` = tot a rulat, nimic refuzat, niciun `NU TRECE` / `NU A TERMINAT` / `oprit la`; altfel `ESUAT`. Nota scurtă începe cu verdictul
  antrenării sau cu nota română (`EXAMEN: bpb …`); raportul listei ajunge în hub în `ciclu-<data>.txt`.
- `ultimul-513` = modelul scris din ultimul punct #513 terminat (și în lista de pe stick). Nu există sau antrenarea nu e terminată → rând refuzat.
- Fără locuri de test pe placă în pornirea asta: `ASTEAPTA` în starea cozii, o singură dată; nu e eșec. Cu fișierul `/usb/hub/coada-reporneste` OS-ul
  repornește singur — se pune **abia după** ce BIOS-ul pornește întâi OS-ul (altfel repornirea duce în Windows).
- Oprirea de urgență în timpul listei: `ESUAT` + `coada: OPRITA`. O repornire cu `reporneste` (nivelul 3) lasă lista cu `reia` să continue, ca până acum.
- Pornirea: `/usb/hub/asculta` + `/usb/hub/coada-pornita` pe stick. Până la BIOS, rândurile cer versiunea deja pornită.

### O antrenare cerută de Kronos (P6-554, C-203 punctul 5, PLAN-OS 3.7)
Mai multe pachete Kronos stau deodată pe stick, fiecare în dosarul lui: `/usb/antrenare/pachete/<nume>/` (cele 4 fișiere + `SHA256SUMS`). Cererea spune numele:
```
- Q-1 · cand-<NNN><literă> · lista
  ceas 60
  ore-max 4
  reia 2
  paznic
  antrenare copiaza-pachet S181_R0_t152_s1163_start
  antrenare punct-nou
  test-placa --baza … --start-pachet --adunare-loturi-4 --ferestre-pachet
- Q-2 · cand-<NNN><literă> · lista
  ceas 120
  run kronos --model ultimul-513 --note-kronos /usb/antrenare
```
- `antrenare copiaza-pachet <nume>` pune pachetul la locul lui de pe disc. Dacă nu se poate (lipsește, stricat), pachetul vechi de pe disc nu mai e primit, deci
  antrenarea refuză în loc să pornească altă rețetă: `ESUAT · PACHETUL CERUT NU E PE DISC: …`, cu pachetele găsite pe stick. Fără nume: ca înainte.
- Modelul scris la capăt are cheile `kronos.*` ale startului: se notează în Windows fără nicio completare. Punctul de control ține minte startul:
  altă sămânță, cu același rând, e altă rulare (cere `antrenare punct-nou`).
- Cu `--note-kronos`, starea cozii arată toate cele cinci note (`NOTE KRONOS: romana …; examen_bpb …; cod …; numere …; fabule …`). Ține ~98 de minute pe
  procesor: rând separat de antrenare (paznicul ar putea tăia un rând lung și tăcut pus după un test pe placă).

### Actualizarea ca rând al cozii (P6-550, C-203)
`- Q-<nr> · os-<N> · actualizare`: doar o versiune oficială, semnată; nu rulează nimic, nu atinge placa video. Cere `/usb/hub/coada-reporneste` și cheia de
semnare în OS; altfel `ASTEAPTA`. `GATA` = versiunea nouă merge (cu ce s-a schimbat), `ESUAT` = merge cea veche. Nu poate sta într-o `lista`. Detalii: `docs/ACTUALIZARE.md`.

### Fereastra Windows pentru Kronos (P6-461, PLAN-OS 3.3; oprită până la cheia lui Adrian)
- Centrul pune în coadă un rând `- Q-<nr> · windows · <minute>` (10–960). Când ajunge la el (după testul care rulează),
  OS-ul — doar cu `/usb/hub/permite-windows-o-data` pe stick și placa liberă — scrie în hub
  `Q-<nr> · PORNIT HH:MM · PLEC IN WINDOWS pentru N min (pana la ~HH:MM ora placii)`, pune `boot/windows-o-data.txt` pe stick,
  face „Windows” implicit în `limine.conf` și repornește (Limine: `efi_boot_entry` = `BootNext`, o singură dată).
- **În Windows (o singură dată, cu Adrian, ca administrator)** — sarcina programată care aduce mașina înapoi:
  `schtasks /Create /TN CyberInapoi /SC MINUTE /MO 10 /RU SYSTEM /RL HIGHEST /TR "powershell -NoProfile -ExecutionPolicy Bypass -File C:\cyber\bucla-automata.ps1 inapoi"`
  (calea scriptului cum e pe workstation). Fără cerere pe stick nu face nimic. La capătul ferestrei, **doar dacă Kronos nu
  rulează**, scrie `boot\windows-intors.txt`, pune Cyber Universe implicit, mută cererea în `windows-o-data-folosit.txt`,
  cere o pornire de pe stick (`bcdedit … bootsequence`) și repornește. De mână: `.\bucla-automata.ps1 inapoi -Acum
  -FaraRepornire` (doar pregătește, fără repornire).
- Înapoi în OS, runda cozii scrie `GATA · intors din Windows: …`. Dacă OS-ul pornește cu cererea încă pe stick (scriptul n-a
  rulat), pune singur Cyber Universe implicit și rândul devine `ESUAT · intors in OS fara scriptul din Windows …`.
- Dacă Windows nu se întoarce în fereastră + 30 min, centrul vede `PORNIT` fără capăt și îl anunță pe Adrian.

## Paznicul (ceasul de pază al plăcii de bază) — P6-351 pasul 6

- **Fără cheie** (`/usb/hub/permite-paznic` lipsește de pe stick): ca până acum, OS-ul doar citește ceasul de pază (`hw`, `paznic`, raportul ciclului).
- **Cu cheia** (o pune Adrian, la pasul 6 din P6-349): ciclul de test și sesiunea vie armează ceasul (~5 min).
  Ciclul îl hrănește doar cât testul de pe placă mai scrie rânduri (pe serial sau în jurnal); 30 de minute fără niciun rând
  = nu mai e hrănit → placa de bază repornește calculatorul. La sfârșitul ciclului (raportul) ceasul se oprește.
- După o repornire făcută de paznic: versiunea veche din `boot/vechi/`, iar în raport și în starea cozii
  `CICLU ESUAT: paznicul a repornit calculatorul: testul nu a mai scris nimic`.
- **`paznic proba`** (doar cu cheia, doar fără ciclu, de mâna lui Adrian): armează cu termenul cel mai scurt și NU hrănește.
  Dacă paznicul merge, calculatorul repornește în ~5 s (la pornirea următoare `hw` spune „ultima repornire a venit de la ceasul de paza”).
  Dacă nu repornește, spune de ce: `NO_REBOOT` pus de firmware (al doilea termen a trecut fără repornire) sau ceasul nu numără.
- Pe cipurile Intel seria 100 și mai noi (workstation-ul are seria 500, SMBus `8086:43a3`) bitul `NO_REBOOT` stă într-un registru
  privat pe care OS-ul **nu îl scrie** (fișele publice nu-l descriu destul de exact); de aceea proba de mai sus.
