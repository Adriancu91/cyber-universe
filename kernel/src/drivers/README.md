# drivers — drivere din nucleu

Aici stau doar driverele fără de care nucleul nu pornește sau nu poate fi depanat. Restul vor fi module (Faza 4).

- `serial.rs` — port serial COM1 (16550): canalul principal de jurnal și de test. Detectează dacă portul există.
- `keyboard.rs` — tastatură PS/2 prin controlerul 8042, IRQ 1 rutat prin I/O APIC; aranjament US
  (cel românesc vine ca sarcină separată). Recunoaște și săgețile, Home, End, Delete (coduri E0) și Ctrl+literă
  (`Key::Ctrl`), la fel și tastatura USB (P4-10, testate în scenariul `editor` cu taste trimise de QEMU). Pe laptopuri moderne tastatura internă poate să nu fie PS/2:
  pe hardware real folosește la început o tastatură USB (driver XHCI în Faza 3).

- **Aranjamentul românesc (P4-12):** „Română (standard)” (SR 13392:2004, varianta principală), la fel ca în Windows:
  ă î â ș ț pe tastele US `[ ] \ ; '`, „ ” pe tasta din stânga lui 1, AltGr (Alt dreapta) dă `[ ] \ ; ' €` etc.;
  accentele „moarte” (AltGr + cifre) nu sunt suportate. Pentru PS/2 și USB (`keyboard::romanian`). Se alege cu
  `tastatura ro|us` în shell sau din aplicația Setări (aplicat la pornire din `/disk/config/settings.toml`).
  Sursa: datele aranjamentului KBDROST publicate de Microsoft (fișierul KLC, prin kbdlayout.info) — doar date publice.
  Test: scenariile `keyboard-ro`, `keyboard-ro-usb` (taste trimise de QEMU), `layout-boot` (setarea salvată).
- `mouse.rs` — mouse PS/2 pe portul 2 al controlerului 8042 (IRQ 12), pachete de 3 octeți → `input::MouseEvent` (P4-01); cu rotiță (IntelliMouse, id 3 / 4) 4 octeți, al patrulea → `input::push_wheel` (P6-706); după o pauză de 100 ms între octeți pachetul începe din nou, iar unul cu octetul rotiței greșit e aruncat (P6-714).
  Pornirea se face cu întreruperile oprite (altfel răspunsurile controlerului ar fi luate de handler-ul tastaturii).
- `rtc.rs` — ceasul calculatorului (CMOS, compatibil MC146818, P4-06): data și ora, citite de două ori până coincid
  (o actualizare la mijloc nu le poate amesteca), BCD sau binar, 12 sau 24 de ore. La pornire: `rtc: AAAA-LL-ZZ hh:mm:ss`
  în jurnal (scenariul `log`); programele o citesc cu apelul `time` (ceasul desktopului). Ora e cea ținută de calculator
  (de obicei ora locală sub Windows, UTC sub Linux; în QEMU: UTC).
- **Scriere pe disc (P4-07):** AHCI (`WRITE DMA EXT`), NVMe (`Write`) și stick-uri USB (`WRITE(10)`) pot scrie; sistemul de
  fișiere scrie doar pe partițiile marcate (vezi `fs/README.md`). P6-100: `fs::flush` trimite comanda de golire a memoriei
  discului (FLUSH CACHE EXT la SATA, `Flush` la NVMe), doar dacă discul spune că are memorie de scriere.
- `ahci.rs` — discuri SATA prin controlerul AHCI (P3-02), citire și scriere, o comandă odată (cu așteptare activă):
  preia controlerul de la firmware, pornește primul port cu disc, `IDENTIFY` (model, mărime), `READ DMA EXT` în bucăți de 4 KiB.
  Implementează `block::BlockDevice`; discul dă `/disk`. P6-100: `FLUSH CACHE EXT` (0xEA, fără date) la `flush`; celelalte
  porturi cu dispozitive sunt doar notate în inventarul discurilor (din registrele de stare, nicio comandă trimisă lor).
- `nvme.rs` — SSD-uri NVMe (P3-03), citire și scriere: resetare, coada de administrare, `Identify` (model, mărime, memoria
  de scriere VWC), o pereche de cozi I/O, `Read`/`Write` în bucăți de 4 KiB și `Flush` (P6-100), cu așteptare activă.
  La pornire NVMe are prioritate față de SATA pentru `/disk`; P6-100: o partiție FAT marcată `cyber.rw` (pe oricare disc) câștigă.

**Test:** scenariul `disc-propriu` (P6-100: disc NVMe cu partiție EFI fără `cyber.rw`, partiție de date cu `cyber.rw`,
partiție Linux → `/disk` = partiția 2, inventarul, `Flush` acceptat, jurnalul gpu pe `/disk` copiat pe stick); scenariul
`fatwrite` verifică și `FLUSH CACHE EXT`; scenariul `nvme` (discul de test ca NVMe → `/disk`, `test: disc OK`); scenariul `ahci` (discul de test atașat de QEMU ca SATA → `/disk` citit prin AHCI, `test: disc OK`); scenariul `keyboard` trimite tastele h, i, Enter prin monitorul QEMU și verifică ce a primit nucleul.

**Surse NVMe:** NVM Express Base Specification — doar documentație.

**Surse AHCI:** Serial ATA AHCI 1.3.1 Specification (Intel), ATA Command Set — doar documentație.

**Inspirație:** OSDev Wiki „Serial Ports”, „8042 PS/2 Controller”, „PS/2 Keyboard” (doar descrierea).

## Rețea

- `nic.rs` — interfața comună a plăcilor de rețea (`Card`: trimite/primește cadre, MAC, nume, contoare) și placa găsită la
  pornire (`NIC`): întâi Intel e1000/e1000e, apoi Realtek. Stiva `net/`, apelurile de sistem și shell-ul folosesc doar interfața.
- `rtl8168.rs` — Realtek RTL8168/8111 (P6-01): registrele mapate, pagini DMA, întârzieri; logica e în crate-ul `rtl8168/`
  (testat pe gazdă față de un model al cipului). Pornește placa din starea de economie D3 dacă firmware-ul a lăsat-o așa.
- `e1000.rs` — plăci de rețea Intel e1000 (82540EM, 82545EM) și e1000e (82574L) (P3-08): reset, adresa MAC, inelele de
  descriptori pentru primire și trimitere (32 × 2 KiB), cu așteptare activă. `send(cadru)`, `receive()`; comanda `net` din shell.
  Placa Intel I219 din ThinkPad (tot familia e1000e) are diferențe (PHY, registre) — se tratează după testul pe calculatorul real.
- **Test:** scenariile `net` (e1000e, implicită la q35) și `net-e1000`: o cerere ARP către poarta virtuală QEMU (10.0.2.2)
  primește răspuns. **Surse:** Intel 8254x Software Developer's Manual, Intel 82574 datasheet, RFC 826 (ARP).

## Wi-Fi (C-118, pasul W0: doar citire)

- `wifi/mod.rs` — comanda `wifi` / `wifi identifica` (P6-88): funcțiile Intel de clasă 02:80 din PCI (AX201 = `8086:43F0`, CNVi la
  `00:14.3` pe ASUS TUF F15): ID-uri, subsistem, revizie, integrat (magistrala 0 = CNVi) sau pe M.2, Command, starea D, BAR-uri,
  legătura PCIe, lista de capabilități; **doar dacă** firmware-ul a lăsat placa în D0 cu Memory Space pornit, cinci registre CSR
  (`HW_IF_CONFIG`, `RESET`, `GP_CNTRL`, `HW_REV`, `HW_RF_ID`) prin fereastra doar-citire a nivelului 0 GPU. Zero scrieri. Intră și
  în `test tot` (rândul „wifi”) și în `analiza` (componenta `wifi_adapter`). Pașii următori (W1–W4) în `docs/WIFI.md`.
- **Test:** scenariul `wifi` (fără placă → „nicio placa Wi-Fi Intel”; `wifi identifica --sim` citește dispozitivul QEMU `edu`
  prin fereastră: `HW_IF_CONFIG@000=010000ed`), `analiza-gpu` (componenta în JSON), `testtot`; decodarea testată la pornire.
- **Surse:** iwlwifi (`iwl-csr.h`, `iwl-prph.h`, `iwl-fh.h`, `fw/file.h`, `fw/api/ctxt-info.h`, `fw/api/alive.h`, `fw/api/cmdhdr.h`, `fw/api/rx.h`, `pcie/ctxt-info.c`, `pcie/trans-gen2.c`, `pcie/internal.h`; GPL-2.0 OR BSD-3) citit doar ca specificație — offset-uri și câmpuri, codul e scris de noi;
  PCI Local Bus / PCI Express Base. Firmware-ul Intel și driverul Windows nu se deschid (licența).
- `wifi/ieee80211.rs` (P6-TUF-91 pasul 1, pentru W2): cititorul cadrelor beacon / probe response (IEEE 802.11-2020 §9.3.3,
  §9.4.2): BSSID, SSID (sau „ascunsă”), canalul (DS Parameter Set, altfel HT Operation), securitatea din RSN / WPA / bitul
  Privacy (deschisă, WEP, WPA, WPA2, WPA3, WPA2/WPA3, Enterprise, OWE). Un cadru cu elemente care trec de capăt e refuzat întreg.
  `report_line` = rândul pentru hub: doar numărul de rețele și canalele, niciodată nume sau adrese.
  **Test:** la pornire (build-urile de test), cu cadre construite de test: 9 feluri de securitate, rețele ascunse, probe
  response cu HT Control, 7 cadre stricate refuzate.
- `wifi/fw.rs` (pasul 2, pentru W1): citirea fișierului de firmware `.ucode` doar ca „cutie”: antetul (`IWL\n`), lista de
  înregistrări TLV cu lungimile verificate, secțiunile de memorie (primul procesor, al doilea, paginare, după separatori),
  versiunea, capabilitățile, numărul de canale de scanare. Conținutul firmware-ului nu se citește niciodată. Fișierul e primit doar
  dacă suma lui SHA-256 e cea scrisă de Adrian în `/usb/firmware/SUME.txt` (formatul `sha256sum`) și dacă e pentru
  versiunea API 77. Testele folosesc o imagine **inventată** (`build_test_image`, același format, octeți aleși de noi).
  **Test:** la pornire: imaginea bună, suma bună / lipsă / greșită, altă versiune, 5 fișiere stricate.
- `wifi/regs.rs`, `dma.rs`, `pornire.rs` (pasul 3, W1): pornirea firmware-ului pe familia 22000 (AX201 = Qu / QuZ).
  - Pașii: placa gata (`NIC_READY`, altfel `PREPARE` și încă o încercare), ceasul MAC (`INIT_DONE` → `MAC_CLOCK_READY`),
    inelele RX (64 de descriptori, 56 de buffere de 4 KiB, starea) și inelul de comenzi (32 de TFD-uri lungi), structura
    „context info” (1792 de octeți) cu secțiunile firmware-ului copiate în memoria DMA (LMAC, UMAC, paginare), adresa ei în
    `CSR_CTXT_INFO_BA`, `UREG_CPU_INIT_RUN` = 1 prin registrele PRPH, apoi ALIVE pe inelul RX (cel mult 1 s): starea `CAFE`
    și versiunile LMAC / UMAC.
  - `stop`: întreruperile mascate, `SW_RESET`, ceasul eliberat.
  - Memoria DMA e un singur bloc continuu între 16 MiB și 4 GiB, păzit (`frame::pin`, „wifi”) și păstrat pentru pornirile
    următoare. Paza refuză oricum eliberarea paginilor pe care placa le-ar putea citi.
  - Radioul nu emite nimic.
  - **De verificat pe placă** (nu erau în părțile citite din specificație; placa imitată folosește aceleași valori):
    - biții `NIC_READY` / `PREPARE` / `PREPARE_DONE` și felul în care se așteaptă;
    - forma registrului `HBUS_TARG_WRPTR` pentru cozile de comenzi;
    - antetul pachetelor RX (lungimea în biții 0–13, aliniere la 64 de octeți);
    - bitul `HAP_WAKE` (driverul Linux folosește varianta „L1A”, a cărei valoare nu era în fișierele citite).
- `wifi/imitata.rs` (doar build-urile de test): placa imitată. Răspunde la registrele pornirii, citește din memoria DMA
  context info și copiile secțiunilor, le compară cu fișierul de firmware, apoi scrie ALIVE pe inelul RX. Modurile ei:
  bună, `tacuta` (fără ALIVE), `negata` (fără `NIC_READY`), `stricata` (o copie diferă → ALIVE cu starea `DEAD`).
  **Test:** scenariul `wifi-pornire` (`wifi porneste --sim [tacuta|negata|stricata]`): pornirea reușită cu versiunile din
  ALIVE, cele trei refuzuri cu motivul lor, placa oprită la sfârșit în toate cazurile.
- `wifi/comenzi.rs`, `scanare.rs` (pasul 4, W2): comenzile și scanarea **pasivă**.
  - **Comenzile:** un buffer cu antetul „lat” (cmd, grup, secvență, lungime, versiune) și datele. Un TFD lung pe coada 0 arată
    spre el, iar `HBUS_TARG_WRPTR` anunță placa. Comenzile vechi (grupul 0) pleacă în grupul „lung” 1. Răspunsul are aceeași
    secvență. Pachetele cu bitul 15 al secvenței sunt notificări și se păstrează pentru cine le așteaptă.
  - **După ALIVE:** `INIT_EXTENDED_CFG` (grupul 2, id 3, `IWL_INIT_NVM`), `NVM_ACCESS_COMPLETE` (grupul 0xC, id 0), apoi
    notificarea `INIT_COMPLETE`. Urmează `TX_ANT_CONFIGURATION` și `SCAN_CFG` (forma redusă, lanțurile).
  - **`SCAN_REQ_UMAC`:** forma versiunilor 14–17, 1940 de octeți. Versiunea e citită din tabelul de versiuni al
    firmware-ului (înregistrarea TLV 48); altfel driverul refuză cu versiunea găsită. Cererea are steagurile
    `PASS_ALL | NTFY_ITER_COMPLETE | FORCE_PASSIVE`, 110 TU pe canal, 13 canale de 2,4 GHz și 25 de 5 GHz. Nicio cerere
    probe nu pleacă.
  - **Cadrele auzite:** vin ca `RX_MPDU` (descriptor de 48 de octeți, apoi cadrul, cu 2 octeți mai târziu dacă e PAD) și
    trec prin `ieee80211::parse`. Pentru fiecare BSSID se păstrează semnalul cel mai puternic.
  - **Sfârșitul:** `SCAN_COMPLETE_UMAC` cu starea 1 (terminată). După 10 s fără ea, driverul trimite `SCAN_ABORT_UMAC` și
    oprește placa.
  - **De verificat pe placă:** numărul înregistrării TLV a versiunilor (48), banda în steagurile canalului, semnalul din
    energiile lanțurilor (-energie = dBm) și forma comenzii de antene (o mască de 32 de biți).
  - **Test:** la pornire (cererea, citirea `RX_MPDU`) și scenariul `wifi-scanare` (`wifi scaneaza --sim`). Placa imitată aude
    4 rețele inventate (una ascunsă), fiecare de două ori, plus un cadru tăiat. Driverul le arată după semnal, ignoră cadrul
    stricat și scrie rândul de raport fără nume: „4 retele; canale: 1, 6, 11, 36”.

## Plăci video (nivel 0, doar citire)

- `gpu.rs` — comanda `gpu` (P6-11, comanda C-12): plăcile de clasă 03 din PCI (furnizor, model, subsistem, Command, starea
  de alimentare, BAR-uri citite din configurație — fără dimensionare, Resizable BAR doar citit) și, **doar la NVIDIA**, două
  registre publice de identitate: `NV_PMC_BOOT_0` (BAR0+0x0) și `NV_PMC_BOOT_42` (BAR0+0xA00) → cipul (de ex. `0x174` = GA104).
  **Zero scrieri:** nicio scriere în configurația PCI (nu pornim „Memory Space”, nu schimbăm starea D), iar pagina de registre se
  mapează la `0xFFFF_C100_0000_0000` **fără drept de scriere** și fără cache, apoi se demapează. `gpu plan` = pașii ferestrei de pe workstation.
