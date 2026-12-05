# P6-TUF-27 — Permisiuni pe aplicații (coada #25 a Laboratorului TUF) — DOAR PLAN

Codul pornește doar după „da”-ul lui Adrian.

## Ce există deja (P6-23)
- **Promisiunile** (`promise`): un program renunță singur la grupe de apeluri: fișiere, rețea, procese, ferestre, module. Ce a dat nu mai primește înapoi.
- **Căile vizibile** (`unveil`): un program vede doar căile pe care le-a declarat el.
- **Secretele** (`github.token`, `claude.key`) sunt invizibile pentru orice program care nu le cere anume.
- Un program pornit de altul moștenește limitele, dar nu și secretele.

Lipsa: toate acestea sunt **puse de program, pentru el însuși**. Un modul străin care nu cere nicio limită are voie la tot: rețea, toate fișierele, procese.

## Scop
Sistemul pune limitele **din afară**, pentru fiecare aplicație instalată:
- ce nu e declarat și aprobat e refuzat;
- Adrian vede și poate schimba ce are voie fiecare aplicație;
- orice refuz se vede în jurnal.

## Pași
1. **Declarația** în `module.toml`: `drepturi = ["retea", "ferestre", "sunet", "fisiere:/disk/documente:citire", "fisiere:/disk/muzica:citire+scriere", "procese"]`.
   - Grupele corespund promisiunilor de azi: `ferestre` = P_UI, `retea` = P_INET, `procese` = P_PROC, `module` = P_MODULE.
   - Se adaugă **`sunet`**, grupa nouă P_AUDIO, scoasă din P_UI unde stă azi `SYS_AUDIO`.
   - `fisiere:<cale>:<drepturi>` corespunde căilor vizibile.
   - `secret:<nume>` se poate cere, dar e aprobat doar explicit de Adrian, niciodată implicit.
