# `ferestre.bin` (KFE1, versiunea 1) — pachetul pe șirul unic (S219)

Același format ca la pachetele 1.9 (scris de `unelte/pachet_os.py`, S165), totul little-endian:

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
| apoi | N = pași × adunare × lot începuturi (în simboluri, în ȘIRUL UNIC de mai jos) | int64 × N |
| apoi | N grupe (indicele în lista de nume) | uint8 × N |

**Ce e altfel față de 1.9:** începuturile sunt în șirul unic descris de `index.json` din acest dosar (bucățile W2, cu
aceleași nume și sume, urmate de bucata conversației), nu doar în W2. Grupa ultimă, `conversatie`, înseamnă o fereastră
care începe în partea de conversație a șirului; ea încape întreagă (context + K) în conversație. Toate celelalte
ferestre sunt EXACT cele din pachetul `S174_A_t304_s1163_lung`, la aceleași poziții. Lungimea ferestrei și trecerea între
faze: ca la 1.9 (context + K în faza pe bucăți, după ceas; context + 1 după aceea).
