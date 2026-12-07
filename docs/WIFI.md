# Wi-Fi în Cyber Universe (comanda C-118)

Ținta: laptopul ASUS TUF F15 are placa Wi-Fi **Intel AX201** (`8086:43F0`, la `00:14.3`). Ea e „CNVi”: jumătate din placă
(partea MAC) e în chipset-ul laptopului, cealaltă jumătate (radioul) e modulul mic de pe M.2. Adrian a spus „da” pe 13 nov 01:05
și a cerut ca **la fiecare test pe laptop să se testeze și Wi-Fi**. Cablul de rețea rămâne soluția de acum; Wi-Fi vine în pași mici.

## Pașii

| Pas | Ce face | Scrie în placă? | Stare |
|---|---|---|---|
| **W0** `wifi identifica` | găsește placa, citește configurația PCI și 5 registre de identitate (dacă placa e trează) | **nu** | gata în QEMU (P6-88), netestat pe laptop |
| W1 `wifi porneste` | reset, încărcarea firmware-ului de pe stick, mesajul „ALIVE” | da, după „DA” | cod gata, probat în QEMU cu placa imitată (P6-TUF-91); proba pe placă cu Adrian |
| W2 `wifi scaneaza` | scanare pasivă: lista rețelelor din jur (în hub doar numărul lor și canalele, **niciun nume de rețea**) | da, după „DA” | cod gata, probat în QEMU cu placa imitată (P6-TUF-91); proba pe placă cu Adrian |
| W3 conectare | întâi o rețea deschisă de test, apoi WPA2, apoi WPA3 (SAE); parola doar în seif (P6-TUF-28) | da, după „DA” | — |
| W4 internet | DHCP, `trimite`, `hub asculta` prin Wi-Fi | da | — |

## Ce face Adrian la fiecare test pe laptop
1. `wifi identifica` → poză la ecran (sau `test tot`, care are rândul „wifi”; `analiza` pune placa în inventar).
2. `trimite` dacă există rețea (altfel raportul rămâne pe stick).

Dacă rândul spune „registrele CSR nu s-au citit: Memory Space oprit de firmware”, e normal: W0 nu pornește nimic. Ca la placa
video, pornirea lui va fi un pas separat, cu „DA”.

## Reguli legale (clean-room)
- Firmware-ul Intel (`.ucode` din linux-firmware, `Netwfw*.dat` din Windows) **nu se desface și nu se analizează**; îl descarcă
  Adrian, cu „da” scris la momentul respectiv, și stă doar pe stick (SHA-256 în documentație, fișierul niciodată în repo/hub).
- Driverul Windows nu se analizează.
- Permis: iwlwifi (GPL-2.0 OR BSD-3) citit **ca specificație** (offset-uri, câmpuri, structuri) — codul îl scriem noi; standardele
  IEEE 802.11, RFC-urile WPA2; comportamentul observat pe placa lui Adrian.

## Proba W1–W2 pe laptop (când o programează centrul cu Adrian)
1. Adrian descarcă firmware-ul din `linux-firmware` (de exemplu `iwlwifi-QuZ-a0-hr-b0-77.ucode`, versiunea 77) pe stick, în
   dosarul `firmware/`.
2. Tot acolo scrie `SUME.txt`, cu rândul dat de `sha256sum` pentru fișier.
3. Pe laptop, pornit de pe stick: `test tot`. Rândul „wifi-firmware” trebuie să spună „suma potrivita, versiunea 77…”.
4. `wifi porneste` → DA → poză. Așteptat: „ALIVE: stare CAFE”.
5. `wifi scaneaza` → DA → poză. În hub merge doar rândul „pentru raport” (numărul rețelelor și canalele).
6. Valorile de verificat pe placă sunt în `kernel/src/drivers/README.md`, la Wi-Fi. Dacă ALIVE nu vine după 3 încercări
   diferite, se notează în BLOCKERS.

Planul detaliat al pașilor W1–W4 (firmware, WPA2/WPA3, teste fără placă): `docs/plans/P6-TUF-36.md`; W1–W2 pas cu pas:
`docs/plans/P6-TUF-91.md`.