- **Test:** scenariul `gpu` (VGA-ul QEMU → „nicio placa NVIDIA”, `gpu plan`, `log gpu`) + `tools/after-gpu.sh` (sursa nu conține
  nicio funcție de scriere); scenariul `gpu-ro` (o scriere prin fereastra de registre dă page fault); `test_gpu_decode` (decodarea
  BOOT_0/BOOT_42 pe valori cunoscute). Calea NVIDIA nu se poate rula în QEMU: se verifică doar pe workstation.
- **Surse:** specificațiile PCI / PCI Express (antet, BAR-uri, capabilitatea extinsă 0x15); documentația publică NVIDIA
  (open-gpu-doc) și antetele MIT `dev_boot.h` din open-gpu-kernel-modules, citite doar pentru adresele și câmpurile celor două
  registre. Niciun cod copiat. Patch-ul proiectului Cyber-GPU nu a putut fi citit (repo privat) — comanda e scrisă de la zero.
- **Cyber-GPU (P6-19, comanda C-16):** `gpu identifica` trece acum fiecare placă video și prin bibliotecile proiectului Cyber-GPU
  (același autor; MIT până la commit-ul lor `8313973`, apoi proprietar ca OS-ul — C-33; fixate pe commit-ul `41e44ba` = tag-ul lor `stabil-2026-10-23`, în `kernel/Cargo.toml`): `nvidia-ga104::probe`
  (configurația PCI, modelul, BAR0) și, la o placă cunoscută (RTX 3070 Ti `10de:2482`), citirea BOOT_0/BOOT_42 prin aceeași fereastră
  fără drept de scriere. Biblioteca vede placa doar prin două adaptoare din `gpu.rs` (`ReadOnlyConfig`, `ReadOnlyWindow`):
  **orice scriere cerută de bibliotecă e refuzată și numărată** (rândul final: „adaptorul cyber-gpu a refuzat 0 scrieri”).
  Plăcile pe care biblioteca nu le cunoaște rămân pe calea veche (P6-11).
  `gpu identifica --sim` există **doar în build-ul de test** (funcția `test-gpu-sim`, cu `gpu-sim`): același drum pe modelul plăcii de
  pe workstation (datele inventarului K0: `10de:2482` la `b3:00.0`, BAR0 16 MiB, BAR1 256 MiB, BAR3 32 MiB); fiecare rând începe cu
  **SIMULARE**, iar dimensionarea BAR-urilor (care scrie) se face doar în model.
  Test: scenariile `gpu` (calea reală în QEMU → „nicio placa NVIDIA”, `--sim` refuzat în build-ul obișnuit) și `gpu-sim`;
  `tools/after-gpu.sh` verifică în sursă că adaptoarele doar refuză (și că dimensionarea apare doar în blocul de simulare).
- **`gpu gfw` și `gpu vbios` (P6-21, comanda C-19):** pașii I2 și I3 din Cyber-GPU (fixat acum pe `9ac89b8`, P6-46; înainte pe `3286a3b`, P6-44; înainte pe `4e6f747`, P6-42; înainte `9597863`, P6-40; înainte `aee06c4`, P6-37; înainte `2c9c90c`, P6-35, `8313973`, P6-31, și `dac2e32`; ramura lor
  `g0-g2-fundatie`), **doar citire**. `gpu gfw` așteaptă (max 4 s) ca firmware-ul plăcii să termine pornirea: rundele, timpul,
  `PRIV_LEVEL_MASK`, progresul (gata = `0xff`). `gpu vbios` citește VBIOS-ul prin fereastra PROM (BAR0 `0x300000`, 1 MiB): imaginile
  (offset, tip PCI-AT/EFI/FWSEC, mărime), tabela BIT și jetonul 0x70, numărul de citiri (max 300 000, 2 s). Ambele au nevoie de primii
  4 MiB din BAR0: adaptorul `ReadOnlyBar0Window` îi mapează **pagină cu pagină**, la aceeași adresă privată, fără drept de scriere și
  fără cache; orice scriere cerută de bibliotecă e refuzată și numărată (rândul final „0 scrieri in placa”). Ceasul = TSC.
  Placa trebuie recunoscută de `nvidia-ga104::probe` și să aibă Memory Space pornit de firmware (nu-l pornim noi).
  Test: `gpu-sim` (`gpu gfw --sim`, `gpu vbios --sim` pe modelul `gpu-sim`, marcate SIMULARE), `gpu` (QEMU → „nicio placa NVIDIA”),
  testul de pornire `test_bar0_window` (fereastra de 4 MiB pe framebuffer-ul QEMU: aceleași valori ca o citire directă, 5 pagini
  mapate pe rând, demapată la sfârșit), `tools/after-gpu.sh` (verifică **toate** adaptoarele). Nimic nu e testat pe RTX 3070 Ti.
- **`gpu vbios --detalii` (P6-31, comanda C-31):** diagnosticul VBIOS doar citire din Cyber-GPU (`nvidia_ga104::vbios_diag::diagnose`,
  C-30), prin același adaptor `ReadOnlyBar0Window` și același buget ca `gpu vbios`: pentru fiecare imagine offsetul, semnătura
  (`aa55` / `4e56` „NV” / `bb77`), PCIR (vendor, device, clasă, tip cod, lungime, blocuri, „ultima”), NPDE; la o ruptură primii 16 octeți
  și unde s-a reluat; semnăturile de după ultima imagine; tabela BIT; rezumatul cu „criteriul I3” și numărul de scrieri (mereu 0), apoi
  rândul obișnuit „0 scrieri in placa”. Toate rândurile merg și în jurnal (deci și în `raport`, la „jurnal gpu”).
  Test: `gpu-sim` (`gpu vbios --detalii --sim` pe lanțul sintetic de tip ASUS, cu imaginile „NV” la `0x24600`, ca pe placa din
  workstation) și `gpu` (calea reală în QEMU → „nicio placa NVIDIA”, opțiune greșită refuzată). În sesiunile programate `cyber-gpu`
  vine din copia din hub: `tools/cyber-gpu-local.sh` (B-005).
- **`gpu fwsec` și `gpu firmware` (P6-35, comanda C-38):** Cyber-GPU fixat pe `2c9c90c` (față de `8313973` doar adăugări).
  `gpu fwsec` = pasul I3b: după `vbios::read_layout`, `fwsec::locate` pe aceeași fereastră doar-citire; rândurile vin din
  `FwsecLocation::lines()` (imaginile FWSEC, tabela PMU, descriptorul v3, semnăturile, „criteriul I3b”); ucode-ul nu e citit.
  `gpu firmware` = pasul I4: citește pe rând cele 4 fișiere GSP 570.144 din `/usb/firmware/nvidia/ga102/gsp/` (+ `LICENCE.nvidia`) și spune
  pentru fiecare: lipsă / altă mărime / altă sumă SHA-256 / oficial + antetul citit de parserul nostru; **niciun acces la placă**; un singur
  fișier în memorie odată (cel mai mare ~64 MB). Fișierele NVIDIA nu intră niciodată în repo, în teste sau în arhiva stick-ului.
  Test: `gpu-sim` (`gpu fwsec --sim` pe lanțul de tip ASUS cu FWSEC → „criteriul I3b: TRECE”; `gpu firmware --sim` pe fișierele de probă
  `gpu_sim::fw_stick` → „criteriul I4: TRECE (fisiere oficiale 4/4, antete citite 4/4)”) și `gpu` (în QEMU: „nicio placa NVIDIA”, 4 × „LIPSESTE”).
  Verificat o dată, de mână, cu un stick de test de 128 MiB cu fișiere false de mărimea oficială (gsp de 63.571.696 octeți): 4 × „ALT CONTINUT”, fără probleme de memorie.
- **Fixarea `aee06c4` (P6-37, comanda C-42):** Cyber-GPU după C-39 — antetele `booter_load`, `booter_unload` și `bootloader` citite după forma
  fișierelor oficiale 570.144 (`bin_size` nu e mărimea fișierului). Față de `2c9c90c` doar adăugări; codul `gpu firmware` din OS neschimbat.
- **Capătul WPR2 după I6 (P6-44, comanda C-61):** Cyber-GPU fixat pe `3286a3b` (= `af02bea` + documentație; față de `4e6f747` doar adăugări în
  `nvidia-ga104` și `gpu-sim`). `falcon::check_frts` acceptă capătul WPR2 și ca „ultima pagină de 4 KiB” (placa, 3 nov) și numește registrul
  greșit (LO sau HI). După I6 (`gpu i6 --scrie`, pasul `i6-fwsec-frts` din `gpu lant`), reușit sau nu, OS-ul citește LO/HI cu
  `falcon::check_frts_detail` (3 citiri, fără permis de scriere) și scrie „WPR2 citit dupa I6: LO … HI … (capat: ultima pagina / exclusiv)”
  sau motivul exact. Test: `gpu-i6`, `gpu-tur` (modelul scrie HI ca ultima pagină).
- **Capătul WPR2 = ultimul bloc de 128 KiB (P6-46, comanda C-66):** pe placă (4 nov, `os-222`) HI-ul scris de FWSEC a fost începutul ultimului
  bloc de 128 KiB al zonei FRTS (FWSEC-FRTS reușit, verificarea veche îl refuza). Cyber-GPU fixat pe `9ac89b8`: `check_frts` acceptă forma; rândul
  „WPR2 citit dupa I6” vine din `falcon::read_frts_after_i6` (3 citiri de stare, în jurnal, fără permis — înainte era refuzat de politica de siguranță)
  și numește forma: „exclusiv” / „ultima pagina de 4 KiB” / „ultimul bloc de 128 KiB”. Teste: `gpu-i6`, `gpu-tur` (modelul scrie HI ca placa).
