# P6-TUF-15 — Vizualizator de imagini (coada #13 a laboratorului TUF, O2)

## Scop
`imagini <fișier>` deschide o poză PNG, JPEG sau BMP. Celelalte poze din același dosar urmează cu n / p sau cu butoanele < >.

Comenzile:
- la început poza se potrivește în fereastră; + și - măresc și micșorează, 0 o potrivește din nou, 1 o arată la 100%;
- săgețile mută o poză mărită;
- r o rotește un sfert, în sensul acelor de ceas;
- Esc închide.

Fără fișier, deschide prima poză de pe stick, sau de pe `/disk` dacă nu e stick.

## Pași
1. **PNG:** decodorul existent `user/src/png.rs`, făcut pentru navigator. Nu e schimbat.
2. **`user/src/jpeg.rs` (nou), JPEG secvențial cu Huffman** (baseline și extended), pe 8 biți, gri sau YCbCr:
   - orice eșantionare (4:4:4, 4:2:2, 4:2:0), cu culoarea interpolată biliniar ca în JFIF;
   - marcaje de repornire;
   - IDCT pe 8×8 în două treceri.
   JPEG progresiv, cel fără pierderi, cel aritmetic și CMYK sunt refuzate cu un mesaj clar.
3. **`user/src/bmp.rs` (nou):**
   - antet de 40 de octeți sau V4/V5;
   - 1, 4, 8 biți (paletă), 16, 24 și 32 de biți, inclusiv cu măști (BI_BITFIELDS);
   - rânduri de jos în sus sau de sus în jos.
   RLE e refuzat.
4. **Pozele mai mari de 2048×2048** se micșorează cu un factor întreg (JPEG și BMP).
5. **Memoria:** alocările de 1 MiB și peste (fișierul, planurile, pixelii) primesc regiuni proprii prin `mem_map`. Restul vine dintr-un heap de 8 MiB.
   Așa imaginea programului rămâne sub limita nucleului de 64 MiB pentru un program.
6. **Lansatorul** găsește programul după „poze”, „jpg”…

## Fișiere
- `user/src/jpeg.rs` și `user/src/bmp.rs` (noi)
- `user/src/bin/imagini.rs` (nou)
- `user/src/bin/lansator.rs`
- `kernel/src/main.rs` (testul)
- `kernel/Cargo.toml`
- `tests/disk/imagini/poze/` (5 fișiere făcute cu PIL)
- `tests/scenarios.txt`

## Test
**Pe calculator, în timpul lucrului,** decodoarele au fost incluse cu `#[path]` într-un program de probă și comparate pixel cu pixel cu PIL (libjpeg):
- PNG și BMP (24 de biți, paletă, 32 de biți): identice;
- JPEG gri: diferență maximă 1;
- JPEG 4:4:4: diferență maximă 3;
- JPEG 4:2:0 și 4:2:2, inclusiv o mărime impară și marcaje de repornire: diferență maximă 3, medie 0,3;
- JPEG progresiv: refuzat.

**Scenariul `imagini`:** 12 verificări, plus captura. Verifică:
- mărimea, felul și suma pixelilor pentru fiecare poză. Sumele sunt cele de pe calculator; pentru PNG și rotire, sumele așteptate sunt calculate cu PIL;
- n / p, cu fișierul text sărit;
- rotirea (suma exactă a pozei rotite);
- mărirea și mutarea;
- un fișier care nu e poză dă mesaj clar;
- Esc închide.

## Riscuri
- **JPEG progresiv** e frecvent la poze de pe internet. E refuzat cu un mesaj și poate fi un pas următor.
- **Deschiderea pozelor din Files după tip** e pe ramura `wip/tuf-files2`, separată de acest lanț. Legătura (dublu clic pe poză deschide `imagini`) se face după unire.

## Surse
Specificațiile publice:
- ITU-T T.81 (JPEG): marcaje, decodarea Huffman F.2.2, IDCT A.3.3;
- JFIF 1.02 (YCbCr → RGB și centrele eșantioanelor);
- documentația publică Microsoft pentru BMP (BITMAPINFOHEADER, BI_BITFIELDS).

Nimic din libjpeg sau din alte decodoare. PIL a fost folosit doar pe calculator, ca să facă pozele de test și să compare rezultatele; nu e în OS.