2. **Aprobarea:** la instalare (din magazin, #24, sau `mod install`), o fereastră arată lista în cuvinte simple („folosește internetul”, „citește dosarul Documente”).
   - Adrian apasă „Permite” sau „Anulează”.
   - Ce s-a aprobat se scrie în `/disk/modules/<nume>/aprobat.toml`. Fișierul e scris doar de nucleu și nu e vizibil pentru modul.
3. **Aplicarea în nucleu:** `mod start` și orice pornire a programului unui modul (lansator, Files) trec prin `proc::spawn_with_rights`.
   - Programul pornește **deja** cu promisiunile și căile vizibile din `aprobat.toml`, înainte de prima lui instrucțiune.
   - Programul poate doar să le micșoreze, ca azi.
4. **Actualizarea care cere mai mult:** dacă o versiune nouă cere drepturi în plus, aplicația pornește cu cele vechi până când Adrian aprobă diferența.
5. **Jurnalul refuzurilor:** fiecare refuz e scris cu numele aplicației și ce a încercat.
   - Mesajul de azi „drepturi: … refuzat” primește și modulul.
   - Desktopul arată o notificare la primul refuz al unei aplicații într-o sesiune.
6. **Panoul din Setări → „Aplicații și drepturi”:** lista aplicațiilor, ce are voie fiecare, comutatoare pentru retragere și ultimele refuzuri.
   - Același panou e și pagina „Confidențialitate” din #28, care doar afișează.
7. **Programele din `/bin` ale sistemului** rămân cum sunt la început, cu promisiunile lor proprii, pentru că sunt ale proiectului și semnate odată cu OS-ul.
   - Pasul 2, separat: un manifest și pentru ele, ca să se vadă în panou ce are voie fiecare.

## Fișiere
- `kernel/src/proc/rights.rs`: P_AUDIO, citirea `aprobat.toml`, `spawn_with_rights`;
- `kernel/src/modmgr/`: aprobarea la instalare și la actualizare;
- `kernel/src/syscall/mod.rs`: `SYS_AUDIO` trece în grupa P_AUDIO;
- `user/src/bin/settings.rs`: panoul;
- `user/src/bin/desktop.rs`: notificarea;
- `docs/specs/MODULE.md`: cheia `drepturi`.

## Test
- **QEMU**, cu modulul de probă `mod_drepturi` care încearcă pe rând rețea, sunet, un fișier din afara căilor, pornirea unui proces și un secret:
  1. fără drepturi aprobate: toate refuzate (`E_DENIED` sau „nu există” pentru căi), câte un rând în jurnal pentru fiecare;
  2. cu `retea` aprobat: rețeaua merge, restul tot refuzat;
  3. cu `fisiere:/disk/documente:citire`: citește acolo; scrierea e refuzată; `/disk/config` nu se vede;
  4. un proces pornit de modul nu primește mai mult decât modulul;
  5. actualizarea care cere `procese` în plus: pornește cu drepturile vechi până la aprobare;
  6. retragerea din panou are efect la pornirea următoare.
- Toate scenariile existente trebuie să treacă neschimbate, pentru că programele din `/bin` nu sunt atinse în pasul 1.

## Riscuri
- **Modulele vechi, fără cheia `drepturi`:** propunere: pornesc fără niciun drept în afară de ferestre, cu un mesaj „aplicația nu și-a declarat drepturile”. **Adrian decide** dacă primesc totul ca azi, pentru o perioadă.
- **Prea multe întrebări** îl obosesc pe Adrian: se grupează în cuvinte simple și se întreabă o singură dată la instalare.
- **Ocolirea prin alt proces:** închisă deja, pentru că limitele se moștenesc (P6-23); testul 4 o verifică.

## Întrebări pentru Adrian
1. Modulele vechi fără declarație: blocate (propunere) sau lăsate libere o vreme?

## Decizii (Adrian, 5 dec 11:49)

- Modulele care există primesc **o singură dată, automat, exact drepturile pe care le folosesc azi**; după aceea,
  orice drept nou cere aprobare.

## Stare
- **Pasul 1, gata (5 dec), în nucleu:**
  - **Grupa nouă `P_AUDIO`.** `SYS_AUDIO` a ieșit din `P_UI`. `P_ALL` are acum 8 biți.
  - **`proc::rights::module_rights`** transformă lista `drepturi` în drepturi:
    - promisiuni: `ferestre`, `sunet`, `retea`, `procese`, `module`;
    - căi vizibile: `fisiere:<cale>:citire|citire+scriere`. Niciodată `/` și niciodată un secret;
    - `secret:<cale>`;
    - mereu: dosarul lui (citire) și `date/` (citire+scriere);
    - `toate` = ca înainte.
    Lista căilor e închisă, deci modulul nu poate cere mai mult.
  - **`proc::spawn_path_with`:** programul pornește deja cu drepturile date, ținute în limitele celui care îl pornește (`rights::within`). `spawn_path` aplică singur drepturile modulului pentru orice program din `/disk/modules/<nume>/`, oricine l-ar porni (lansator, Fișiere, `mod start`).
  - **`modmgr`:**
    - `drepturi` se citește din module.toml;
    - lista aprobată stă în `/disk/modules/<nume>.drepturi`, lângă dosarul modulului, deci modulul nu o vede;
    - instalarea nu aprobă nimic. `approve` aprobă, prin `SYS_MODULE` 6 și `mod aproba <nume>`;
    - modulele de dinainte primesc o singură dată drepturile de până acum (`.drepturi-v1`): toate, sau ce scrie în module.toml;
    - o actualizare care cere mai mult pornește cu drepturile vechi și scrie în jurnal „cere drepturi noi”;
    - ștergerea scoate și lista aprobată.
  - **Magazinul** aprobă drepturile arătate înainte de „Sigur?” la instalare și la actualizarea din fereastră. Are și comanda `magazin aproba <nume>`.
  - **Confidențialitate** arată grupa „sunet”.
  - **Test QEMU `drepturi-aplicatii`**, cu modulul de probă `tests/modules/drepturi` (v1 și v2):
    - modulul vechi primește „toate” o singură dată;
    - neaprobat: doar datele lui;
    - aprobat: rețea și citire în documente; scrierea în documente e refuzată; config, secretul și lista aprobată rămân ascunse;
    - v2 cere `procese`: refuzat până la aprobare, apoi permis;
    - după ștergere, lista aprobată dispare.
- **Pasul 2 din interfață (5 dec):** fereastra „Permite / Anulează”.
  - Un pachet `.cum` deschis din Fișiere (`modules <cale.cum>`) sau butonul „Instalează” din Module arată numele, versiunea și drepturile cerute, în cuvinte simple, plus ce rămâne ascuns.
  - Permite (Enter) instalează și aprobă exact ce s-a arătat. Anulează (Esc) nu instalează nimic.
  - Testul `drepturi-aplicatii` verifică ambele butoane; captura e `tests/screens/drepturi.png`. Testul `phase4` apasă și „Permite”.
- **Pasul 5 (5 dec):** refuzurile.
  - Nucleul notează fiecare refuz al unei aplicații instalate: aplicația, ce a încercat în cuvinte („internetul”, „pornirea altor programe”, „fișierul …”) și momentul. Le ține pe ultimele 32, cu numărătoarea de la pornire (`SYS_MODULE` 7).
  - Programele pornite de o aplicație îi poartă numele, deci refuzurile lor sunt tot ale ei.
  - Desktopul arată un anunț roșu pe bară la primul refuz al fiecărei aplicații din sesiune. Un clic deschide Setări > Aplicații și drepturi.
- **Pasul 6 (5 dec):** panoul Setări > „Aplicații și drepturi” (`settings drepturi`; se găsește și căutând „drepturi”).
  - Pentru fiecare aplicație: ce cere și dacă e permis.
  - „Retrage” scoate un drept. „Restrânge” transformă „tot”-ul unui modul vechi în ce cere el. „Permite tot” dă înapoi ce cere. Toate prin `SYS_MODULE` 9 și 6.
  - Aplicația care merge deja păstrează drepturile până se oprește.
  - Dedesubt: ultimele 4 refuzuri.
  - Testul: modulul de probă e refuzat la `procese`, desktopul arată anunțul, clicul deschide panoul, iar „Retrage” scoate `retea`. Captura e `tests/screens/drepturi-setari.png`, din scenariul `drepturi-setari`.
- **Rămâne (pasul 7, separat):** un manifest și pentru programele din `/bin`, ca panoul să le arate și pe ele.

## Surse
Idei din documentația publică OpenBSD pledge(2) / unveil(2), Android (permisiuni declarate în manifest, aprobate de utilizator, retrase din setări) și Flatpak (permisiuni în manifest, „portaluri”). Codul e al nostru.
