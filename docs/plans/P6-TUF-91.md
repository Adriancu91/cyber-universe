# P6-TUF-91 — Wi-Fi W1–W2: pornirea plăcii și scanarea pasivă (coada #96 a Laboratorului TUF, C-118, cerută de Adrian pe 7 dec, 04:53)

> Continuă `docs/WIFI.md` (W0 = P6-88, gata) și planul general `docs/plans/P6-TUF-36.md`.
> **Întâi planul și codul probat în QEMU, cât se poate.** Proba pe placă cere două lucruri:
> - firmware-ul descărcat de Adrian pe stick;
> - laptopul TUF pornit de pe stick (atunci laboratorul se oprește, iar centrul programează proba).
>
> **Nicio scriere în placă fără „DA”** scris de Adrian la momentul probei.

## Scop
- **W1:** placa Intel AX201 (CNVi, `8086:43F0`) pornește cu firmware-ul de pe stick și răspunde „ALIVE”. Pe ecran apar versiunea firmware-ului și starea.
- **W2:** placa face o scanare pasivă (doar ascultă, nu trimite nimic în aer) și arată rețelele din jur: nume, canal, putere, securitate.
  - **În hub și în rapoarte:** doar numărul de rețele și canalele, **niciodată nume sau adrese MAC**.

## Cum se poate proba fără placă
QEMU nu are o placă Intel Wi-Fi. De aceea driverul vorbește cu placa printr-o interfață mică de registre: citește 32 de biți, scrie 32 de biți, plus memoria DMA. Interfața are două implementări:
1. **`Mmio`**: placa adevărată, prin BAR0.
   - Se poate crea doar după întrebarea „Pornesc placa Wi-Fi? Scrie DA”, la care Adrian răspunde la tastatură.
   - În testele QEMU nu se creează niciodată.
2. **`PlacaImitata`**: o placă simulată, scrisă de noi după specificație, doar în build-urile de test.
   - Răspunde la aceiași pași: placa gata, ceasul MAC gata, încărcarea prin „context info”.
   - Citește din memoria DMA structura dată de driver și verifică secțiunile firmware-ului (adrese, lungimi, sumă de control).
   - Pune în inelul de primire un mesaj ALIVE și apoi răspunsuri la comenzi.
   - La scanare răspunde cu 3–4 cadre beacon **inventate** (rețele „proba-1”…, nu rețelele vecinilor) și cu „scanare gata”.

Driverul e același cod în ambele cazuri. Așa se probează automatul de stări, inelele DMA, comenzile și parserul de cadre, fără radio.

**Firmware-ul de test** e un fișier `.ucode` inventat, făcut de `tools/fa-firmware-proba.py`: același format TLV, secțiuni cu octeți aleși de noi. Nu e firmware Intel, iar firmware-ul adevărat nu se desface și nu se analizează niciodată (regula clean-room din `docs/WIFI.md`).

## Ce se construiește (`kernel/src/drivers/wifi/`, `wifi.rs` de azi devine `wifi/mod.rs`)
1. **`fw.rs`, citirea fișierului `.ucode`:**
   - antetul TLV (zero, magic `IWL\n`, versiunea, build-ul);
   - lista TLV: secțiunile runtime / init (`SEC_RT`, `SEC_INIT`, `SECURE_SEC_*`), separatorii dintre CPU1 și CPU2, `NUM_OF_CPU`, `FW_VERSION`, capabilitățile, `N_SCAN_CHANNELS`, `PAGING`;
   - verificarea lungimilor (niciun TLV nu iese din fișier);
   - SHA-256-ul fișierului comparat cu cel notat în `/usb/firmware/SUME.txt` (scris de Adrian la descărcare).

   Fără potrivire, nu se pornește nimic.
2. **`regs.rs`:** interfața de registre, cu `Mmio` (păzită de DA) și `PlacaImitata` (doar `cfg(test)`); constantele CSR / PRPH din specificație.
3. **`dma.rs`, `inele.rs`:** memoria DMA (cadre fizice continue, sub 4 GiB unde cere placa, cu paza DMA de azi):
   - inelul de comenzi (TFD-uri lungi, gen2);
   - inelul de primire (RBD-uri libere / folosite, starea scrisă de placă).