- **`gpu tur` și `gpu lant` (P6-42, comanda C-55, fișierul `gpu_tur.rs`):** Cyber-GPU fixat pe `4e6f747` (≥ `911e6d0`; față de
  `9597863` doar adăugări: `read_tour`, `chain`, `board_compare`, `gpu_sim::observed`). Schița lor: `integration/cyber-universe/C-54_gpu-tur-si-lant.md`.
  - `gpu tur` = **doar citire**: `read_tour::run_tour` prin adaptorul de configurație doar-citire și fereastra BAR0 de 16 MiB doar-citire;
    un rând `fapt <cheie> = <valoare>` pe fiecare fapt (formatul pe care îl citește `compara_raport` din Cyber-GPU), apoi „0 scrieri”.
    E pe lista albă a modului automat (C-53). Jurnalul pe loc pe stick, ca la `gpu pregatire-i6`.
  - `gpu lant` (cere `DA`; refuzat în modul automat): `chain::run_chain(WINDOW_CHAIN, ..)` — pregătirea I6, Bus Master pornit, FWSEC-FRTS
    (aceleași funcții ca `gpu i6 --scrie`, `i6_falcon` fără partea de Bus Master), I7 (blocat în plan: lanțul se oprește singur), Bus Master
    pus la loc, turul după. Ordinea și regulile de oprire sunt ale driverului. Scrierile: doar în build-ul `gpu-scrie`; în rest lanțul rulează
    doar citire (se oprește înainte de Bus Master, apoi turul).
  - **P6-55 (C-71, cyber-gpu `a2f9736`):** `gpu lant` folosește lanțul complet al ferestrei, `run_chain_ready(WINDOW_CHAIN_FULL,
    READY_FOR_WINDOW, ..)` (13 pași, I6 → primul calcul). OS-ul are pașii până la `i6-wpr2-citit` (WPR2 citit după I6 doar cu citiri,
    `falcon::read_frts_after_i6`, verificat față de regiunea FRTS cerută) plus Bus Master la loc și turul; I7–I10 nu sunt încă în OS, deci
    lanțul se oprește cinstit la `i7-booter-gsp` („pas fara implementare in OS”). Nicio scriere nouă. Liniile `pas <id>: ok|ESEC` ajung în
    jurnalul de pe stick după accesele pasului (cum cere `chain_log` din cyber-gpu).
  - **P6-56 (C-72, cyber-gpu `20b4a3b`):** I7 (`gpu_i7.rs`), I8 (`gpu_i8.rs`), golden + I9 (`gpu_golden.rs`) și **I10 (`gpu_i10.rs`)**:
    `add64` (programul compilat de cyber-gpu cu NAK, copiat în `gpu_prog/add64.sm86.sass`, verificat de `tools/after-gpu.sh` că e
    același fișier) pe canalul de lucru: bufferele în VRAM, tabelele, invalidarea TLB, apoi **soneria canalului `0xBB0090`** o singură dată
    prin gardul ei (`gpu_i6::hw::DoorbellFence`: doar acel registru, doar jetonul primit de la GSP-RM), semaforul și rezultatul citite prin
    fereastra VRAM și comparate bit cu bit cu procesorul; apoi costul unei lansări (16 lansări cu marcă de timp, `launch_cost`).
    În `--sim` placa e modelul `gpu-sim` (procesorul de comenzi rulează canalul la sonerie): lanțul trece tot. **Pe placă: neîncercat.**
  - **P6-58 (cyber-gpu `60740a3`):** înainte de golden, WPR2 e recitit (2 citiri, fără scrieri) și zona VRAM vine din
    `FbLayout::free_after_i7`: dacă Booter a pus WPR2 altundeva decât a cerut `GspFwWprMeta`, golden se oprește înainte de prima scriere în VRAM.
    În `--sim`, Booter-ul modelului lărgește singur WPR2 din `GspFwWprMeta`-ul nostru (P6-59, cyber-gpu `657e209`), ca placa din 5 nov (`0x1f4100000..0x1ffee0000`); `gpu tur --sim` arată și refuzul pe un WPR2 nelărgit.
  - **P6-62 (C-83, cyber-gpu `bc2f22b`):** lanțul = `WINDOW_CHAIN_C83`; **I11 și I12 (`gpu_i11.rs`)** după I10. I11: copiere mare
    RAM → VRAM → RAM (8 MiB pe placă; 1 MiB în `--sim`, același cod) prin `copy_b128`, cu PTE-uri spre paginile DMA ale OS-ului
    (o arenă fixată `gpu-i11`, ~19 MiB sub 4 GiB, folosită doar de acești pași), verificată bit cu bit + 3 cuvinte VRAM prin fereastră +
    viteza din ceasul plăcii. I12: y = W·x (Q8_0 3072×768) sus/`q8_matvec`/jos, judecat de `q8_matvec::judge`. Niciun registru nou
    (fereastra VRAM + soneria canalului, ca I10). I13: un strat Kronos (E 768 / 12 capete pe placă; E 128 / 4 în `--sim`, același cod) —
    greutățile + spațiul de lucru urcate cu o singură copiere I11, apoi 4 poziții × 16 lansări (`kronos_layer::token_launches`), x comparat cu
    `gpu_compute::layer::step_cpu`. **I14 (`gpu_i14.rs`)**: modelul de control al lui Kronos întâi (`mic_q8_0.kgr`, 840 KB, greutăți la
    întâmplare; pe placă `/usb/kronos/`, pe discul de test `/disk/kronos/`), SHA-256 verificat față de `vectori.json`, citit cu cititorul KGR1
    din același fișier (al nostru, după `format_greutati.md` din hub); greutăți + spațiu de lucru + logit-uri urcate în bucăți de ≤ 8 MiB prin
    arena I11; pentru cele 3 texte de control: fiecare poziție = 35 lansări (`kronos_model::token_launches`) + o copiere a logit-urilor jos,
    o sonerie pe simbol; logit-urile judecate de `kronos_model::judge` față de `gpu_compute::model::step_cpu`, argmax-ul și cele 5 simboluri
    greedy față de vectorii lui Kronos. #513 (P6-60) rulează prin `kronos --gpu`, care îl alege implicit de pe stick. Lanțul trece acum până la capăt în `--sim`.
    **P6-66 (C-87 pct. 1, cyber-gpu `34a9793`):** bucla de texte merge acum prin `kronos_gen::Generation` (o trimitere pe poziție, `TokenRunner` =
    `BoardRunner`, fiecare poziție judecată de `CpuCheck` = motorul de pe procesor; oprire la prima eroare, nimic trimis după) și dă rândul
    de viteză din ceasul plăcii (`generare (placa|SIMULARE): … simboluri/s`). Înainte de urcare: `VramBudget::of_model` față de
    `vram_free()` (rezervă 4 MiB), refuz cinstit dacă nu încape. Pentru 24 de straturi zona de comenzi ar trebui 32 KiB (acum 16, ajunge pentru #513).
    **P6-94 (C-139, cyber-gpu `db34429`, după os-305: I9–I13 trec pe placă, I14 „argmax diferit”):** `BoardRunner` dă și cele 4 operații ale
    diagnosticului (`kronos_diag::TokenIo`: `submit` codat cu `kd::encode`, `read` prin fereastra VRAM, `write` prin colector, `journal`).
    Înaintea textelor, **scara** (`kd::ladder`) trimite primul simbol ca în os-305 (proba de control), apoi cu reparația (golirea cache-urilor
    înaintea fiecărei lansări), apoi rezervele, scrie rândurile `i14d` în jurnal și alege felul textelor; `kronos --gpu` folosește același fel.
    Copierea logit-urilor e ultima lansare a listei (`kl::copy_launch`). Argmax-ul față de `vectori.json` se verifică după judecata față de
    procesor; la o poziție care nu trece: `kd::explain` (+ `kd::locate`), iar dacă doar copierea în RAM e greșită textul o ia de la capăt cu
    logit-urile din VRAM — pasul raportează atunci ESEC cu motivul (o ocolire nu e reparație). `gpu lant --sim --date-vechi` (doar în build-ul
    de test) pornește ipoteza „date vechi” în modelul gpu-sim: scenariul `gpu-i14d` + `tools/after-gpu-i14d.sh`.
    **P6-95 (C-141, cyber-gpu `3a23dc0` = C-142, după os-306: I0→I14 trece pe placa reală):** zona de comenzi 32 KiB (`PUSH_BYTES`; #513 =
    9.440 B pe simbol cu invalidare înaintea fiecărei lansări); înainte de urcare `kronos_speed::ModelLimits::check` (zona de comenzi, pasul
    înregistrărilor, VRAM-ul; refuz cu motivul, nimic urcat); contoarele `kronos_speed::Speed` (urcarea pe bucăți, fiecare poziție cu ceasul
    OS-ului, fără verificarea pe procesor) + timpul motorului procesorului (`step_cpu`). Pentru `kronos --gpu`: rândurile `kg` (modelul,
    cerute, generate, primul simbol diferit de procesor, abaterea) și `kv` (viteza) în gpu-jurnal + 4 rânduri de viteză pe ecran. `kronos --gpu`
    rulează lanțul cu I9 `c135` (`gpu_tur::KRONOS_I9`; `gpu lant` fără opțiune neschimbat). Memoria nucleului poate crește până la 1 GiB.
    Test: `kronos-gpu` + `tools/after-kronos-gpu.sh` (rândurile `kg`/`kv` în I14).
    **P6-97 (C-146, cyber-gpu `e74b418` = C-145, după primul ciclu automat os-307: 3,10 simb/s cu driverul față de 43,93 doar lansările):**
    doar pentru `kronos --gpu`, nimic schimbat în ce primește placa: (1) jurnalul pe loc e `Journal::with_live_sink` — rândurile de rutină
    (fereastra VRAM, invalidarea TLB, soneria și notele lor) sunt ținute în memorie cu ora lor și scrise pe stick o dată pe simbol, într-o
    singură scriere; orice alt rând golește tot pe loc (fără rutină = exact ca înainte); (2) umbra sloturilor de lansare
    (`kronos_fast::WriteShadow`): un simbol scrie (și recitește) doar cuvintele schimbate; după texte sloturile se recitesc o dată și se
    compară cu umbra (rândul `kt umbra …`); (3) timpul pe simbol pe bucăți (`kronos_fast::TimeSplit`: placă / driver / jurnal / ecran +
    verificarea pe procesor) în rândurile `kt …` și în ieșire, deci și în raportul ciclului. `kg`/`kv` și comanda rămân ca în os-307. Modelul
    de control I14 și scara nu folosesc nimic din acestea. Test: `kronos-gpu` + `tools/after-kronos-gpu.sh` (rândurile `kt` în I14, umbra 0).
    **P6-99 (C-148 punctul 2): verificarea după placă cu motorul rapid al OS-ului.** `kronos --gpu` din `/bin/kronos` (cererea cu
    `verificare os`) rulează textul cu `Generation::run_check_after`: întâi toate pozițiile pe placă (logit-urile păstrate), apoi
    fiecare poziție, în ordine, judecată în nucleu cu aceeași regulă (`kronos_model::judge`) față de logit-urile motorului rapid
    al programului (`OsCheck` ↔ `gpu_tur::kronos_wait`/`kronos_answer`, apelurile 43/45; cel mult 60 s pe poziție, fără răspuns =
    eroare). Prima poziție refuzată = oprirea, simbolurile de după se aruncă. La refuz, motorul de referință (`step_cpu`) rulează
    până la poziția refuzată: dacă el trece logit-urile plăcii, rândul spune că diferența e între motoare, nu de la placă; altfel
    diagnosticul C-139 ca înainte, pe logit-urile chiar ale acelei poziții. Rânduri noi (alte nume decât `step_cpu`): `kv verificarea
    dupa placa median …`, `kv pozitii pe secunda x100 (verificarea dupa placa)`, `kv simboluri pe secunda x100 cu verificare …`.
    `kronos --gpu --verificare-nucleu` = verificarea veche între simboluri. Modelul de control I14 rămâne pe motorul de referință.
    **P6-110 (C-155 punctul 1, cyber-gpu `6f0fdbf`): P3, lista lipită** (88 de lansări pe simbol la #513 în loc de 196, programul
    `q8_fused`), oprită implicit: doar ciclul cu `test-placa … --lipit` (`gpu_tur::FUSED_IN_CYCLE`; în build-ul de test `gpu lipit-sim on|off`).
    Atunci același text rulează de două ori (lista simplă, apoi cea lipită, `kd::send_token_list`, `kp::token_kinds_fused`) și rândurile
    `kt lista: lipita (…)`, `kt lipit fata de simplu: identice / N diferite (max |d|)`, `… simbolurile generate identice`. Test: `kronos-gpu-lipit`.
    **P6-114 (C-155 punctul 2, cyber-gpu `139b145`): LayerNorm nou.** Doar în ciclu cu `test-placa … --ln-nou`
    (`gpu_tur::LN_NEW_IN_CYCLE`; în build-ul de test `gpu lipit-sim ln`): #513 rulează de două ori pe același text, lista lipită cu
    LayerNorm vechi, apoi `TokenList::FusedLn` (programul `layernorm256`, 256 de fire, `shfl` + barieră); comparate cu pragul notei
    (aceleași simboluri, abaterea sub 1e-4): rândurile `kt ln nou fata de vechi: …` în ieșire și jurnal, `kt lista` = 3. Test: `kronos-gpu-ln`.
    **P6-120 (propunerea centrului 21 nov 19:25; nota Cyber-GPU `C-157_P2d_os-331.md`): LayerNorm nou implicit în ciclu.** `test-placa`
    fără opțiune de listă = doar `TokenList::FusedLn` (`gpu_tur::LN_ONLY_IN_CYCLE`, `kt lista` = 4; build de test: `gpu lipit-sim ln-singur`);
    `--ln-vechi` = lista lipită cu LayerNorm vechi singură (ca os-329 … os-335). Rândul `kt lista: … singura (88 lansari …)` (numărul
    cuprinde copierea logit-urilor); cu două rulări, rândul `kt rularile:` (mediana fiecărei rulări; `viteza` = toate rulările, `kt`/`kp`/
    dieta/amprenta = ultima). În raportul ciclului: `amprenta fata de referinta: LayerNorm nou (0x46a07914) / vechi (0xda9ae084)`.
    Test: `kronos-gpu-ln-singur`.
    **P6-117 (C-161 punctul 2, C-160 punctul 1, cyber-gpu `3199fa2`): P8, primul calcul cu circuitele speciale.** Doar în ciclu cu
    `test-placa … --p8` (ultima opțiune; `gpu_tur::P8_IN_CYCLE`; în build-ul de test `gpu p8-sim on|off`): după textele lui #513 și
    copierea VRAM → VRAM, `gpu_i14::mma16_probe` verifică SHA-256 al lui `mma16_f16` (Mesa NAK 26.3.1), îl urcă în VRAM, pune cbuf-ul
    (0x800 octeți) și QMD-ul într-o pagină VRAM și trimite cele 6 seturi din `mma16_probe::SETS`, câte o trimitere, pe pagina de RAM a
    logit-urilor (A, B, C, D = NaN); D citit înapoi e judecat pe procesor (`judge_set`, toleranța scrisă) → rândurile `kt mma16 …` în
    jurnal și `mma16 …` + `P8 (mma16): TRECE / NU TRECE / NU A TERMINAT` în ieșire și în răspunsul ciclului. Placa care nu termină un
    set oprește proba (fără reîncercare); o eroare aici nu strică rezultatul lui #513. Test: `kronos-gpu-p8`.
    **P6-200 (pista B1, cyber-gpu `ebbb3af`): proba int8 pe circuitele speciale.** Cu `test-placa … --p8 --p8-s8` (doar imediat
    după `--p8`; `gpu_tur::P8_S8_IN_CYCLE`; în build-ul de test `gpu p8-sim s8`): după P8, dacă P8 a terminat,
    `gpu_i14::mma16_s8_probe` verifică SHA-256 al lui `mma16_s8`, îl mapează cu pagina de pază și trimite 11 seturi (8 aleatoare,
    3 margini; aceeași pagină de RAM și aceeași cale ca `mma16_f16`, `cbuf_s8` / `qmd_s8`); D (umplut cu `0x7fff_fff7`) e judecat
    bit cu bit față de `gpu_compute::mma_s8::mma16_s8_ref` → `mma16_s8 set …: ACEIASI BITI / DIFERA …` și
    `proba mma16_s8: TRECE / NU TRECE / NU A TERMINAT`. Test: `kronos-gpu-p8-s8`.
    **P6-284 (C-169 I2, nota Cyber-GPU `B1_mm-s8.md`): înmulțirea pe 8 biți `mm_s8`.** Cu `test-placa … --mm-tc … --mm-tc-s8`
    (ultimul dintre sufixele probei `mm_tc`, doar într-un rând cu `--mm-tc`; `gpu_tur::MM_TC_S8_IN_CYCLE`; în build-ul de test
    `gpu mm-tc-sim s8`): imediat înaintea probei `mm_tc`, `gpu_i14::mm_s8_probe` verifică SHA-256 al lui `mm_s8`, îl mapează cu
    pagina de pază și îl lansează ca `mm_tc128` (blocuri de 256, `mm_s8::grid`, 16 KiB partajați, cbuf-ul lui `mm_tc`). Întâi 50 de
    seturi mici în RAM (formele T231b × 8 opțiuni TA/TB/BIAS + extremele T231c), C și garda umplute cu `0x7fff_fff7`, judecate bit cu
    bit față de `gpu_compute::mma_s8::mm_s8_ref`; apoi, doar dacă toate trec, formele #513 qkv-513 / -dx / -dw în VRAM (intrările
    urcate și recitite), 5 lansări fiecare, 6 rânduri din C + garda judecate față de oracol → `mm_s8 … ACEIASI BITI`,
    `proba mm_s8: TRECE / NU TRECE / NU A TERMINAT`, `kt mm_s8 <forma> … median ns … TOPS`. Test: `kronos-gpu-mm-s8`.
    **P6-286 (C-169 I3, nota Cyber-GPU `C-169_I3_mm-s8-v9.md`, `a66d508`): 8 biți pe scheletul v9.** Cu `… --mm-tc … --mm-tc-s8-v9`
    (după `--mm-tc-s8`, doar într-un rând cu `--mm-tc`; `gpu_tur::MM_TC_S8V9_IN_CYCLE`; în build-ul de test `gpu mm-tc-sim s8v9`):
    imediat înaintea probei `mm_tc`, `gpu_i14::mm_s8_v9_probe` verifică SHA-256 al lui `mm_s8_v9n_nt` (propus, 128 × 64) și
    `mm_s8_v9_nt` (comparație, 128 × 128), le mapează cu pagina de pază și le lansează cu QMD-ul lor la treapta 100 KiB. Ambii
    operanzi cu K pe rând (doar `TB`, +`BIAS`). Întâi cele 14 seturi mici ale notei (T322b–d) pe fiecare program pe care îl încap
    (27 de rulări), bit cu bit față de `mm_s8_ref`; apoi, doar dacă toate trec, qkv / dX / dW întregi în VRAM (urcate și recitite
    o dată), trei rulări (îngust @100k, lat @100k, îngust @64k) × 5 lansări, benzile + garda judecate →
    `proba mm_s8_v9: TRECE …`, `kt mm_s8_v9n_nt@100k <forma> median ns`. Test: `kronos-gpu-mm-s8-v9`.
    **P6-293 (C-168 v10 F3b, nota Cyber-GPU `C-168_V10_F3b_pas-v10.md`, `43a11d3`): v10 în pas.** Cu
    `… --pas-treapta --pas-v9-nt-plin --pas-v10` (`gpu_tur::TRAIN_513_V10_IN_CYCLE`; în build-ul de test
    `gpu pas-dw-sim nt-plin-v10`): `train_513_resident` încarcă 4 programe (`mm_tc_v10_nt` / `mm_tc_v10n_nt` = binarele os-535,
    `ln_fwd_h16`, `f16_copy`; SHA-256 întâi), ia o zonă nouă de VRAM pentru copiile f16 (mărimea din `v10_step::plan` pe lista
    pasului 1; ~123 MiB la lot 6; „NU A RULAT” dacă nu încape cu rezerva) și, la fiecare pas, după împachetarea P3p,
    `v10_step::finish` rescrie zona pe loc: cele 13 `_nt` pe v10, cele 13 `ln_fwd` pe `ln_fwd_h16`, 13 `f16_copy` după copiile
    lotului. Zona de control și numărul de lansări au marginea `straturi + 1`. Profilul pe programe e sărit (are alte nume).
    Testat: `kronos-gpu-antrenare-513-v10` (SIMULARE, ACELEAȘI NUMERE față de oracol).
    **P6-301 (C-169 S4d, nota Cyber-GPU `C-169_S4d_pas-q8.md`, `7a61c9e`): pasul întreg pe 8 biți.** Cu
    `… --pas-treapta --pas-v9-nt-plin --pas-q8 [--pas-q8-v2]` (`gpu_tur::TRAIN_513_Q8_IN_CYCLE` / `_V2_`; în build-ul de test
    `gpu pas-dw-sim nt-plin-q8 | nt-plin-q8-v2`), în locul lui v10: `train_513_resident` încarcă cele 8 programe (`q8_rows`,
    `q8_colmax`, `q8_cols_t` sau `q8_cols_t_v2`, `ln_fwd_q8`, `mm_s8_v9n_nt_rs` + cozile `_res` / `_geluf` / `_gelu`; SHA-256
    întâi), ia zona pe 8 biți în VRAM (mărimea din `q8_train::plan` pe lista pasului 1; ~181 MiB la lot 6) și, la fiecare pas,
    după împachetarea P3p, `q8_train::finish` rescrie zona pe loc: 144 de produse pe int8, 144 de copii ale greutăților la
    început, 264 de rotunjiri, 24 `ln_fwd_q8`. Profilul: `StepProfile::with_q8` (etapa `q8`). Verdictul pe datele reale la lot 2:
    oracolul Q3 al lui Kronos (Q1–Q4 din notă); la lot 6 doar numere finite (fără Q3). Sursa de inspirație: nota Cyber-GPU.
    Testat: `kronos-gpu-antrenare-513-q8` (SIMULARE, pierderea ≤ 2·10⁻³ față de oracolul procesorului).
    **P6-302 (C-169 S4e, nota Cyber-GPU `C-169_S4e_pas-q8-v10.md`, `2ffe510`): capul pe v10 peste pasul pe 8 biți.** Cu
    `… --pas-q8 [--pas-q8-v2] --pas-q8-v10` (`gpu_tur::TRAIN_513_Q8_V10_IN_CYCLE`; în build-ul de test `gpu pas-dw-sim
    nt-plin-q8-v10`): se încarcă și cele 4 programe ale lui `--pas-v10`; copiile f16 ale capului (tabelul simbolurilor +
    y-ul lui `lnf`, ~28,5 MiB la lot 6) au zona lor, mărită din `q8_train::plan_v10_head` după zona pe 8 biți. La fiecare
    pas: întâi `v10_step::finish` cu planul capului (`inainte:logit` pe `mm_tc_v10_nt`, `lnf` pe `ln_fwd_h16`, o
    `f16_copy` după copiile lotului), apoi `q8_train::finish` pe lista lui, cu `n_in + 1`. Profilul: `with_v10` apoi
    `with_q8`. Testat: `kronos-gpu-antrenare-513-q8-v10` (SIMULARE).

    **P6-307 (os-547): zona de comenzi 128 KiB.** `gpu_i10::PUSH_BYTES` = 128 KiB (era 32 KiB): pasul pe 8 biți are
    39 728 B de comenzi (827 lansări) și toate părțile unui pas stau în zonă deodată; generarea își socotește lotul tot pe
    32 KiB (`PUSH_BYTES_TOKENS`). La pasul 1 al #513 (două locuri) rândul `comenzile unui pas: … din zona de comenzi de …`.

    **P6-308 (C-168 v10 F4c-a, nota Cyber-GPU `C-168_V10_F4c_cap.md`, `4f6aba9`): capul legat înapoi pe f16.** Cu
    `… --pas-v10 --pas-v10-cap` (sau `--pas-v10-cap-dw`; `gpu_tur::TRAIN_513_V10_CAP_IN_CYCLE`; în build-ul de test
    `gpu pas-dw-sim nt-plin-v10-cap`): `mm_tc_v10_tn` / `mm_tc_v10n_nn_t2`, copia f16 a lui `dlogits`, `v10_head::plan`
    + `finish` după `v10_step::finish`, profilul `with_v10_head`. Testat: `kronos-gpu-antrenare-513-v10-cap` (SIMULARE;
    pe modelul mic capul nu încape în v10 și rămâne pe P3p).

    **P6-309 (C-168 v10 F3d + F4d, notele Cyber-GPU `C-168_V10_F3d_opt-h16.md` / `C-168_V10_F4d_xent-h16.md`, `52f81ea`).**
    `… --pas-v10 … --pas-v10-opt` (`gpu_tur::TRAIN_513_V10_OPT_IN_CYCLE`): `opt:pas` pe `opt_step_h16` (scrie și copiile f16
    ale greutăților; `v10_opt::plan` + `finish` ultimul pe zonă, tabelul de 208 B adăugat la zonă), cele 13 `f16_copy` ale
    greutăților trimise o singură dată, înaintea pasului 1, ca trimitere proprie (`ctx.rec`); profilul `with_v10_opt`.
    `… --pas-v10-cap --pas-v10-cap-x16` (`TRAIN_513_V10_X16_IN_CYCLE`): `eroarea` pe `xent_h16` (scrie ea copia f16 a lui
    dY), copia capului iese din pas (`v10_xent16::finish` după `v10_head::finish`); profilul `with_v10_xent16`. Testat:
    `kronos-gpu-antrenare-513-v10-opt` (SIMULARE, `gpu pas-dw-sim nt-plin-v10-cap-x16-opt`; pe modelul mic capul rămâne pe
    P3p, deci acolo rulează doar F3d).
    **P6-310 (C-168 v10 F4e, nota Cyber-GPU `C-168_V10_F4e_xent-o16.md`, `91ae844`):** `… --pas-v10-cap-x16
    --pas-v10-cap-o16` (`TRAIN_513_V10_O16_IN_CYCLE`): `eroarea` pe `xent_o16` — scrie doar copia f16 a lui dY, dY f32
    (192 MiB la lot 6) nu mai e scris și rămâne alocat (`v10_xent_o16::finish` după `v10_xent16::finish`, lista neschimbată);
    profilul `with_v10_xent_o16`. Testat în același scenariu (`gpu pas-dw-sim nt-plin-v10-cap-x16-o16-opt`).
    **P6-315 (C-168 v10 F4f, nota Cyber-GPU `C-168_V10_F4f_xent-r.md`, `d53c018`):** `… --pas-v10-cap-o16
    --pas-v10-cap-r` (sau `--pas-v10 --pas-v10-cap-r`, capul vine implicit; `TRAIN_513_V10_XR_IN_CYCLE`): `eroarea` pe
    `xent_r` — rândul de logit-uri citit o singură dată, ținut în registre (199), aceiași biți ca `xent_o16`
    (`v10_xent_r::finish` după `v10_xent_o16::finish`, lista neschimbată); profilul `with_v10_xent_r`. Testat în același
    scenariu (`gpu pas-dw-sim nt-plin-v10-cap-x16-o16-r-opt`).
    **P6-316 (C-169 F4q, notele Cyber-GPU `C-157_OS554.md` / `C-169_F4q_pas-q8-cap-f16.md`, `cafb234` / `f4a9de2`):**
    `--pas-q8 [--pas-q8-v2]` primește implicit `--pas-q8-v10` (martorul vechi: `--pas-q8 --pas-q8-v2 --pas-q8-fara-v10`);
    `--pas-q8-cap` (doar după `--pas-q8-v10`; `TRAIN_513_Q8_CAP_IN_CYCLE`) pune peste pasul pe 8 biți capul f16 al căii f16
    (`v10_head` + `v10_xent16` + `v10_xent_o16` după `v10_step::finish`, apoi `q8_train::finish_cols_t_v2`); copia f16 a lui
    dY după zona pe 8 biți (+96 MiB la lot 6). Testat în scenariul `kronos-gpu-antrenare-513-q8-v10` (`gpu pas-dw-sim nt-plin-q8-v10-cap`).
    **P6-317 (C-169 S2c, nota Cyber-GPU `C-169_S2c_q8-cols-t-v3.md`, `cc7cbd5`):** `--pas-q8 --pas-q8-v3` (în locul lui
    `-v2`, doar imediat după `--pas-q8`; primește implicit `--pas-q8-v10`; `TRAIN_513_Q8_V3_IN_CYCLE`): `q8_step::COLS_T_V3`
    la adresa `cols_t` și `q8_train::finish_cols_t_v3` (maximul coloanei pe toate cele 256 de fire; aceeași listă, aceiași
    biți ca v2); profilul numește `q8_cols_t_v3`. Testat în scenariul `kronos-gpu-antrenare-513-q8` (`gpu pas-dw-sim nt-plin-q8-v3`).
    **P6-318 (C-168 v10 F3e, nota Cyber-GPU `C-168_V10_F3e_opt-h16-v2.md`, `4f764a4`):** `--pas-v10-opt2` (în locul lui
    `--pas-v10-opt`, pe același loc; `TRAIN_513_V10_OPT_V2_IN_CYCLE`): `opt:pas` pe `opt_step_h16_v2` prin `v10_opt::finish_v2`
    (tabelul citit o dată pe warp: o citire, un vot, 4 schimburi între fire; aceiași biți ca `opt_step_h16`, 19 registre);
    profilul îl numește `opt_step_h16_v2`. Testat în scenariul `kronos-gpu-antrenare-513-v10-opt` (`gpu pas-dw-sim nt-plin-v10-cap-x16-o16-r-opt2`).
    **P6-323 (C-168 v10 F4h, nota Cyber-GPU `C-168_V10_F4h_xent-r3.md`, `7f03562`):** `--pas-v10-cap-r3` (în locul lui
    `--pas-v10-cap-r`, pe același loc, niciodată împreună; `--pas-v10 --pas-v10-cap-r3` primește capul și `-opt2` implicit;
    `TRAIN_513_V10_XR3_IN_CYCLE`): `eroarea` pe `xent_r3` prin `v10_xent_r3::finish` după `v10_xent_o16::finish` (aceleași
    argumente ca `v10_xent_r`); la rânduri de exact 16 384 fără măști pe element (79 de registre, 3 blocuri pe SM), altfel
    bucla lui `xent_o16`; aceiași biți ca `xent_r`; profilul `with_v10_xent_r3`. Scenariul `kronos-gpu-antrenare-513-v10-opt`
    rulează acum `gpu pas-dw-sim nt-plin-v10-cap-x16-o16-r3-opt2`.
    **P6-320 (C-169 S5-B, notele Cyber-GPU `C-169_S5B_q8-rows-cm.md` și `C-157_OS561_q8-v3.md`, `c65a349`):** `--pas-q8`
    primește acum implicit `--pas-q8-v3` (martorul: `--pas-q8 --pas-q8-v2`; `--pas-q8 --pas-q8-fara-v10` rămâne pe v2).
    `--pas-q8-rcm` (ultimul din grupul pe 8 biți, după `-cap` / `-fara-cap`, doar peste v2 / v3; `TRAIN_513_Q8_RCM_IN_CYCLE`):
    `q8_step::ROWS_CM` la adresa lui și `q8_train::finish_rows_cm` — copiile int8 ale greutăților pe `q8_rows_cm` (`q8_rows` +
    `q8_colmax` într-o trecere, 96 de lansări în loc de 144; aceiași biți). Doar dacă toate matricile i se potrivesc
    (k % 128, k ≤ 3 072, n % 64 — #513 da, modelul mic din SIMULARE nu); altfel raportul scrie „q8_rows_cm NEFOLOSIT” și
    copiile rămân pe programele vechi. Testat în scenariul `kronos-gpu-antrenare-513-q8` (`gpu pas-dw-sim nt-plin-q8-rcm`).
    **P6-326 (C-169 S6, nota Cyber-GPU `C-169_S6_q8-dy-cm.md`, `502ee0d`):** `--pas-q8-dy` (ultimul din grupul pe 8 biți,
    după `-cap` / `-fara-cap` / `-rcm`, doar peste v2 / v3; `TRAIN_513_Q8_DY_IN_CYCLE`): `q8_train::finish_dy_cm` — la fiecare
    pereche dX / dW a aceluiași Linear, jobul dX face `q8_rows_cm(dY)` (rândurile + maximele coloanelor), iar jobul dW nu mai
    face `q8_colmax(dY)`: 48 de lansări mai puțin pe pas la #513, aceiași biți. Aceeași adresă `q8_rows_cm` ca la `-rcm`; cu
    `-rcm` și copiile greutăților rămân pe `q8_rows_cm`. Perechile le alege `Plan::dy_pairs` (numărul lor în jurnal și în
    raport; 0 = pasul ca fără `-dy`). Testat în `kronos-gpu-antrenare-513-q8` (`gpu pas-dw-sim nt-plin-q8-rcm-dy`).
    **P6-327 (C-169 S7, nota Cyber-GPU `C-169_S7_mm-s8-pf.md`, `34e9463`):** `--pas-q8-pf` (ultimul din grupul pe 8 biți,
    după oricare opțiune a lui; `TRAIN_513_Q8_PF_IN_CYCLE`): cele 4 înmulțiri (`mm_s8_v9n_nt_rs`, `_res`, `_geluf`, `_gelu`) pe
    geamanii `_pf` din `mm_s8_v9::PF_PROGRAMS` (capătul `bias` / `res` / `u` citit cu o bucată înainte), încărcați în aceleași
    4 locuri din `q8_train::Q8Programs` — aceleași câmpuri QMD, aceiași biți. SHA-256 și `pf_of` verificate înainte.
    Testat în `kronos-gpu-antrenare-513-q8` (`gpu pas-dw-sim nt-plin-q8-rcm-dy-pf`).
    **P6-329 (C-173 1b, nota Cyber-GPU `C-173_1b_q8-wq.md`, `c8a8915`):** `--pas-q8-wq` (în locul lui `-rcm`, imediat după
    `-cap` / `-fara-cap`, doar peste v2 / v3; nu cu `-rcm` / `-dy`; `-pf` poate veni după; `TRAIN_513_Q8_WQ_IN_CYCLE`): copiile
    int8 ale tuturor greutăților în 3 lansări (`q8_wmax`, `q8_wscale`, `q8_wq` peste un tabel de 3 KiB, `q8_train::finish_wq`)
    în loc de 144. Programele cu SHA-256 verificat, fiecare la adresa lui; tabelul + maximele parțiale (~8 MB la #513) într-o
    zonă VRAM separată, după zona pe 8 biți; tabelul scris o dată la primul pas, identic la următorii (altfel oprire). În
    SIMULARE cele 3 programe au modelele lor pe procesor (`gpu_sim::cmdproc::q8_w*_on_cpu`). Rândul de jurnal
    `kt antrenare-513 copiile greutatilor in 3 lansari (q8_wq)`. Testat în `kronos-gpu-antrenare-513-q8-wq`
    (`gpu pas-dw-sim nt-plin-q8-wq-pf`).
    **P6-334 (C-173 (1a) pasul 1, nota Cyber-GPU `C-173_1a_q8-wqa.md`, `85f11f3`):** `--pas-q8-wqa` (imediat după `--pas-q8-wq`,
    îl cere; `-pf` poate veni după; `TRAIN_513_Q8_WQA_IN_CYCLE`): dY și X ale fiecărei perechi dX / dW rotunjite pe aceleași trei
    programe (`q8_train::finish_wq_dyx`, un tabel de 2 intrări pe pereche), 7 → 5 lansări pe pereche (48 de perechi la #513).
    Zona perechilor (`Plan::dyx_area`, ~20 MB la lot 6) cartografiată după zona lui `-wq`; tabelele (6 144 B la #513) scrise o
    dată la primul pas, identice la următorii (altfel oprire). Niciun program nou. Pe un model unde nu se potrivește: NEFOLOSIT,
    spus în raport. Rândul de jurnal `kt antrenare-513 perechi dX / dW pe q8_wq`. Testat în `kronos-gpu-antrenare-513-q8-wqa`
    (`gpu pas-dw-sim nt-plin-q8-wqa-pf`).
    **P6-341 (centrul, 4 dec 14:25: os-579 `-wqa` −2,62 ms, aceleași pierderi):** `ciclu::expand_defaults` pune
    `--pas-q8-wqa` imediat după `--pas-q8-wq` (scris sau implicit); martorul vechi `--pas-q8-fara-wqa` (în locul lui `-wqa`,
    doar după `-wq`; cu el `-csw` e refuzat). Nimic nou pentru placă.
    **P6-353 (Cyber-GPU `4cf8145`, nota `C-157_OS595_pmax-implicit.md`: os-595 `-pmax` −1,36 ms, aceleași 10 pierderi):**
    `ciclu::expand_defaults` pune `--pas-q8-pmax` după `--pas-q8-wqa` (la locul lui: după ultima dintre `-wqa`, `-cst` / martorul
    lui, `-lns`, `-pp`), dacă rândul nu are `-pmax`, `-pmax2`, martorul nou `--pas-q8-fara-pmax`, `-wsf`, `-csw` sau `-pf`.
    După martor, `-wsu` / `-wsf` / `-rw` / `-pf` urmează regulile de dinainte. Nimic nou pentru placă.
    **P6-344 (Cyber-GPU `7c7f7cc`, nota `C-157_OS588.md`: os-588 `-cst` −1,39 ms, aceleași pierderi; regula centrului ≥ 0,8 ms):**
    `ciclu::expand_defaults` pune `--pas-q8-cst` imediat după `--pas-q8-wqa` (scris sau implicit); martorul vechi
    `--pas-q8-fara-cst` (în locul lui `-cst`; cu el `-csw`, `-lns`, `-wsu`, `-wsf` sunt refuzate). Nimic nou pentru placă.
    **P6-335 (notele Cyber-GPU `C-157_OS571_q8-wq.md`, `C-157_OS576_attn-v5.md`, `C-173_1a2_q8-cst.md`; `466d31c`):** implicite
    noi în `ciclu::expand_defaults` — `--pas-q8` peste `-v2` / `-v3` primește `--pas-q8-wq` (martorul `--pas-q8-fara-wq`), iar un
    rând `--pas-q8` / `--pas-v10` cu `--atentie-ds` primește `--pas-atentie-v5` (martorul `--pas-atentie-fara-v5`). Opțiunea nouă
    `--pas-q8-cst` (`TRAIN_513_Q8_CST_IN_CYCLE`, în grupul pe 8 biți, după `-wqa`, înainte de `-pf`): a doua trecere a sumelor pe
    coloane (98 de lansări `colsum` la #513) într-o singură lansare `colsum_tab` chiar înaintea primului `gnorm`
    (`q8_train::finish_cst`, după orice `finish*`); zona sumelor (`cst_area`, ~26,7 MB la lot 6) după zonele lui 1b / 1a, tabelul
    (3 136 B) scris o dată, identic la pașii următori; profilul `with_cst`. În SIMULARE `gpu_sim::cmdproc::colsum_tab_on_cpu`.
    Rândul de jurnal `kt antrenare-513 sume pe colsum_tab`. Testat în `kronos-gpu-antrenare-513-q8-cst`
    (`gpu pas-dw-sim nt-plin-q8-wqa-cst-pf`).
    **P6-336 (nota Cyber-GPU `C-169_S63_mm-s8-desparte.md`, `42ea226`): proba de despărțire `--mm-s8-desparte`** (în afara
    pasului, ca `--mm-tc-s8` / os-531; `MM_S8_SPLIT_IN_CYCLE`, doar într-un rând cu `--mm-tc`, ultima opțiune a probei):
    `gpu_i14::mm_s8_split_probe`, imediat înaintea probei `mm_tc`. Programul pasului `mm_s8_v9n_nt_rs` și programul de probă
    `mm_s8_v9n_nt_rs_ns` (nou pe placă: aceeași `imma`, scrie doar elementele egale cu santinela, iar cu
    `mm_s8_v9::PROBE_SENTINEL` niciunul), SHA-256 verificate, treapta 100 KiB. Întâi 7 seturi mici în RAM: D0 bit cu bit față de
    `mm_s8_ref` + `q8_step::rescale_gpu_order`, D2 pe 2 seturi cu C și garda neatinse; apoi cele 8 forme ale pasului la lot 6
    într-un singur buffer din VRAM (~47 MB, intrările urcate și recitite o dată): D0 (forma întreagă), D1 (k = 64), D2 (`_ns`,
    k = 64), câte 20 de lansări, mediana. Rânduri `kt mm_s8_desparte <forma> d0|d1|d2` și suma × 12. În SIMULARE
    `gpu_sim::cmdproc::mm_s8_v9n_nt_rs_ns_on_cpu`; formele mari doar pregătite. Testat în `kronos-gpu-mm-s8-desparte`
    (`gpu mm-tc-sim s8desparte`).
    **P6-337 (notele Cyber-GPU `C-169_S65_q8-csw.md`, `C-169_S67_q8-lns.md`; `1421e46` / `0ff732d`): `--pas-q8-csw` și
    `--pas-q8-lns`** (în grupul pe 8 biți, după `-cst`, înainte de `-pf`). `--pas-q8-csw` (`TRAIN_513_Q8_CSW_IN_CYCLE`, cere
    `-wqa` și `-cst`): `q8_wmax` / `q8_wscale` ale celor 48 de perechi dX / dW pe `q8_wmax_cs` / `q8_wscale_h` (plăci de H = 56
    rânduri la lot 6), care fac și suma bias a lui dY; cele 48 de `colsum_part` bias ies din pas (`q8_train::finish_csw` după
    `finish_cst`); zona (`Plan::csw_area`, ~1,2 MB la lot 6) după zona lui `-cst`, tabelele H scrise o dată, identice la pașii
    următori. `--pas-q8-lns` (`TRAIN_513_Q8_LNS_IN_CYCLE`, cere `-cst`, cu sau fără `-csw`): cele 24 de `ln_back_res` pe
    `ln_back_res_cs`, care face și dγ / dβ pe drum; cele 24 de `colsum_part` LayerNorm ies din pas (`q8_train::finish_lns`,
    ultimul în lanț, fără zonă nouă). Profilul (P6-339, nota `C-157_OS579_cst-profil.md`, `daec9dc`): `mark_cst(cst, csw, lns)`
    imediat după `from_mixed`, apoi `apply_cst_marks()` după ultimul `with_v10*`, înainte de `with_q8` (cu capul f16 pornit,
    `with_cst` / `with_csw` / `with_lns` direct pe `from_mixed` opreau rândul: `profil: v10 cu alt numar de lansari`). În SIMULARE
    `gpu_sim::cmdproc::{q8_wmax_cs_on_cpu, q8_wscale_h_on_cpu, ln_back_res_cs_on_cpu}`. Rândurile de jurnal
    `kt antrenare-513 sume bias in q8_wmax_cs`, `kt antrenare-513 LayerNorm pe ln_back_res_cs`. Testat în
    `kronos-gpu-antrenare-513-q8-csw-lns` (`gpu pas-dw-sim nt-plin-q8-wqa-cst-csw-lns-pf`).
    **P6-340 (nota Cyber-GPU `C-169_S70_mm-s8-pp.md`, `f6c6318`): programul persistent `mm_s8_v9n_nt_rs_pp`** (cel mult 144 de
    blocuri, fiecare lucrează plăcile b, b + 144, …; 100 080 B, 160 registre; grila `grid_pp`, cbuf `cbuf_rs_pp`). (a) `--mm-s8-d3`
    (`MM_S8_D3_IN_CYCLE`, doar după `--mm-s8-desparte`): D3 în proba de despărțire — bit cu bit pe seturile mici și pe un set de
    216 plăci, apoi pe cele 8 forme cu K întreg lângă D0; rândurile `kt mm_s8_desparte <forma> d3 median ns` și `… d3 x12 us`.
    Testat în `kronos-gpu-mm-s8-d3` (`gpu mm-tc-sim s8d3`). (b) `--pas-q8-pp` (`TRAIN_513_Q8_PP_IN_CYCLE`, niciodată cu `-pf`):
    `q8_train::finish_pp` ultima rescriere a pasului pe 8 biți (în QMD doar adresa / registrele / grila, lista neschimbată);
    rândul `kt antrenare-513 produse pe mm_s8_v9n_nt_rs_pp`. Testat în `kronos-gpu-antrenare-513-q8-pp`
    (`gpu pas-dw-sim nt-plin-q8-wqa-cst-csw-lns-pp`). Modelul în SIMULARE: `gpu_sim::cmdproc::mm_s8_v9n_nt_rs_pp_on_cpu`.
    **P6-342 (notele Cyber-GPU `C-169_S72_q8-wsu.md` / `C-169_S72_q8-wsf.md`, `84380c2` / `74edfa0`): scara fără lansarea
    `q8_wscale`**, peste `-wqa`, ultima rescriere a pasului pe 8 biți, niciodată amândouă, niciodată cu `-pf`. (U) `--pas-q8-wsu`
    (`TRAIN_513_Q8_WSU_IN_CYCLE`): `q8_train::finish_wsu`, fiecare `q8_wscale` pe `q8_wscale_u` (8 citiri în zbor; în QMD doar
    adresa și registrele); rândul `kt antrenare-513 lansari pe q8_wscale_u`. (F) `--pas-q8-wsf` (`TRAIN_513_Q8_WSF_IN_CYCLE`):
    `Plan::wsf_area` (contoarele fâșiilor, zonă proprie de ~9 KiB, `counter_bytes` scris la fiecare facere a planului) +
    `q8_train::finish_wsf`, fiecare `q8_wmax` + `q8_wscale` → un `q8_wmax_sc` (operații atomice, `membar.gpu`); rândul
    `kt antrenare-513 q8_wscale lipite in q8_wmax_sc`. Testat în `kronos-gpu-antrenare-513-q8-wsu` / `-q8-wsf`
    (`gpu pas-dw-sim nt-plin-q8-wqa-cst-wsu` / `-wsf`). Modelele în SIMULARE: `q8_wscale_on_cpu` (U), `q8_wmax_sc_on_cpu` (F).
    **P6-343 (nota Cyber-GPU `C-169_S75_q8-rw.md`, `d1c50c6`): `--pas-q8-rw`** (`TRAIN_513_Q8_RW_IN_CYCLE`), ultima rescriere a
    pasului pe 8 biți, după oricare alta (și după `-pp` / `-wsu` / `-wsf` / `-pf`): `q8_train::finish_rows_w`, `ln_fwd_q8` →
    `ln_fwd_q8_w` și `q8_rows` → `q8_rows_w` (un warp de 32 de fire pe rând, rândul în registre, fără barieră și fără memorie
    comună; în QMD doar programul, registrele, blocul 256 → 32 și memoria comună; grila, cbuf-ul și lista neschimbate, 24 + 24 la
    #513). Rândul `kt antrenare-513 lansari pe ln_fwd_q8_w si q8_rows_w`. Testat în `kronos-gpu-antrenare-513-q8-rw`
    (`gpu pas-dw-sim nt-plin-q8-wqa-cst-rw`). Modelele în SIMULARE: `ln_fwd_q8_w_on_cpu`, `q8_rows_w_on_cpu` (`ROWS_W_NEEDS`).
    **P6-345 (nota Cyber-GPU `C-169_S77_q8-pmax.md`, `a0abc4a`): `--pas-q8-pmax`** (`TRAIN_513_Q8_PMAX_IN_CYCLE`), peste `-wqa`,
    după `finish_cst` / `finish_pp`, înainte de `finish_wsu` / `finish_rows_w`: `q8_train::finish_pmax`, producătorii lui dY / X ai
    perechilor (`mm_s8_v9n_nt_rs_gelu` / `_geluf`) pe gemenii `_gelu_pm` / `_geluf_pm` (scriu și maximele parțiale), perechile pe
    un tabel nou (`q8_wmax` cu mai puține blocuri, `q8_wscale` → `q8_wscale_g`); lista neschimbată. Zona (`Plan::pmax_area`:
    tabelele, scrise o dată, + parțialele; ~15,34 MB la #513 lot 6) mapată după toate celelalte. Niciodată cu `-csw` / `-wsf` /
    `-pf`. Rândurile `kt antrenare-513 producatori pe _gelu_pm / _geluf_pm` și `kt antrenare-513 zona maximelor producatorilor
    KiB`. Testat în `kronos-gpu-antrenare-513-q8-pmax` (`gpu pas-dw-sim nt-plin-q8-wqa-cst-pmax`). Modelele în SIMULARE:
    `mm_s8_v9n_nt_rs_gelu_pm_on_cpu`, `mm_s8_v9n_nt_rs_geluf_pm_on_cpu`, `q8_wscale_g_on_cpu`.
    **P6-346 (nota Cyber-GPU `C-169_S81_q8-pmax2.md`, `ae0ea92`): `--pas-q8-pmax2`** (`TRAIN_513_Q8_PMAX2_IN_CYCLE`), în locul lui
    `-pmax`, în același loc al lanțului: `Plan::pmax_area_attn` + `q8_train::finish_pmax_attn` — tot ce face `-pmax` și, în plus,
    atenția care scrie X al lui `out` (`attn_fwd_tc` → `attn_fwd_tc_pm`) și dY al lui `qkv` (`attn_back_tile_tc16_v4` →
    `attn_back_tile_tc16_v4_pm`) scrie și ea maximele parțiale; lista neschimbată. Zona ~29,49 MB la #513 lot 6. Cere
    `--pas-atentie-fwd-tc` și `--atentie-v4`; altfel (sau dacă `pmax_area_attn` refuză) pasul merge ca `-pmax`, spus în raport.
    Rândul `kt antrenare-513 atentii pe attn_fwd_tc_pm / attn_back_tile_tc16_v4_pm`. Testat în `kronos-gpu-antrenare-513-q8-pmax2`
    (`gpu pas-dw-sim nt-plin-q8-wqa-cst-pmax2`). Modelele în SIMULARE: `attn_fwd_tc_pm_on_cpu`, `attn_back_tile_tc16_v4_pm_on_cpu`.
    **P6-338 (nota Cyber-GPU `C-173_3a_proba-gol.md`, `69c93fe`): proba golului `--proba-gol-lansari`** (în afara pasului,
    `GAP_PROBE_IN_CYCLE`, imediat după `--tablou*` / `--viteza-1800` sau prima): `gpu_i10::gap_step`, imediat după
    `i10-cost-lansare`, cu același QMD `add64` — o trimitere cu 4 serii × 64 lansări (`launch_cost::encode_gap_probe`: G1 nimic,
    G2 invalidarea completă a pasului, G3 doar datele globale, G4 nimic), o înregistrare cu marca de timp după fiecare
    (4 160 B); `analyze_gap_probe` → rândurile `gol …` (ecran + stick) și `kl gol g1…g4 median / minim / maxim (ns)`. Nimic
    nou pentru placă. Testat în `gpu-proba-gol` (`gpu proba-gol-sim on` + `gpu lant --sim`).
    **P6-313 (nota Cyber-GPU `C-157_OS553_cap-f16.md`, `1b14bc1`): implicitele.** În `ciclu::board_command_form`
    (`expand_defaults`), un `--pas-v10` fără nicio alegere a capului primește `--pas-v10-cap --pas-v10-cap-x16
    --pas-v10-cap-o16` (os-553: aceleași numere, −2,82 ms pe pas), iar un `--pas-q8` fără `-v1` / `-v2` primește
    `--pas-q8-v2`. Martorii vechi: `--pas-v10-fara-cap` (doar imediat după `--pas-v10`) și `--pas-q8-v1` (doar imediat după
    `--pas-q8`). Textul I9 poartă opțiunile scrise, deci pasul și raportul sunt cele de mai sus. Testat: `ghpush`.
    **P6-330 (nota Cyber-GPU `C-157_OS567_r3-dy.md`, `dbbee86`): `xent_r3` implicit.** Un `--pas-v10` simplu primește acum
    `--pas-v10-cap-r3` (eroarea pe `xent_r3`) în locul lui `--pas-v10-cap-r` (os-566 (c): 576 µs în loc de 890, −0,314 ms,
    aceleași numere). Martorul: `--pas-v10 --pas-v10-cap-r`. Nimic nou pentru placă. Testat: `ghpush`.
    **P6-331 (C-173 (2) treapta A1, nota Cyber-GPU `C-173_A1_attn0-v5.md`, `c2755d5`): `--pas-atentie-v5`.** După tot grupul
    pasului (sub `--pas-q8` sau `--pas-v10`), doar într-un rând cu `--atentie-ds` (`gpu_tur::TRAIN_513_ATTN_V5_IN_CYCLE`; în
    build-ul de test `gpu atentie-tc16-sim on [v4] ds v5`): în slotul `v4` al `Attn0Programs` se încarcă
    `attn_back_tile0_tc_v5` (SHA-256 verificat, pagina de pază) — aceleași argumente, bloc, grilă, memorie comună, 56 registre,
    deci QMD-ul lui v4; lipsesc doar zerourile din dreapta plăcii diagonale, pe care pasul nu le citește. Proba `atentie-513`
    rămâne pe v4. Jurnalul: `kt antrenare-513 dS pe v5 (1/0)`; în profil numele rămâne `attn_back_tile0_tc_v4`. Nou pentru
    placă: programul `attn_back_tile0_tc_v5` (18 816 B). Testat: `kronos-gpu-antrenare-513-atentie-v5`, `boot`, `ghpush`.
    **P6-333 (C-173 (2) treapta A2, nota Cyber-GPU `C-173_A2_attn0-v6.md`, `61ffcc8`): `--pas-atentie-v6`.** Pe locul lui
    `--pas-atentie-v5` (același slot, niciodată amândouă), doar cu `--atentie-ds` (`gpu_tur::TRAIN_513_ATTN_V6_IN_CYCLE`; în
    build-ul de test `gpu atentie-tc16-sim on [v4] ds v6`): în slotul `v4` se încarcă `attn_back_tile0_tc_v6` = v5 fără dP în
    memorie (trecerea 2 recalculează placa dP, dS scris o dată). Aceleași argumente / bloc / memorie / 56 registre. Jurnalul:
    `kt antrenare-513 dS pe v6 (1/0)`. Nou pentru placă: `attn_back_tile0_tc_v6` (19 904 B). Testat:
    `kronos-gpu-antrenare-513-atentie-v6`, `boot`, `ghpush`.

    **P6-290 (C-168 v10 F2, nota Cyber-GPU `C-168_V10_F1_mm-tc-f16.md`, `2a20086`): operanzii citiți ca f16.** Cu
    `… --mm-tc … --mm-tc-f16` (după `--mm-tc-s8-v9`, doar într-un rând cu `--mm-tc`; `gpu_tur::MM_TC_F16_IN_CYCLE`; în
    build-ul de test `gpu mm-tc-sim f16`): imediat înaintea probei `mm_tc`, `gpu_i14::mm_tc_v10_probe` verifică SHA-256 al lui
    `mm_tc`, `mm_tc_v9n_nt`, `mm_tc_v10n_nt`, `mm_tc_v9_nt`, `mm_tc_v10_nt`, le mapează cu pagina de pază. A și B stau în
    buffer ca f32 și ca copii f16 (`mm_tc_v10::to_f16`, pe procesor). Întâi cele 12 seturi mici ale notei (T325b): `mm_tc` =
    reperul, apoi v9 `_nt` (f32) și v10 `_nt` (f16) pe fiecare set pe care îl încap (40 de rulări), bit cu bit față de
    `mm_tc`; apoi, doar dacă toate trec, qkv-513 @100k în VRAM (intrările și copiile urcate și recitite o dată), în ordinea
    v9n, v10n, v9, v10 × 5 lansări; v10n față de v9n, v9 față de v9n, v10 față de v9, bit cu bit pe 6 rânduri + gardă →
    `proba mm_tc_v10: TRECE …`, `kt mm_tc_v10n_nt@100k qkv-513 …`, `poarta G-v10: …` (cel mai bun v10 ≤ 950 ‰ din cel mai
    bun v9). Test: `kronos-gpu-mm-tc-f16`.
    **P6-294 (C-168 v10 F4a, nota Cyber-GPU `C-168_V10_F4a_dxdw.md`, `34ef008`): dX / dW cu operanzii citiți ca f16.** Cu
    `… --mm-tc … --mm-tc-f16-dxdw` (după `--mm-tc-f16`, doar într-un rând cu `--mm-tc`; `gpu_tur::MM_TC_F16_DXDW_IN_CYCLE`;
    în build-ul de test `gpu mm-tc-sim f16dxdw`): `gpu_i14::mm_tc_v10_dxdw_probe` (același corp ca proba `_nt`, `f16_probe`)
    verifică SHA-256 a 9 programe (`mm_tc`, v9 `_nn` / `_tn` lat și îngust, `mm_tc_v10_nn`, `mm_tc_v10n_nn_t2`,
    `mm_tc_v10_tn`, `mm_tc_v10n_tn_t2`). Întâi cele 24 de seturi mici ale notei (T333b: `_nn` și `_tn`, lățimi 64 / 128, cu
    și fără BIAS): `mm_tc` = reperul, apoi v9 și v10 de aceeași așezare pe fiecare set pe care îl încap (80 de rulări), bit
    cu bit față de `mm_tc`; apoi, doar dacă toate trec, @100k în VRAM: dX `qkv-513-dx` (v9n_nn, v10n_nn_t2, v9_nn, v10_nn)
    și dW `qkv-513-dw` (v9_tn, v10_tn, v9n_tn, v10n_tn_t2) × 5 lansări, benzile + garda judecate → `proba mm_tc_v10_dxdw:
    TRECE …`, `kt mm_tc_v10*@100k dx|dw …`, `poarta G-v10b dX|dW: …` (≤ 950 ‰). Test: `kronos-gpu-mm-tc-f16-dxdw`.
    **P6-297 (C-169 S2, nota Cyber-GPU `C-169_S2_rand-8biti.md`, `997b1cc`): rândul scurt pe 8 biți.** Cu
    `… --mm-tc … --q8-s2` (după `--mm-tc-f16-dxdw`, doar într-un rând cu `--mm-tc`; `gpu_tur::Q8_S2_IN_CYCLE`; în build-ul de
    test `gpu mm-tc-sim q8s2`): `gpu_i14::q8_s2_probe` verifică SHA-256 a 6 programe (`q8_rows`, `q8_colmax`, `q8_cols_t`,
    `q8_rescale`, `mm_s8_v9n_nt`, `mm_s8_v9n_nt_rs`) și rulează listele date de `nvidia_ga104::q8_linear::launches` (fwd /
    dX / dW; lanțul 15, lipit 12 lansări pe Linear), fiecare lansare trimisă singură, toate bufferele în VRAM (structura
    `Q8Io`: copieri prin fereastra de 8 MiB). Întâi 4 seturi mici (datele T336; pe model doar primele 3), `out` + gardă
    umplute cu `0x7fff_fff7`, bit cu bit față de `gpu_compute::q8_step::linear_*` → `kt q8 set …`; apoi, doar dacă toate
    trec, qkv / fc / proj la lot 6 (`S2_SHAPES`): lanțul în `out[0]`, lipit în `out[1]`, încălzire + 20 de rulări, mediana
    fiecărei lansări (`kt q8 <forma> <produs> <capat> <program>#<i>: <ns>`), sumele, lipit = lanțul bit cu bit. În SIMULARE
    formele mari doar se planifică. Test: `kronos-gpu-q8-s2`. Inspirație: testul T336 al Cyber-GPU (cod propriu).
    **P6-291 (C-170 U1 a, „viteza maximă continuă aprobată”, Adrian 30 nov): cererea de viteză din nou în pașii #513.** Cu
    `test-placa --tablou-viteza … --antrenare-513 … [--date-reale] --viteza-513 [--lot-513 N]` și rândul deciziei în
    `decizii.md` (`gpu_tur::STEP_BOOST_IN_CYCLE`; în build-ul de test `gpu viteza-pas-sim on`): lanțul împrumută pasului I14
    BAR0 și cozile GSP-RM ale lui I7 (`StepBoostHw`, puse înapoi după pas); după jumătate din pași `gpu_tur::step_boost`
    trimite aceeași comandă ca la deschiderea canalului (`gpu_golden::boost_begin`, rândurile `ks`). Rândul
    `aceiasi pasi inainte si dupa cererea de viteza din nou …` = placa median pe pașii dinainte și pe cei de după (pasul de la
    graniță scos), plus valorile `kt pas-513 … cererea din nou …`. Test: `kronos-gpu-antrenare-513-doua-locuri`.

    **P6-218 (cyber-gpu `adc783c`, nota `C-157_P2zh_proba-barierei.md`): proba barierei pe toată placa.** Cu `test-placa … --bariera`
    (după `--p8`/`--p8-s8`, înainte de `--colsum`; `gpu_tur::BARRIER_IN_CYCLE`; în build-ul de test `gpu bariera-sim on`):
    `gpu_i14::barrier_probe` verifică SHA-256 al lui `grid_barrier`, ia numărul de SM-uri din forma GR pe care I9 o păstrează acum
    (`GpuState.gr`), golește contorul din VRAM înainte de fiecare lansare și rulează G = SM-uri × 1 cu R = 1 și 1 001 (limită
    100 ms pe lansare pe placă, `gpu_i11::wait_records_within`), apoi, doar dacă a trecut, G = SM-uri × 2 → `bariera G=… R=…:
    TRECE / CONTOR GRESIT / CUVINTE VECHI`, `o bariera = … ns`, `BLOCATA` (oprire, nimic altceva trimis). Test: `kronos-gpu-bariera`.
    **P6-240 (cyber-gpu `ce8324a`, nota `C-157_P2zz_token32-pe-placa.md`): `token32`, o lansare pe simbol.** Cu `test-placa … --token32`
    (după `--lot`, înainte de `--p8`; `gpu_tur::TOKEN32_IN_CYCLE`; în build-ul de test `gpu token32-sim on`): după toate textele,
    `token32_runs` le rulează din nou cu `BoardRunner::t32` pus — `submit32` trimite lista simbolului ca o singură lansare
    (`work_list32`, `token_cbuf_for`, `token32_qmd_wide`, contorul barierei golit, limită 100 ms) — la G = SM-uri × 8, apoi × 16
    doar dacă a trecut; trece = aceleași simboluri, aceeași amprentă, contorul (n − 1) · G. Test: `kronos-gpu-token32`.
    **P6-232 (cyber-gpu `6e69f1a`, nota `C-157_P2zr_bariera-larga.md`): proba barierei largă.** Cu `test-placa … --bariera-larga`
    (după `--bariera` sau singură, înainte de `--colsum`; `gpu_tur::BARRIER_WIDE_IN_CYCLE`; în build-ul de test `gpu bariera-sim on larg`):
    aceeași `barrier_probe` cu `wide = true` — G = `grid_barrier::groups_for_wide_sms(sms, 8)` (384), apoi, doar dacă a trecut,
    `(sms, 16)` (768); zona probei are 3 pagini. Rândurile ca mai sus, la final `proba barierei larga: …`. Test: `kronos-gpu-bariera-larga`.
    **P6-233 (cyber-gpu `4293b5c`, nota `C-157_P2zq_attn-tc16-v4.md`): tc16 cu citiri de 128 de biți.** Cu `test-placa … --atentie-tc
    --atentie-tc16-v4` (doar imediat după `--atentie-tc`; `gpu_tur::ATTN_TC_V4_IN_CYCLE`; în build-ul de test `gpu atentie-tc-sim on v4`):
    după tc16, pe aceleași P / dS, `attn_back_tile_tc16_v4` și `_v4pf` — doar unde `fits` (T, d multipli de 4, adrese de 16 octeți),
    altfel „nealiniat (sarit)”, nelansat. Rânduri: `kt atentie-tc16-v4 set N …` (timp, ACEIASI BITI ca tc16), la `atentie-513-b4`
    mediana a 5 și raportul față de tc16; verdictul `atentie-tc16-v4 (vechi langa nou, …): TRECE` separat de cel al lui `atentie-tc`.
    Test: `kronos-gpu-atentie-tc-v4`.
    **P6-234 (cyber-gpu `f6ce737`, nota `C-157_P2zs_attn0-tc.md`, pasul 1): dS pe circuitele speciale.** Cu `test-placa … --atentie-tc
    [--atentie-tc16-v4] --atentie-tc0` (`gpu_tur::ATTN_TC0_IN_CYCLE`; în build-ul de test `gpu atentie-tc-sim on tc0`): după
    programele dQ / dK / dV, pe aceleași P / dO / V, `attn_back_tile0_tc` cu zona dS umplută cu NaN; față de dS-ul F32 al lanțului
    nou (citit înainte): abaterea sub diagonală, NaN rămași, zerourile de deasupra, garda, cuvintele exacte față de
    `attn_tc::back0_model`; la `atentie-513-b4` rândurile T − 1 ale textelor din benzi, mediana a 5 lângă `attn_back_tile0_*`.
    Rânduri `kt atentie-tc0 set N …`, verdictul `atentie-tc0 (vechi langa nou, …): TRECE`. Test: `kronos-gpu-atentie-tc0`.
    **P6-235 (cyber-gpu `62197c0`, nota `C-157_P2zt_attn0-tc-v4.md`): dS cu citiri de 128 de biți.** Cu `test-placa … --atentie-tc0
    --atentie-tc0-v4` (`gpu_tur::ATTN_TC0_V4_IN_CYCLE`; în build-ul de test `gpu atentie-tc-sim on tc0-v4`): după `attn_back_tile0_tc`,
    pe aceleași intrări, `attn_back_tile0_tc_v4` doar unde `fits` (altfel „sarit (nealiniat)”), dS umplut iar cu NaN, comparat cuvânt
    cu cuvânt cu tc; la `atentie-513-b4` mediana a 5 și raportul față de tc. Rânduri `kt atentie0tc-v4 set N …`, verdictul
    `atentie-tc0-v4 (vechi langa nou, …): TRECE`. Test: `kronos-gpu-atentie-tc0-v4`.
    **P6-238 (cyber-gpu `8125211`, nota `C-157_P2zw_os462-os465.md` punctul 3): aceleași programe la treapta 64 KiB.** Cu
    `test-placa … --atentie-tc [însoțitoarele] --atentie-tc-64k` (`gpu_tur::ATTN_TC_64K_IN_CYCLE`; în build-ul de test
    `gpu atentie-tc-sim on 64k` / `v4-64k`): după fiecare program dQ / dK / dV pe circuitele speciale (tc, tc16, v4 / v4pf),
    același program încă o dată cu QMD-ul `to_bytes_with_sm_config(…, 64 KiB)` (treapta pasului mixt #513), dqkv umplut iar cu
    NaN, comparat cuvânt cu cuvânt cu rularea de azi; la `atentie-513-b4` mediana a 5 lângă cea de azi. Rânduri
    `kt atentie-tc@64k set N …`, verdictul `atentie-tc@64k (…): TRECE`. Test: `kronos-gpu-atentie-tc-v4`.
    **P6-201 (C-165, cyber-gpu `54f5ab8`): proba ocupării.** Cu `test-placa … --cursa-mm --ocupare` (doar imediat după
    `--cursa-mm`, nu cu `--proba-64k8`; `gpu_tur::TRAIN_513_OCCUPANCY_IN_CYCLE`; în build-ul de test
    `gpu antrenare-mini-sim vram-513-ocupare`): în locul cursei mari, pe forma qkv, cele 10 rulări din `occupancy::PROBE`
    (`mm_train_tile` 8/16/32/64 KiB, `mm_tv_64x64k8` 8/16/32, `mm_tv_128x128` 8/16/32), fiecare cu QMD-ul
    `to_bytes_with_sm_config` (treapta memoriei comune a unității = `MIN = TARGET`); C comparat bit cu bit cu prima rulare;
    după fiecare rulare puterea din tablou → `ocupare <program> <N> KiB: … us, … TFLOP/s, … W, ACEIASI BITI`,
    `proba ocuparii: k / 10 aceiasi biti` și verdictul H1 / H2. Test: `kronos-gpu-antrenare-513-ocupare`.
    **P6-134 (C-161 punctul 4, C-160 punctul 6, cyber-gpu `3b4ca77`): primul program „înapoi” al antrenării pe placă — proba
    `colsum`.** Doar în ciclu cu `test-placa … --colsum` (ultima opțiune, după `--p8`; `gpu_tur::COLSUM_IN_CYCLE`; în build-ul de test
    `gpu colsum-sim on|off`): după textele lui #513 (și după P8, dacă e cerut), `gpu_i14::colsum_probe` verifică SHA-256 al lui `colsum`
    (Mesa NAK 25.0.7), îl urcă în VRAM, pune cbuf-ul (0x100 octeți) la +0 și QMD-ul la +0x800 într-o pagină VRAM și trimite cele 5
    seturi din `colsum_probe::SETS`, câte o trimitere; bufferul de 64 KiB al fiecărui set (intrări, apoi ieșirile și gărzile = NaN) stă
    în RAM, pe paginile de urcare ale arenei (nefolosite după texte). Ieșirile citite înapoi (`out_range`) sunt judecate pe procesor
    (`judge_set`: marginea scrisă în T155 + bit cu bit față de model) → rândurile `kt colsum …` în jurnal și `colsum …` +
    `colsum (primul program inapoi): TRECE / NU TRECE / NU A TERMINAT` în ieșire și în răspunsul ciclului. Test: `kronos-gpu-colsum`.
    **P6-136 (C-161 punctul 4, C-160 punctul 6 partea a doua, cyber-gpu `dd67483`): pasul de aur mic întreg pe placă.** Doar în ciclu
    cu `test-placa … --pas-aur` (ultima opțiune, după `--colsum`; `gpu_tur::GOLDEN_IN_CYCLE`; în build-ul de test `gpu pas-aur-sim on|off`):
    după textele lui #513 (și după P8 / `colsum`, dacă sunt cerute), `gpu_i14::golden_probe` citește datele pasului de aur
    (`shell::antrenare::golden_data`: `/disk/antrenare/…`, `/usb/antrenare/…` sau `/usb/integrare/kronos/pas_de_aur_mic`, SHA-256 al
    `reteta.json` verificat), verifică cele 13 programe (`train_step::check_programs`), le urcă în VRAM, pune arena (`Plan::bytes`, ~2,8 MiB)
    și zona de control (75 × 512 B) în RAM pe paginile de urcare ale arenei și rulează, pentru `sgd` și apoi `adamw_513`, de la zero:
    `Plan::uploads` o dată, apoi 10 pași, fiecare o trimitere (`Plan::step` → `pack` → `encode_sequence_fresh` cu înregistrările lui
    `kronos --gpu`); după fiecare pas citește pierderile (și norma la `adamw_513`; nefinită = oprire), după pasul 1 gradientul și
    greutățile, după pasul 10 greutățile → `train_step::judge` față de fișierele PyTorch → rândurile `kt pas-aur …` în jurnal,
    `pas de aur mic …` și `pasul de aur mic pe placa: TRECE / NU TRECE / NU A TERMINAT / NU A RULAT` în ieșire și în răspunsul
    ciclului. Programele de simulare: `SimGpu` cunoaște cele 11 programe noi. Test: `kronos-gpu-pas-aur` (cifrele T165: 239 ‰ / 128 ‰).
    **P6-137 (C-161 punctul 4, C-160 punctul 7 partea a patra, cyber-gpu `54563a5`): proba `mm_tc`.** Doar în ciclu cu
    `test-placa … --mm-tc` (ultima opțiune, după `--pas-aur`; `gpu_tur::MM_TC_IN_CYCLE`; în build-ul de test `gpu mm-tc-sim on|off`):
    după textele lui #513 (și după celelalte probe cerute), `gpu_i14::mm_tc_probe` verifică SHA-256 al lui `mm_tc`, îl urcă în VRAM,
    rulează seturile 0–4 din `mm_tc_probe::SETS` (bufferul ≤ 256 KiB în RAM, paginile de urcare ale arenei; câte o trimitere;
    `judge_set`), apoi `mm_tc_qkv`: bufferul `qkv-513` (~82,6 MB) în VRAM (dacă nu se poate: omis), intrările urcate prin arenă cu
    programul de copiere și recitite octet cu octet înainte de orice lansare, benzile + garda umplute cu NaN, 5 trimiteri cu timpul
    fiecăreia (doar pe placă; în SIMULARE sărite), benzile citite înapoi prin arenă → `judge_set` → rândurile `kt mm_tc …` în jurnal,
    `mm_tc …` și `proba mm_tc: TRECE / NU TRECE / NU A TERMINAT` în ieșire și în răspunsul ciclului. `SimGpu` cunoaște `mm_tc` (cu
    memoria partajată). Test: `kronos-gpu-mm-tc` (cifrele T171: 5/5 în margine, 69 ‰).
    **P6-141 (C-161 punctul 4, C-160 punctul 7 partea a cincea, cyber-gpu `44a4d16`): proba atenției „pe plăci”.** Doar în ciclu cu
    `test-placa … --atentie-placi` (ultima opțiune, după `--mm-tc`; `gpu_tur::ATTN_TILE_IN_CYCLE`; în build-ul de test
    `gpu atentie-placi-sim on|off`): după textele lui #513 (și după celelalte probe cerute), `gpu_i14::attn_tile_probe` verifică
    SHA-256 ale celor trei programe (`attn_fwd_tile`, `attn_back_tile0`, `attn_back_tile`), le urcă în VRAM (câte o pagină pentru cbuf
    +0 și QMD +0x800), rulează seturile 0–4 din `attn_tile_probe::SETS` (bufferul ≤ 2,2 MB în RAM, paginile de urcare ale arenei; câte
    trei trimiteri, în ordine, fiecare cu timpul ei; `judge_set`), apoi `attn_tile_big`: bufferul `atentie-513-b4` (~151 MB) în VRAM
    (dacă nu se poate: omis), intrările (~25 MB) urcate prin arenă și recitite octet cu octet înainte de orice lansare, intervalele
    citite + gărzile umplute cu NaN (bucăți ≤ 8 MiB, ~10 copii), 5 × fiecare program cu timpul fiecărei lansări (doar pe placă; în SIMULARE
    sărite), intervalele citite înapoi → `judge_set` → rândurile `kt atentie …` în jurnal, `atentie …` și `proba atentiei pe placi:
    TRECE / NU TRECE / NU A TERMINAT` în ieșire și în răspunsul ciclului. `SimGpu` cunoaște cele trei programe. Test:
    `kronos-gpu-atentie-placi` (ca T176: 5/5 în margine, toate elementele exacte).
    **P6-149 (nota Cyber-GPU `C-157_P2m`, cyber-gpu `31cfa2a`): „vechi lângă nou” la atenția pe plăci.** Cu `test-placa …
    --atentie-placi --atentie2` (`gpu_tur::ATTN_TILE2_IN_CYCLE`; în build-ul de test `gpu atentie2-sim on|off`): în aceeași probă,
    după lanțul vechi pe fiecare set, bufferul rescris și lanțul nou `attn_fwd_tile2` → `attn_back_tile0_2` → `attn_back_tile_2`
    (`launch_bytes2`, SHA-256 verificate, câte o pagină cbuf/QMD), citit → `judge_pair_set` (aceleași margini + comparația cuvânt cu
    cuvânt cu vechiul); la `atentie-513-b4` intrările rămân în VRAM, benzile umplute din nou cu NaN, 5 × fiecare program nou. Rânduri
    `kt atentie2 …` în jurnal, `atentie2 vechi langa nou …` și `atentie2 (vechi langa nou): TRECE / NU TRECE / NU A TERMINAT;
    identice cu vechii: DA / NU` în ieșire și în răspuns. Test: `kronos-gpu-atentie2` (5/5 în margine, 5/5 identice).
    **P6-163 (C-157, cyber-gpu `ab9b537`, nota `C-157_ADAM_RAM_m-v-in-RAM.md`): AdamW cu m, v în RAM.** Cu `test-placa …
    --ram-vram --adam-ram` (`gpu_tur::ADAM_RAM_IN_CYCLE`; în build-ul de test `gpu adam-ram-sim on|off`; obiectul motorului de copiere
    se alocă după I9 și când e cerută doar această probă): după proba RAM ↔ VRAM (doar dacă a trecut), `gpu_i14::adam_ram_probe` rulează
    pasul de aur mic pe plăci, `adamw_513` × 10 pași, de două ori pe aceeași arenă din RAM: planul de azi (`Plan::new_tiles`) și
    `Plan::new_tiles_mv_ram` + `adam_ram::RamMv` (m, v în RAM fixată după zona de control, locul de trecere în VRAM, înregistrările
    motorului de copiere imediat după cele ale lansărilor; o trimitere pe pas cu `adam_ram::encode_step`, ultima înregistrare
    așteptată = ultima copiere înapoi; `check_sync` după fiecare pas). Ambele judecate față de PyTorch; al doilea comparat bit cu bit
    cu primul (pierderi, norme, gradient și greutăți după pasul 1, greutăți după pasul 10, m, v); rândurile `kt adam-ram …`, verdictul
    `AdamW cu m, v in RAM: TRECE / NU TRECE / NU A TERMINAT / NU A RULAT` în ieșire și în răspunsul ciclului. Test:
    `kronos-gpu-adam-ram` (ca T193: aceiași biți; 75 → 78 lansări pe pas).
    **P6-142 (C-157 punctul 5 = C-151 punctul 2, cyber-gpu `0d22357`, nota `C-157_P5_ceas-termic.md`): ceasul termic în testul pe
    placă.** Doar în ciclu cu `test-placa … --tablou-viteza` (în locul lui `--tablou`; `gpu_tur::RUSD_EARLY`; în build-ul de test
    `gpu lant --sim --ciclu-viteza --tablou-viteza`): tabloul de bord e pornit imediat după canalul de lucru, ÎNAINTE de cererea de
    viteză maximă, citit „înainte”, la 1 s după cerere (`rusd_watch::compare_boost` → `kw viteza maxima vazuta pe tablou: URCATA / era
    deja sus / FARA EFECT`) și la final; fiecare citire trece prin ceasul termic (`rusd_watch::Watch`, pragurile propuse 80 / 85 / 70 °C,
    tablou mut > 10 s = oprire) → rândurile `kw`. „Oprire” la prima citire = cererea de viteză maximă nu se mai trimite. La final
    `rusd_stop_poll_only` (fără `INIT(0)`, ca de la os-323); dacă lanțul se oprește mai devreme, citirile se opresc oricum. Nicio comandă
    nouă pentru placă, doar momentul. În SIMULARE modelul tabloului trece în P0 / 1 770 MHz după o cerere acceptată (DEDUS).
    Test: `gpu-tablou-viteza`.
    **P6-328 (C-174, Adrian 3 dec 19:05): a doua citire la 0x20 sub 60 °C.** `EarlyDashboard::confirm_0x20` (înainte de
    `Watch::observe`, biblioteca neschimbată): 0x20 singurul motiv de oprire și temperatura < 60 °C → tabloul citit din nou după
    500 ms, ceasul termic decide pe a doua citire (oprire doar dacă 0x20 rămâne); 0x08 / 0x40 / 0x80, 0x20 la ≥ 60 °C sau fără
    temperatură și ≥ 85 °C = oprire imediată. Rândurile `kw 0x20 …` (temperatura, a doua citire, hotărârea). Test:
    `second_look_self_test` în `kronos-gpu-antrenare-513-tablou`.
    **P6-145 (C-157 punctul 7, etapa 5 / P9, cyber-gpu `0d22357`, nota `C-157_P7_simbol-pe-placa.md`): simbolul ales rămâne pe
    placă — mai multe poziții pe o sonerie.** Doar în ciclu cu `test-placa … --argmax-fara-copie [--dieta2] --lot` (lista implicită
    `lipita-ln-32`; `gpu_tur::BATCH_IN_CYCLE`; în build-ul de test `gpu lot-sim on`). După textele cu o poziție pe trimitere, aceeași
    generare din nou pe loturi (`Generation::next_batch` → `kronos_batch::batch_launches` → o trimitere `EachLaunch` → o citire a
    `16 × poziții` octeți → `read_results` → `accept_batch`): întâi loturi de 4, apoi tot textul — sau câte poziții încap în zona de
    comenzi (32 KiB; #513: 88 de lansări × 48 octeți pe poziție → 7 poziții). Programul nou `embed_dev` (în VRAM lângă `argmax`) ia
    simbolul din rezultatul argmax al poziției de dinainte; rezultatele: câte 16 octeți pe poziție imediat după logit-uri, umplute
    cu 0xEE înainte. Zonele de lansări și înregistrări cresc la `K × 88`; după un lot, numărătoarea trimiterilor sare peste
    înregistrările lui (semaforul trebuie să crească). Dieta 2 (așteptarea planificată) e oprită pe durata lotului. Judecata: aceleași
    4 cuvinte argmax pe fiecare poziție și aceleași simboluri ca rularea cu o poziție pe trimitere; la prima diferență raport, fără
    altă încercare. Rânduri `kt lot …` (poziții K, sonerii, mediana plăcii pe poziție, driverul pe lot: construire / scriere /
    trimitere + așteptare / citire, simb/s) și verdictul `lot (simbolul ramane pe placa)`. Test: `kronos-gpu-lot`.
    **P6-138 (C-157 punctul 2, nota Cyber-GPU `C-157_P2j`, `0c46879`): dieta 2 și cu argmax fără copie.** `test-placa …
    --argmax-fara-copie --dieta2` e acceptat acum: merg doar bucățile A (două înregistrări pe pozițiile care nu hrănesc profilul
    `kp`) și B (așteptarea planificată), care sunt în `submit`; C și D (amprenta, argmax pe biți) rămân în `run_token`. În `run_top`:
    contoarele dietei 2 pe poziție, profilul și mediana argmax doar pe pozițiile complete, umplerea cu 0xEE doar a celor 16 octeți
    (`gpu_i11::ram_write_at`). Nimic nou pentru placă. Test: `kronos-gpu-argmax-top-d2`.
    **P6-123 (C-155 punctul 3, cyber-gpu `3683ef4`): argmax pe placă, proba.** Doar în ciclu cu `test-placa … --argmax-placa` (după
    `--k651`, înainte de `--dieta2`; `gpu_tur::ARGMAX_IN_CYCLE`; în build-ul de test `gpu argmax-sim on|off`): fiecare simbol al lui
    `kronos --gpu` se termină cu copia logit-urilor și programul `argmax` (`nvidia_ga104::argmax::launch`; 16 octeți imediat după
    logit-uri, umpluți cu `0xEE`); la fiecare poziție cele 4 cuvinte = `argmax_result` al logit-urilor copiate (prag 0), altfel
    prima poziție diferită e scrisă. Simbolul se alege tot pe procesor; timpul lansării argmax e ținut separat de profilul `kp`.
    Rânduri `kt argmax placa = procesor: X/Y`, `kt median argmax placa (us)`, verdictul și în răspunsul ciclului. Test: `kronos-gpu-argmax`.
    **P6-126 (C-155 punctul 4, nota Cyber-GPU `C-157_P2f`, `dc4edf0`): argmax fără copie — simbolul ales pe placă.** Doar în ciclu cu
    `test-placa … --argmax-fara-copie` (în locul lui `--argmax-placa`; nu cu `--lipit`/`--ln-nou`/`--sferturi`/`--ln-32`; cu `--dieta2` din P6-138;
    `gpu_tur::ARGMAX_TOP_IN_CYCLE`; în build-ul de test `gpu argmax-sim fara-copie`): fiecare simbol se termină doar cu programul `argmax`
    (în locul copiei), OS-ul citește cei 16 octeți (`gpu_i11::ram_read_at`) și ia simbolul de acolo (`TopRunner for BoardRunner`,
    `Generation::run_top`). După placă, procesorul (aceeași verificare ca la `kronos --gpu`) calculează simbolul fiecărei poziții:
    trebuie să fie al plăcii. Logit-urile nu se citesc: fără amprentă și fără abatere. Rânduri `kt argmax fara copie: simbolul placii =
    procesorului: X/Y`, `kt median citirea rezultatului (us)`, verdictul și în răspunsul ciclului. Tot aici, proba cu copie citește doar
    cei 16 octeți și verifică după ceasul rândului „argmax” (propunerea 1 a notei). Test: `kronos-gpu-argmax-top`.
    **P6-124 (C-155 punctul 4, cyber-gpu `9d256ca`): cursa înmulțirilor pe sferturi.** Doar în ciclu cu `test-placa … --sferturi` (în
    locul celorlalte alegeri de listă, înainte de `--k651`; `gpu_tur::QUARTERS_IN_CYCLE`; în build-ul de test `gpu lipit-sim sferturi`):
    același text de două ori, lista lipită (`Fused`), apoi lista lipită pe sferturi (`Fused32`: `q8_fused32`, `q8_matvec32`, aceleași
    88 de lansări și cbuf-uri). Corect = aceleași simboluri și abaterea sub 1e-4 (`kt sferturi fata de lipit …`); viteza = mediana pe
    simbol a fiecărui fel de lansare în ambele rulări, un fel de înmulțire trece pe sferturi doar cu câștig ≥ 50 ‰ (`kt sferturi: …`).
    Test: `kronos-gpu-sferturi`.
    **P6-128 (C-157 punctul 2, cyber-gpu `feb0819`): lista aleasă `lipita-ln-32`.** Doar în ciclu cu `test-placa … --ln-32` (în locul
    celorlalte alegeri de listă; `gpu_tur::LN32_IN_CYCLE`; în build-ul de test `gpu lipit-sim ln-32`): același text cu `lipita-ln`
    (implicitul), apoi cu `lipita-ln-32` (LayerNorm nou + toate înmulțirile pe sferturi; nimic nou pentru placă), comparate ca la
    P6-124 (`kt ln-32 fata de lipita-ln …`, tabelul pe feluri). `kt lista` = 6. Test: `kronos-gpu-ln32`.
    **P6-119 (C-157 punctul 3, cyber-gpu `367edf4`): dieta 2 a driverului.** Doar în ciclu cu `test-placa … --dieta2` (după alegerea
    listei, înainte de `--p8`; `gpu_tur::DIET2_IN_CYCLE`; în build-ul de test `gpu dieta-sim 2`). Nimic nou pentru placă: (A) pe
    pozițiile care nu hrănesc profilul `kp` (toate în afară de 0, 1 și din 8 în 8) se citesc doar prima și ultima înregistrare
    (`gpu_i11::run_records_d2`, `kronos_diet2::ends_span`); (B) așteptarea planificată (`kronos_diet2::poll_planned`, `WaitPlan`
    uitat la orice eroare); (C) amprenta FNV-1a după oprirea ceasului simbolului; (D) argmax pe biți (`argmax_bits`). Rânduri
    `kt dieta 2 …` + un rând în ieșire. Test: `kronos-gpu-dieta2` (aceeași amprentă `0x8b78e4e7` ca `kronos-gpu-singur`).
    **P6-112 (C-157 punctul 2b, propunerile 1–3; nota centrului de comandă 21 nov 13:00): pozițiile lente.** (1) Cât rulează textele
    lui `kronos --gpu`, rândurile de rutină stau în memorie (`gpu_i6::GenHold`): nicio scriere pe stick între poziții; peste 1024 de
    rânduri ținute se aruncă jumătatea cea mai veche (inel, rândul `kt randuri de rutina aruncate`); se scriu la primul rând important,
    la închiderea jurnalului sau la panică. (2) Înaintea textelor: `flush_live` + nota `kt generarea incepe` (scrise în afara ceasului
    poziției 0). (3) `TokenIo::write` uită din umbre doar cuvintele scrise (`WriteShadow::forget_range`). În ciclu, lista lipită e acum
    **implicită** (`gpu_tur::FUSED_ONLY_IN_CYCLE`): `test-placa` = doar lista lipită; `--lipit` = amândouă, comparate; `--simplu` = doar
    lista simplă (ca `os-324`). Comparația `--lipit` are acum prefixul `kronos --gpu:` (ajunge în raportul ciclului) și rândurile de jurnal
    `kt lipit fata de simplu: logit-uri diferite` / `… simboluri identice`; plus `kt lista (0 simpla, 1 lipita, 2 comparate)`.
    Teste: `kronos-gpu-singur` (`gpu lipit-sim singur`), `jurnal-panica` (1100 de rânduri și goliri în generare, nicio scriere; 512 aruncate).
    **P6-107 (C-154, cyber-gpu `4925469` = C-147 punctul 7): „dieta driverului”**, doar pentru `kronos --gpu` și doar în testul
    obișnuit al ciclului (`gpu_tur::DIET_IN_CYCLE`, pus de `ciclu::board_test`; în build-ul de test `gpu dieta-sim on|off`): (1) pushbuffer-ul
    se scrie prin umbră (`kronos_fast::ShadowedMemory` în `gpu_i11::run_records_with`) — doar cuvintele schimbate de la simbolul de
    dinainte; umbra se uită la orice eroare și la orice `TokenIo::write`; (2) înregistrările nu se mai zerorizează (doar la prima trimitere
    a generării). Nimic nou trimis la placă. Rânduri noi (cu sau fără dietă): `kt dieta (0/1)`, `kt cuvinte VRAM pe simbol (median)`,
    `kt median citirea logit-urilor (us)`, `kt median argmax (us)`, `kt abaterea maxima … (f32, biti)`, `kt amprenta logit-urilor …`;
    raportul ciclului are blocul „viteza fata de os-322”. Test: `kronos-gpu-dieta` + `tools/after-kronos-gpu-dieta.sh` (același text cu
    și fără dietă: aceeași amprentă, aceleași 43 de sonerii, mai puține cuvinte VRAM cu dieta).
    Test: `kronos-gpu` (aceleași 43 sonerii) + `kronos-gpu-strica` (`--strica-verificarea 6`: refuzul exact la poziția 6).
    **`kronos --gpu` (P6-62 pas 3):** shell-ul întreabă `DA` (ca la `gpu lant`), apoi `/bin/kronos` cere prin apelul 43 lanțul întreg;
    la `i14-simbol`, după ce modelul de control a trecut, rulează cererea (modelul dat, textul + n simboluri greedy, fiecare simbol judecat
    față de procesor, același cod `run_model`). Orice eroare (fără `DA`, build care nu poate scrie, lanț oprit, simbol greșit, timp depășit)
    → kronos continuă pe procesor, cu notă. Refuzat de bucla automată și de consola la distanță. Zona de comenzi a canalului: 16 KiB
    (`gpu_i10::PUSH_BYTES`, două simboluri #513 în zbor, răspunsul cyber-gpu din 7 nov).
    Programele vin direct din biblioteca fixată (`transfer::COPY_B128`, `q8_matvec::Q8_MATVEC`). **Pe placă: neîncercat.**
  - Test: `gpu-tur` (`gpu tur --sim` pe modelul plăcii din workstation; `gpu lant --sim` cu `DA` oprit la I7 cu Bus Master înapoi;
    `--eroare` oprit la I6, Bus Master tot înapoi; `--doar-citire` 0 scrieri; `tools/after-gpu-tur.sh` verifică jurnalele de pe disc),
    `gpu-scrie` (`gpu lant` → „nicio placa NVIDIA”), `tools/after-gpu.sh` (în `gpu_tur.rs` tot ce poate scrie e doar în build-ul `gpu-scrie`).
    **Nimic nu a rulat pe placa reală.**
- **Variantele I8: `gpu variante` și `gpu lant --varianta N` (P6-78, comanda C-108):** cyber-gpu `49e6685` (`20830f5` + docs) dă
  `nvidia_ga104::gsp::variants` — 10 variante numerotate (nume, „ce schimbă”, sursa publică) pentru ce primește GSP-RM la prima pornire.
  `gpu variante` = lista (fără placă; permisă și în bucla automată). `gpu lant --varianta N` (număr verificat înainte de `DA`; greșit → nimic
  scris) arată varianta pe ecran și o scrie în jurnal (`valoare varianta I8 (C-108): …`); `gpu_i7::prepare` folosește setările variantei
  (`GspFwWprMeta.flags`, `bDmemStack`) și, dacă varianta vrea RPC-urile de pornire înainte de Booter, le pune în coadă (RAM), iar
  `gpu_i7::booter` sună soneria (același registru ca la I8) înainte de Booter; `gpu_i8::init` le trimite doar dacă nu sunt deja în coadă.
  Fără `--varianta` = exact os-283. Refuzat în bucla automată și din hub, ca orice `gpu lant`.
  - Test: `gpu-var` (lista; 99 și număr lipsă refuzate; varianta 1 fără `DA` oprită; cu `DA` în SIMULARE: RPC-urile puse la I7, soneria
    înainte de Booter, I8 „(puse la I7)”, `GSP_INIT_DONE`, modelul a primit [72, 73]; `gpu lant --varianta 2` fără placă → „nicio placa NVIDIA”).
    **Pe placă: neîncercat.**
- **Laptopul ASUS TUF F15 (GA106) și „trezirea minimă”: `gpu tur --trezire` (P6-85, comanda C-116):** cyber-gpu `6b6bb38`
  (`ids::lookup_ampere`, `probe::probe_config_ampere`, `read_tour::run_tour_ampere` / `run_tour_awake`, `gpu_pci::mem_space`).
  Placa laptopului (`10de:2520`, RTX 3060 Laptop) e recunoscută **doar pentru citire**: `gpu identifica`, `gpu gfw/vbios/fwsec` și
  `gpu tur` o arată cu „familia GA106”; firmware-ul laptopului lasă bitul Memory Space oprit, deci fără trezire nu se citește nimic
  (mesajul vine din bibliotecă). `gpu tur --trezire` — doar în build-ul stick-ului de test (`gpu-scrie`), după `DA`, refuzat în bucla
  automată și din hub — pornește bitul 1 din registrul Command al PCI printr-un gard nou (`gpu_i6::hw::MemorySpaceOnlyConfig`: doar
  Command, doar bitul 1), face turul de citire prin fereastra BAR0 doar-citire și repune Command la final (și când turul pică).
  Rezultat: 2 scrieri în configurația PCI, 0 în registrele plăcii; jurnalul pe stick + `trimite`. `gpu lant` / `gpu i6` /
  `gpu recupereaza` refuză GA106 cu motivul (pasul 3 din C-116 cere un „DA” separat). Fără `--varianta`, `gpu lant` folosește acum
  varianta implicită a bibliotecii (1, `rpc-inainte`, cea care a trecut I8 pe placă). În I9 (`gpu_golden.rs`) mesajele GSP-RM primite
  în așteptarea răspunsului intră în jurnal (`QueueTransportBellKeep` + `journal_skipped`, propunerea cyber-gpu).
  - Test: `gpu-ga106` (`hw` cu modelul din SMBIOS; `gpu tur --trezire` refuzat fără `gpu-scrie`; `--sim` fără `DA` oprit; cu `DA`:
    `chip.familie = GA106`, `pci.trezire`, 2 scrieri în configurație, 0 în registre, Command repus 0000, și la fel când BOOT_0 nu
    răspunde; turul fără trezire oprit înainte de orice citire BAR0; lanțul refuză GA106). `tools/after-gpu.sh` verifică gardul nou și
    că `tour_awake()` e chemat doar după `DA`. **Pe laptop: neîncercat.**
- **`gpu recupereaza` (P6-74, comanda C-103, fișierul `gpu_rec.rs`):** după un lanț oprit (ex. la I8), placa rămâne cu WPR2 ridicat și
  cere pornire rece. Calea publică a driverului NVIDIA 570.144 (MIT) și a nouveau: programul semnat `booter_unload-570.144.bin` (de pe
  stick, al 4-lea fișier I4) pe SEC2 cu cutiile (0xFF, 0xFF) — `falcon::booter_unload_dma` din cyber-gpu `bcc314e` (reset GSP, reset SEC2,
  Booter Unload, cutia 0, WPR2 recitit 0). OS-ul: imaginea în RAM (semnătura aleasă după siguranța SEC2, zonă proprie rezervată, recitită),
  cere `DA`, Bus Master pornit doar în jurul programului și pus la loc, apoi pregătirea I6 din nou (doar citire): dacă trece, `gpu lant`
  merge fără repornire. Doar în build-ul `gpu-scrie`; refuzat de bucla automată și de hub. `gpu identifica` arată și rândul
  „reset (C-103, doar citire)”: FLR, `No_Soft_Reset`, starea D (`gpu_pci::caps::reset_capabilities`, 0 scrieri).
  - Test: `gpu-rec` (`gpu recupereaza --sim`: fără `DA` oprit; cu `DA` modelul după un lanț oprit la I8 → WPR2 coborât, I6 trece din nou,
    0 scrieri în registrele WPR2; `--eroare` = WPR2 rămâne ridicat → NU TRECE; fără `gpu-scrie` → refuz), `tools/after-gpu.sh`
    (în `gpu_rec.rs` tot ce poate scrie e doar în build-ul `gpu-scrie`), `gpu-sim` (rândul de reset). **Pe placă: neîncercat.**
- **Primele scrieri în placă: `gpu pregatire-i6` și `gpu i6 --scrie` (P6-40, comanda C-52, fișierul `gpu_i6.rs`):** Cyber-GPU fixat pe
  `9597863` (≥ `d879742`; față de `aee06c4` doar adăugări: `fuse`, `i6_check`, `i6_log`, `gpu_pci::bus_master`, `Journal::with_sink`).
  - `gpu pregatire-i6` = pasul 1 al ferestrei I6, **doar citire**: FWSEC în VBIOS, siguranța FWSEC → semnătura, VRAM, WPR2, regiunea FRTS,
    „criteriul I6-citire”. Fereastra `ReadOnlyBar0Window` are acum lungimea dată: 4 MiB pentru I2–I3b, **16 MiB** pentru I6 (siguranțele
    sunt la `0x824xxx`); tot pagină cu pagină, fără drept de scriere.
  - Jurnalul pe loc: fiecare acces la placă (citire, scriere, pas) e scris cu ora în `/usb/raport/gpu-jurnal-NNN.txt` și golit pe stick
    înainte ca biblioteca să facă accesul următor. După `gpu i6 --scrie` fișierul e recitit și verificat cu `i6_log::check_i6`.
  - `gpu i6 --scrie` (cere `DA` tastat): pregătirea, FWSEC + semnătura + comanda FRTS copiate în RAM (zonă de 64 KiB, contiguă, între
    16 MiB și 4 GiB, rezervată pentru totdeauna), Bus Master pornit, FWSEC-FRTS pe falcon-ul GSP prin `GuardedBar0`, Bus Master pus la
    loc **și la eroare**. Adaptoarele care pot scrie (`mod hw`) există **doar** în build-ul `gpu-scrie` (stick-ul de test,
    `tools/build.sh --gpu-scrie --usb`, în Release: `kernel-gpu-scrie` și `cyber-universe-gpu-scrie-usb.img`), cu gardul lor: în configurație
    doar registrul Command cu doar bitul 2 schimbat; în BAR0 doar fereastra GSP `0x110000–0x113FFF`. Fără `gpu-scrie` comanda doar refuză.
  - Test: `gpu-i6` (`gpu pregatire-i6 --sim`; `gpu i6 --scrie --sim` refuzat fără `DA`; cu `DA`: zona DMA reală a OS-ului citită de modelul
    falcon-ului `gpu_sim::fake_gsp`, 22 de blocuri, 84 de scrieri în cele 18 registre din plan, WPR2 = regiunea FRTS, Bus Master înapoi,
    jurnalul de pe disc TRECE la `i6_log`; `--eroare`: FWSEC cu cod de eroare → Bus Master tot pus la loc; `tools/after-gpu-i6.sh` verifică
    fișierele de pe disc), `gpu-scrie` (build-ul stick-ului de test în QEMU: fără `DA` nimic, cu `DA` → „nicio placa NVIDIA”),
    `tools/after-gpu.sh` (gardul din sursă), `tools/release-files.sh` (nucleul normal nu conține adaptoarele). **Nimic nu a rulat pe placa
    reală**; pe RTX 3070 Ti doar în fereastra cu Adrian de față.
- **`hda.rs` — placa de sunet Intel High Definition Audio (P6-TUF-24, pasul 1, coada #22 a Laboratorului TUF).**
  - Ce face:
    - resetează controlerul și vorbește cu codecul prin cozile CORB / RIRB, fără întreruperi;
    - citește graful codecului și îl scrie în jurnal (`sunet:   nod ...`);
    - alege fiecare pin de ieșire (difuzor, căști, ieșire de linie) care ajunge la un DAC, îl pornește și îi deschide amplificatoarele la 0 dB;
    - cântă un flux: PCM 16 biți stereo, 48 kHz, dintr-un inel de 128 KiB în memorie DMA păzită (`frame::pin`, „hda”);
    - un fir de sistem urmărește poziția plăcii (LPIB) la 10 ms și șterge ce s-a cântat, ca un inel lăsat gol să cânte liniște, nu sunet vechi;
    - după o secundă fără nimic de cântat, fluxul se oprește singur.
  - Pornirea, cu condițiile centrului (5 dec, 11:00):
    - la boot doar sub hipervizor (QEMU, bitul CPUID `hypervisor`);
    - pe hardware real e oprită până la `sunet porneste`;
    - refuzată cât stickul are un test de placă (`revenire::swap_refused`: `laborator-ocupat.txt` ≠ LIBER sau `auto/teste.txt`);
    - nimic în placa video.
  - Programele o folosesc prin apelul `SYS_AUDIO` (49): text, cântă, pornește, volum, așteaptă golirea, oprește. Linia de comandă e `/bin/sunet`.
  - Surse: specificația publică Intel HD Audio rev. 1.0a. Codul altor drivere nu a fost citit.
  - Test: scenariul `sunet`, cu `-device intel-hda -device hda-output` și `-audiodev wav`. Python (`tools/after-sunet.sh`) verifică fișierul WAV scris de QEMU: 440 Hz ±0,5, 1,00 s ±2%, vârful și RMS ±5%, fără goluri.
  - Pe placa TUF reală: neîncercat. Prima dată cu Adrian de față („se aude?”).

- **Sănătatea discurilor (P6-TUF-29, coada #27 a Laboratorului TUF), doar citire.**
  - `nvme.rs`: Get Log Page 02h (SMART / Health Information, NVMe Base 1.4 §5.14.1.2): temperatura, uzura, rezerva,
    orele, pornirile, erorile; verdictul din avertizările discului.
  - `ahci.rs`: SMART RETURN STATUS, READ DATA, READ THRESHOLDS (ATA8-ACS §7.52), numai dacă discul are SMART pornit;
    OS-ul nu îl pornește niciodată singur.
  - Se citesc doar la cerere (`SYS_DISKS` op 1, programul `discuri`). Test: scenariul `discuri`.
- `pasi513_serii.rs` (P6-465, C-197, PREDARE Cyber-GPU `31c1349`): seriile pe pas ale rulării #513 (`train_513_resident`)
  primesc loc pentru toți pașii înaintea pașilor, ca heap-ul să rămână plat într-o rulare lungă (noaptea 13→14: +75 MiB la
  20 000 de pași, pasul 71 → 379 ms; partea mare era profilul `nvidia-ga104`, reparat de Cyber-GPU). Depinde de
  `gpu_golden::StepSample` și `nvidia_ga104::train_profile`. Test: scenariul `memorie` (`probe`: martorul fără limită
  crește, 50 000 de pași cu heap-ul +0 KiB și lista liberă la fel de scurtă).
