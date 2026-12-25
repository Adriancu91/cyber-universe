# `ferestre.bin` (KFE1, versiunea 1)

Scris de `unelte/pachet_os.py` (S165). Totul little-endian.

| loc | ce | tip |
|---|---|---|
| 0 | `KFE1` | 4 octeți |
| 4 | versiunea (1) | uint32 |
| 8 | pași | uint64 |
| 16 | adunare (loturi pe pas) | uint32 |
| 20 | lot (ferestre pe lot) | uint32 |
| 24 | context | uint32 |
| 28 | K (faza pe bucăți) | uint32 |
| 32 | numărul de grupe G | uint32 |
| 36 | G nume: fiecare = uint32 lungimea + octeții UTF-8 | text |
| apoi | N = pași × adunare × lot începuturi (în simboluri, în șirul W2) | int64 × N |
| apoi | N grupe (indicele în lista de nume; 255 = fără amestec, tragere uniformă) | uint8 × N |

Fereastra i (i = (pas × adunare + lot_din_pas) × lot + j) începe la `inceput[i]` în șirul de simboluri al datelor W2
(`lucru/bucati/w2_amestec_be12`, citit ca `ModelTrepte._sirul`) și are:
- **context + K** simboluri cât bucla e în faza pe bucăți (după CEAS: primele `minute_bucati` minute);
- **context + 1** simboluri după aceea.
Începuturile NU depind de fază (aceeași tragere în ambele): doar lungimea ferestrei se schimbă, iar trecerea se face după
ceas, nu la un pas fix. Pașii rulării de referință pe faze sunt în `reteta.json` → `referinta`.
