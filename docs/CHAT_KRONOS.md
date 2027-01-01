# Chatul cu Kronos — inventarul (C-215 (A), 28 dec 2026)

Scris de sesiunea OS din 28 dec 15:40, din cod (`cyber-universe` `1819610`) și din hub. Cerut de Adrian, 28 dec 15:22
(`DECIZII.md`), prin centru (C-215). **Nimic de aici nu e probat azi pe workstation**: ce scrie „QEMU” e probat în testele
automate; ce scrie „workstation” are rândul din hub care o arată.

## 1. Unde se poate vorbi azi cu Kronos

| Locul | Cum îl pornești | Ce model | Probat |
|---|---|---|---|
| **Fereastra de chat** pe desktop | lansatorul / căutarea: „Kronos (conversatie)” = `kronos-chat`, care pornește `kronos --fereastra` | implicit: primul găsit în `/usb/kronos`: `kronos_513_q8_0.kgr`, apoi `kronos_477_q8_0.kgr`, `kronos_459_q8_0.kgr`, altfel primul `*.kgr` | QEMU `kronos-fereastra` (model mic de test: istoricul, „Șterge conversația” în doi pași, Esc, fără model = fereastra spune de ce, cod 4). Pe workstation: neprobat |
| Fereastra cu alt model | terminal: `run kronos --fereastra --model <cale>` (merge și `--dosar <dosar>`) | cel numit | neprobat; modelul nopții 2 ar fi `--model /disk/antrenare/punct-513/model_513_pas_117064.kgr` |
| Conversația în terminal | `run kronos --conversatie` (rând gol sau `gata` = sfârșit) | ca mai sus | QEMU (testele lui `kronos`) |
| O singură întrebare | `kronos intreaba "<text>"` sau `run kronos --intreaba <text>` | ca mai sus | QEMU; o folosește și panoul de pe TUF |
| Rezumatul unui document | în editor (comanda de rezumat, din fișierul salvat) și în PDF (tasta `k`): pornesc `kronos --rezuma=<fișier>`, cu fereastra lui | ca mai sus | QEMU |
| **Fila Kronos din panoul de pe TUF** (și de pe telefon, prin panou) | pagina panoului → fila Kronos | `run kronos --n 48 --fara-ecran --intreaba <text>` în OS-ul din QEMU de pe TUF, pe procesor, cu modelul pus de `os-qemu.sh model` | e a Laboratorului TUF: el spune dacă merge azi și cu ce model (C-215 îi cere asta) |
| Telecomanda | nu are chat cu Kronos: arată starea (`stare/kronos.md`, `live/kronos.json`) | — | — |

Toate merg **doar pe procesor** (fără `--gpu`): placa video nu e atinsă de chat.

## 2. Modelul

- Implicit e `kronos_513_q8_0.kgr` (vechi: 12 straturi, 8 biți, de la Windows). **Modelul nopții 2** (`model_513_pas_117064.kgr`) nu e
  ales singur: trebuie numit cu `--model`, iar lansatorul (`kronos-chat`) nu primește argumente → din desktop se deschide mereu cel implicit. **(29 dec, P6-664 + P6-678: în fereastră Ctrl+L alege alt model; în meniu, categoria Kronos → „Modele Kronos” deschide fereastra cu lista.)**
- **Un model de 16 straturi** (după A6): motorul citește numărul de straturi din fișier, iar P6-642 (`--lungi kronos-note-mare-16`) a trecut
  notele pe un fișier de 16 × 768 (482 MiB) prin același motor. Fereastra folosește același motor și același tokenizer (e în fișierul
  modelului) → **ar trebui să meargă**, dar nu e probat în fereastră. Fișierul se citește întreg în memorie (482 MiB la f32; pe
  workstation sunt 128 GB, deci încape).
- Durata unui răspuns pe procesor (workstation, CALCUL din cifrele vechi): generarea pe procesor la #513 ~73 simboluri/s (hub, măsurătoarea
  „față de Windows”, 16 simboluri: procesorul 72,72 simb/s) → un răspuns de ~32 de simboluri ≈ 0,5–1 s după citirea întrebării; la 16 straturi × ~4/3. Prima întrebare
  mai durează cât se încarcă modelul (secunde, de pe stick). **NEMĂSURAT în fereastră** — fereastra scrie singură, sub răspuns,
  „N simboluri în M ms”, deci prima folosire dă cifra.

## 3. Lista „de reparat / de finisat” (cu mărime)