4. **`pornire.rs` (W1):**
   - pregătirea plăcii (`HW_IF_CONFIG` PREPARE / NIC_READY);
   - pornirea APM, cererea de acces MAC (`GP_CNTRL`), așteptarea ceasului;
   - structura „context info” (versiunea, inelele, secțiunile firmware-ului copiate în DRAM);
   - adresa ei scrisă în `CTXT_INFO_BA`, apoi `UREG_CPU_INIT_RUN`;
   - așteptarea ALIVE pe inelul de primire, timp de cel mult 1 s, verificând registrul de întreruperi (fără MSI-X la început);
   - citirea ALIVE: starea, versiunile LMAC / UMAC;
   - fără ALIVE sau cu eroare: reset, placa rămâne oprită, iar jurnalul spune de ce;
   - **oprirea curată:** reset, accesul MAC eliberat, DMA eliberat.
5. **`comenzi.rs`:** antetul comenzilor (grup, id, secvență), trimiterea, așteptarea răspunsului.
   - Pașii de după ALIVE ceruți de firmware-ul unificat, înainte de scanare: configurarea extinsă, NVM, PHY, antene, regiunea.
   - Exact ce cere versiunea de firmware aleasă se citește din specificație la implementare și se notează în README.
6. **`scanare.rs` (W2):** cererea de scanare UMAC, **pasivă** pe toate canalele 2,4 / 5 GHz permise; notificările „rezultat” și „scanare gata”.
7. **`ieee80211.rs`:** parserul cadrelor beacon / probe response după IEEE 802.11-2020, fără placă, deci complet testabil:
   - SSID (și cel ascuns), canalul (DS Parameter / HT Operation), RSSI-ul;
   - securitatea din RSN / WPA: deschisă, WPA2, WPA3-SAE, mixt.
8. **Shell:**
   - `wifi porneste`: întreabă DA, face W1, raportează și oprește placa la sfârșit;
   - `wifi scaneaza`: W1 + W2, lista pe ecran, apoi oprire.

   Un rând nou în `test tot`. Raportul pentru hub are doar numărul de rețele și canalele.

## Pași
1. `ieee80211.rs` + teste cu cadre construite în test, inclusiv cadre stricate: lungimi greșite, IE-uri trunchiate.
2. `fw.rs` + `tools/fa-firmware-proba.py` + teste: fișierul bun, magic greșit, TLV trunchiat, SHA-256 greșit.
3. `regs.rs`, `dma.rs`, `inele.rs`, `pornire.rs` cu `PlacaImitata`, ca scenariu QEMU `wifi-pornire`:
   - ALIVE primit;
   - versiunea raportată;
   - „fără ALIVE” (placa imitată tace) → reset și mesaj;
   - „placa nu e gata” → refuz.
4. `comenzi.rs`, `scanare.rs`, ca scenariu QEMU `wifi-scanare`: 4 rețele inventate găsite, cu canalele și securitatea lor; rândul de raport nu conține niciun nume.
5. Comenzile din shell și `test tot`; documentația (`docs/WIFI.md`, pagina de ajutor `wifi`).
6. **Pe placă (doar cu Adrian și cu DA):** `wifi identifica`, apoi `wifi porneste`, apoi `wifi scaneaza`, cu o poză după fiecare. Centrul programează.

## Fișiere
- `kernel/src/drivers/wifi/` (mod, fw, regs, dma, inele, pornire, comenzi, scanare, ieee80211, README.md)
- `kernel/src/shell/` (comenzile `wifi`)
- `kernel/src/main.rs` (testele)
- `tests/scenarios.txt`
- `tools/fa-firmware-proba.py`
- `docs/WIFI.md`
- `boot/initrd/ajutor/wifi.txt`

## Test
- **QEMU:** `wifi-pornire`, `wifi-scanare` (placa imitată, firmware inventat), plus `wifi` (W0) neschimbat.
- **Pe TUF, cu Adrian:**
  1. Firmware-ul `iwlwifi-QuZ-a0-hr-b0-77.ucode` (sau ce versiune alege Adrian), descărcat de el din `linux-firmware` pe stick, cu SHA-256 notat.
  2. `wifi porneste` → ALIVE.
  3. `wifi scaneaza` → numărul de rețele și canalele în raport.

