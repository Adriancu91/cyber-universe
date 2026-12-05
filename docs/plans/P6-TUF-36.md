# P6-TUF-36 — Wi-Fi: planul conectării (coada #34 a laboratorului TUF, O3) — DOAR PLAN

> Doar plan, fără cod. Continuă `docs/WIFI.md` (C-118, pasul W0 = P6-88 gata) cu pașii W1–W4. Fiecare pas care scrie
> în placă cere „DA”-ul lui Adrian la momentul lui, ca la placa video. Laboratorul nu atinge nicio placă: pașii se
> încearcă doar când Adrian pornește stickul pe laptop.

## Scop
OS-ul se conectează singur la rețeaua Wi-Fi de acasă (WPA2, apoi WPA3), fără cablu:
- pe laptopul ASUS TUF F15;
- pe workstation, după ce i se află placa.

Parola rețelei stă **doar în seif** (P6-TUF-28), niciodată într-un fișier text.

## Plăcile
| Calculator | Placa | Ce știm | Firmware (îl descarcă Adrian) |
|---|---|---|---|
| ASUS TUF F15 | Intel Wi-Fi 6 **AX201** 160 MHz, CNVi: MAC-ul în chipset-ul Tiger Lake `8086:43F0` (`00:14.3`), radioul HR B3 pe M.2 | Linux de pe TUF îl vede așa (`dmesg`, citit fără să ating placa) | `iwlwifi-QuZ-a0-hr-b0-77.ucode`, din `linux-firmware` (licența Intel de redistribuire, doar pe stick, cu SHA-256 notat) |
| Workstation | **necunoscută** | nu e în `docs/HARDWARE.md` | după `lspci -nn` / `wifi identifica` la următorul test acolo |
| ThinkPad (vechi) | Intel AX200 `8086:2723` (placă PCIe întreagă, nu CNVi) | din testul din 21 oct | `iwlwifi-cc-a0-77.ucode` |

AX201 (CNVi) și AX200 au aceeași familie de firmware („22000”, interfața `mvm`). Diferă felul în care se pornește partea din chipset, deci un driver le poate acoperi pe amândouă, cu o ramură mică la pornire.

## Pașii (continuarea tabelului din `docs/WIFI.md`)
1. **W1, pornirea plăcii** (scrie în placă, deci „DA”):
   - trezirea (`GP_CNTRL`, cererea de acces MAC), resetul;
   - inelele DMA pentru comenzi și primire;
   - încărcarea secțiunilor firmware-ului de pe stick (`/usb/firmware/<nume>.ucode`, verificat cu SHA-256 înainte);
   - așteptarea mesajului „ALIVE”;
   - oprirea curată.

   Pe ecran: versiunea firmware-ului raportată de placă. Dacă nu vine ALIVE în 1 s: reset, placa rămâne oprită, iar jurnalul spune de ce.
2. **W2, scanarea pasivă:** comanda de scanare a firmware-ului (UMAC) și lista rețelelor (SSID, canal, putere, securitate).
   - **Ecranul** arată numele.
   - **În hub și în rapoarte:** doar numărul de rețele și canalele, **niciodată numele sau adresele MAC** (sunt ale vecinilor).
3. **W3, conectarea:**
   - **a. O rețea deschisă de test** (telefonul lui Adrian ca hotspot fără parolă, pornit doar pentru test): autentificare și asociere prin comenzile firmware-ului.
   - **b. WPA2-Personal:**
     - PMK = PBKDF2-HMAC-SHA1(parola, SSID, 4096, 32);
     - strângerea de mână în 4 pași (EAPOL-Key), PTK prin PRF-SHA1 / KDF;
     - MIC-ul cu HMAC-SHA1 / AES-CMAC;
     - cheile CCMP date firmware-ului, care criptează în hardware.

     De scris în `crypto/`: SHA-1 (doar aici, pentru standard), PBKDF2, AES-128 (CMAC, plus key wrap pentru GTK). SHA-256 și HMAC există deja.
   - **c. WPA3-Personal (SAE):**
     - Dragonfly pe P-256 (`crypto/src/p256.rs` există), cu hash-to-element (H2E) ca să nu depindă de timp;
     - apoi aceeași strângere de mână în 4 pași, cu AKM 8;
     - PMF (cadre de management protejate) obligatoriu.
   - **Parola** vine din seif (`seif` pune `wifi:<ssid>`), cerută doar de nucleu. Fereastra Rețea are „Conectează”: alegi rețeaua din listă și scrii parola o singură dată, iar ea intră direct în seif.
4. **W4, internetul:**
   - DHCP-ul de azi pe interfața Wi-Fi;
   - ruta implicită: cablul, dacă e pus, altfel Wi-Fi;
   - `trimite` și `hub asculta` prin Wi-Fi;
   - reconectarea singură după o pierdere, cu așteptare tot mai lungă.

## Teste
- **Fără placă, pe TUF, în `cargo test` și în QEMU:**
  - vectorii oficiali IEEE 802.11-2020, anexa J: PBKDF2/PMK, PRF, strângerea de mână WPA2, SAE cu H2E;
  - vectorii RFC 3610 / NIST pentru AES-CCM și CMAC;
  - parserul de cadre beacon / EAPOL pe cadre capturate din specificație (nu din rețeaua vecinilor).
- **Un „AP” imitat în Python** (`tools/wifi-ap-proba.py`) joacă celălalt capăt al strângerii de mână WPA2 și SAE pe cadre EAPOL date prin portul serial al QEMU. Așa se verifică automatul de stări fără radio.
- **Pe placă,** doar cu Adrian, la fiecare test pe laptop, ca în C-118: W1, apoi W2, apoi W3a, W3b, W3c. Fiecare pas e un rând nou în `test tot` și o poză.

## Riscuri
- **CNVi:** pornirea părții din chipset are pași în plus față de o placă PCIe întreagă. Dacă W1 nu trezește placa după 3 încercări diferite, se notează în BLOCKERS și se oprește.
- **Firmware-ul** e o cutie neagră. Interfața de comenzi (`mvm`) se citește din iwlwifi doar ca specificație (GPL-2.0 OR BSD-3: idei și structuri, cod scris de noi). Firmware-ul nu se desface niciodată.
- **Securitatea:** SAE trebuie să fie în timp constant (H2E rezolvă partea cu parola). Cheile stau doar în nucleu și în placă, niciodată în jurnal.
- **Volumul:** e cel mai mare driver de până acum. Estimare: W1 ~3–5 sesiuni, W2 ~2, W3 ~5–8 (cu criptografia), W4 ~1–2.

## Întrebări pentru centru și Adrian
1. Ce placă Wi-Fi are workstation-ul? Un `lspci -nn` la următorul test acolo e de ajuns.
2. Pentru W3a: e în regulă un hotspot de telefon fără parolă, pornit doar cât ține testul?
3. Ordinea: întâi WPA2 și abia apoi WPA3? Asta presupune că routerul de acasă acceptă WPA2 sau modul mixt.

## Surse
- IEEE 802.11-2020 (cadre, EAPOL-Key, SAE/H2E, anexa J cu vectori);
- RFC 8110 / RFC 7664 (Dragonfly);
- RFC 2898 (PBKDF2), RFC 3610 (CCM), RFC 4493 (CMAC);
- iwlwifi doar ca specificație (vezi `docs/WIFI.md`, regulile clean-room).

Codul e al nostru.

## Stare
- **5 dec:** planul (acesta). Fără cod. Pașii W1+ cer „DA”-ul lui Adrian și laptopul pornit de pe stick.