| # | Ce | Azi | Mărime |
|---|---|---|---|
| 1 | Formatul `Intrebare: … / Raspuns: …` | promptul și istoricul folosesc aceste etichete fără diacritice; modelul a învățat text obișnuit, nu dialog: răspunsul poate fi fără legătură (fereastra o spune sus). Un model antrenat pe dialog = treaba lui Kronos, nu a OS-ului | OS: mic (etichetele dintr-un singur loc); câștigul real: Kronos |
| 2 | Oprirea răspunsului | se oprește la primul sfârșit de rând sau la `--n` simboluri (implicit 32); un răspuns lung e tăiat la 32 | mic: `--n` mai mare din fereastră / oprire la punct |
| 3 | Derularea istoricului | **gata (P6-686, 30 dec):** Sus / Jos / Home / End urcă și coboară pe bule; **rotița mouse-ului (P6-706, 30 dec):** o treaptă = o bulă, în fereastra de sub cursor (PS/2 și USB) | — |
| 4 | Diacriticele la scris | tastatura română (KBDROST) dă ă, î, â, ș, ț, iar fontul le desenează; merge doar cu aranjamentul român ales; accentele „moarte” nu | nimic de făcut în fereastră; de verificat pe workstation |
| 5 | Lățimea ferestrei | **gata (P6-688, 30 dec):** butonul „mărește” din bara de titlu (fereastra umple ecranul, a doua apăsare o pune înapoi) și colțul din dreapta-jos tras cu mouse-ul (cel puțin 640 × 400); bulele, câmpul de scris și „Trimite” urmează mărimea | — |
| 6 | „Se gândește” | **gata (P6-687, 30 dec):** bula „KRONOS” apare la primul simbol și crește la cel mult 100 ms | — |
| 7 | Alegerea modelului din fereastră | **gata:** Ctrl+L și „Modele Kronos” din meniu (P6-664, P6-678) deschid lista modelelor din dosarul folosit, `/disk/kronos`, `/usb/kronos` și `/disk/antrenare/*/`; **P6-711 (31 dec):** rotița mută alegerea câte un rând, clic = ales, clic pe cel ales = deschis, fiecare rând cu mărimea modelului | — |
| 8 | Modelul lipsă | fereastra spune „Kronos nu a pornit” + motivul, Esc închide (cod 4) — probat în QEMU | gata |
| 9 | Înfățișarea | culori proprii ale ferestrei (nu urmează tema din Setări), font bitmap 5 × 10 mărit de 2 ori, dreptunghiuri drepte | după propunerea de design (C-215 (B)) și „da”-ul lui Adrian |

**Reparat azi:** nimic din cod — sesiunea a avut PF-4 (P6-657) întâi, iar QEMU-ul era ocupat de testul lung al probei. Punctele 2, 3, 5,
6, 7 sunt în coadă (`docs/TASKS.md`, rândul C-215).

## 4. Ce poate desena azi biblioteca de ferestre (pentru C-215 (B))

| Lucru | Azi | Cât ar costa |
|---|---|---|
| Fonturi și mărimi | un singur font bitmap 5 × 10 (cu ă î â ș ț, „ ”), mărit întreg (× 1, × 2, × 3); înclinat (italic) | font mai fin / mai multe mărimi: mediu (un font nou desenat de noi sau un format de font citit) |
| Colțuri rotunjite | nu (doar dreptunghiuri pline, contur, linie) | mic (o funcție nouă în `gfx`) |
| Degradeuri | nu | mic |
| Transparență | doar o culoare „cheie” la lipirea unei imagini (pixel complet transparent sau deloc); fără amestec | mic în fereastră; între ferestre (serverul de ferestre): mediu |
| Pictograme | da: imagini lipite (`blit`), PNG / BMP citite de noi; lansatorul are pictograme | — |
| Teme | două palete (întunecat / luminos) și text normal / mare în Setări > Aspect (`user/src/tema.rs`); fereastra de chat le folosește (P6-708, 30 dec) | gata |

## 5. Originalul și îndreptarea (C-220 (A), P6-735, 1 ian 2027)

- **Singur, fără nicio tastă:** fiecare răspuns din fereastra de chat intră în fișierul „original” al zilei, în forma din hub
  `echipa-25/e25-chat-unelte/FORMA.md`: un rând de titlu (`Discuții cu Kronos · data · de la HH:MM · model <nume>_<8 semne din
  suma SHA-256> · originalul, scris de fereastra`), apoi `Întrebare: …` / `Răspuns: …`, perechile unei discuții una sub alta, o
  linie goală înaintea unei discuții noi (fereastra deschisă din nou sau „Șterge conversația”).
- **Lângă fiecare răspuns** din fereastra deschisă, în dreapta etichetei „KRONOS”: **lasa** · **indreapta** · **scoate** (clic),
  sau tastele **Ctrl+D** (lasă), **Ctrl+E** (îndreaptă), **Ctrl+X** (scoate) pe cel mai vechi răspuns nehotărât.
  „lasa” = perechea intră neschimbată în fișierul „îndreptat”; „indreapta” = răspunsul vine în rândul de scris, îl rescrii
  (Ctrl+U golește rândul), Enter îl păstrează, Esc renunță; „scoate” = nu intră nimic. După hotărâre scrie în gri ce ai ales.
  **Un răspuns neatins nu intră în fișierul îndreptat.**
- **Unde:** lângă istoric, în dosarul `discutii/`: de obicei pe stick, `/usb/kronos/discutii/`; pe un disc propriu cu
  `cyber.rw` și model, `/disk/kronos/discutii/`. Un fișier pe zi și pe model:
  `AAAA-LL-ZZ_<model>_<suma8>-original.txt` și, alături, `AAAA-LL-ZZ_<model>_<suma8>-indreptat.txt`. Ambele doar cresc
  (nimic șters, nimic rescris); istoricul ferestrei (`conversatie.txt`) rămâne cum era.
- **Cum pleacă de pe stație:** doar cu stick-ul (scos și pus în laptop / TUF, unde `compara_chat` le citește). De pe `/disk`,
  aplicația Fișiere le copiază pe stick. Nimic nu le trimite prin rețea, în hub sau în vreun repo.
- **Probat:** QEMU `kronos-fereastra` (cinci răspunsuri, o discuție nouă, lasă + clic pe scoate + îndreaptă). Pe workstation:
  neprobat.