## Riscuri
- **Placa imitată e scrisă după aceeași înțelegere a specificației ca driverul.** Dacă specificația e citită greșit, greșesc amândouă la fel. Doar proba pe placă o confirmă; QEMU prinde automatul de stări, memoria și parserul, nu ordinea exactă a registrelor.
- **CNVi pe Tiger Lake:** partea din chipset se pornește prin pași în plus (`HW_IF_CONFIG` / `PREPARE`, iar uneori placa e ținută oprită de BIOS sau de ME / AMT). Dacă după 3 încercări diferite pe placă nu vine ALIVE, se notează în BLOCKERS și se oprește, ca în P6-TUF-36.
- **Versiunea firmware-ului** schimbă formatul comenzilor (scanarea UMAC are multe versiuni). Driverul citește capabilitățile din `.ucode` și acceptă doar versiunea pentru care e scris; altfel spune clar „firmware nepotrivit, versiunea X”.
- **Memoria DMA:** secțiunile firmware-ului (~1,5 MiB) cer cadre continue. Se folosește alocatorul DMA de azi, cu paza lui.
- **Radio:** W2 e pasivă, adică placa nu emite nimic. Prima emisie vine abia la W3, separat, cu DA.

## Surse
- iwlwifi din Linux (GPL-2.0 OR BSD-3-Clause), citit **doar ca specificație**: `iwl-csr.h`, `iwl-prph.h`, `iwl-fh.h`, `fw/file.h`, `fw/img.h`, `fw/api/alive.h`, `fw/api/cmdhdr.h`, `fw/api/ctxt-info.h`, `fw/api/scan.h`, `fw/api/rx.h`, `pcie/trans-gen2.c`, `pcie/ctxt-info.c`, `pcie/rx.c`, `pcie/tx-gen2.c`.

  Se iau offset-uri, câmpuri, ordinea pașilor. Codul e scris de noi, fără bucăți copiate.
- IEEE 802.11-2020: formatul cadrelor de management, elementele SSID / DS / HT / RSN.
- Firmware-ul Intel și driverul Windows **nu se deschid**.

## Stare
- **7 dec:** planul (acesta). Centrul a mutat #96 după treapta N1 a navigatorului (ordinul lui Adrian, 04:57); urmează apoi pașii 1–2 (fără nicio legătură cu placa), apoi 3–4 cu placa imitată.
- **7 dec, pașii 1–2 făcuți** (fără placă, testați la pornire în QEMU):
  - `ieee80211.rs`: cadrele beacon / probe response, 9 feluri de securitate, 7 cadre stricate refuzate;
  - `fw.rs`: fișierul `.ucode`, suma SHA-256 din `SUME.txt`, versiunea 77, 5 fișiere stricate refuzate.
  - **Schimbare față de plan:** imaginea de test e făcută în Rust (`fw::build_test_image`), nu de un script Python. Testele
    din nucleu și placa imitată o construiesc singure, deci nu e nevoie de niciun fișier în initrd.
- **7 dec, pasul 3 făcut:** pornirea (W1) cu placa imitată, scenariul `wifi-pornire`. Merg: pornirea reușită, fără ALIVE,
  placa nu e gata, copie de firmware greșită. Valorile de verificat pe placă sunt notate în `kernel/src/drivers/README.md`.
- **7 dec, pasul 4 făcut:** comenzile și scanarea pasivă (W2), cu placa imitată, scenariul `wifi-scanare`. Formatul exact
  al comenzilor e notat în `kernel/src/drivers/README.md`, cu lista valorilor de verificat pe placă.
- **7 dec, pasul 5 făcut:**
  - Comenzile reale `wifi porneste` / `wifi scaneaza` verifică întâi placa (D0, BAR0), firmware-ul de pe stick
    (`/usb/firmware`, suma din `SUME.txt`, versiunea 77). Apoi întreabă DA. Abia după DA pornesc Memory Space și Bus Master,
    mapează BAR0 și rulează același cod ca placa imitată. Placa se oprește la sfârșit.
  - `test tot` are rândul nou „wifi-firmware”: verifică doar fișierul, fără să atingă placa.
  - Documentația e actualizată: `docs/WIFI.md` (pașii probei pe laptop), pagina de ajutor `wifi`.
  - **Rămâne doar pasul 6** (proba pe placă, cu Adrian și cu DA), pe care îl programează centrul.

