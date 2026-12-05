# P6-TUF-16 — Arhive .zip / .tar (coada #14 a laboratorului TUF, O2)

## Scop
Programul `arhive` deschide și face arhive ZIP, TAR și TAR.GZ. Se poate folosi din terminal sau de către agent:
- `arhive lista <arhiva>` arată ce e în arhivă;
- `arhive scoate <arhiva> [dosar]` despachetează într-un dosar nou;
- `arhive fa <arhiva.zip|.tar|.tar.gz|.tgz> <cale>...` împachetează fișiere și dosare.

Cu un singur nume, `arhive <arhiva>` deschide o fereastră cu lista și butonul „Scoate tot”.

Reguli de siguranță:
- despachetarea nu scrie niciodată în afara dosarului nou. Numele cu `..`, căile absolute și literele de disc sunt sărite și raportate;
- nu scrie peste un dosar sau un fișier care există deja.

## Pași
1. `user/src/arhiva.rs` (nou):
   - CRC-32;
   - un compresor DEFLATE: LZ77 cu lanțuri de hash, un bloc cu codurile Huffman fixe. Decodorul e `png::inflate`, care exista deja;
   - ZIP: citire prin directorul central, cu metodele 0 și 8 și CRC verificat; scriere cu DEFLATE când e mai mic, altfel nemodificat. Numele UTF-8 au bitul 11. ZIP64 și arhivele criptate sunt refuzate cu un mesaj;
   - TAR: ustar cu prefix, nume lungi GNU („L”), `path` din pax („x”). Legăturile și dispozitivele sunt sărite și numărate;
   - gzip în jurul TAR;
   - `safe_name`.
2. `user/src/bin/arhive.rs` (nou): comenzile, fereastra și alegerea unui nume liber (x, x-2…).
3. Alocatorul mixt (heap mic, iar blocurile de 1 MiB și peste prin `mem_map`) a fost mutat din `imagini` în bibliotecă, ca `cyber_user::heap_mare!`. Acum îl folosesc amândouă programele.
4. Lansatorul îl găsește după „zip”, „tar”, „comprima”…

## Fișiere
- `user/src/arhiva.rs` și `user/src/bin/arhive.rs` (noi)
- `user/src/heap.rs` (`Mixed`, `heap_mare!`)
- `user/src/bin/imagini.rs`
- `user/src/bin/lansator.rs`
- `kernel/src/main.rs`
- `kernel/Cargo.toml`
- `tests/disk/arhive/`
- `tools/after-arhive.sh`
- `tests/scenarios.txt`

## Test
**Pe calculator, în timpul lucrului,** codul a fost inclus cu `#[path]` într-un program de probă:
- DEFLATE: comprimat și decomprimat înapoi identic, inclusiv pe date aleatoare și pe `main.rs` (196 KB → 62 KB);
- arhivele făcute de noi (ZIP, TAR cu nume de 130 de caractere, TGZ) sunt citite corect de Python (`zipfile`, `tarfile`, `testzip` fără erori);
- citim corect arhivele făcute de Python și de GNU tar (ustar, GNU, pax, gz), cu aceleași CRC.

**Scenariul `arhive`:** 15 verificări, plus captura, plus `tools/after-arhive.sh`. Verifică:
- un ZIP făcut de Python și un TGZ GNU sunt listate și despachetate, iar fișierele sunt identice octet cu octet cu sursele;
- un ZIP rău (`../iesit.txt`) nu scrie afară;
- OS-ul face `.zip` și `.tar.gz` din surse și le despachetează înapoi identic;
- nu scrie peste o arhivă sau un dosar existent;
- fereastra despachetează cu Enter;
- după test, Python citește arhivele făcute de OS de pe discul de test: toate fișierele sunt identice cu sursele.

## Riscuri
- **Compresorul folosește doar codurile fixe.** Comprimă mai slab decât zip sau gzip (pe text, cam 30% față de 25%), dar e corect și simplu. Codurile dinamice pot veni mai târziu.
- **Arhiva se citește întreagă în memorie,** cel mult 256 MiB. E suficient pentru stick; arhivele foarte mari se refuză cu un mesaj.

## Surse
Specificațiile publice:
- PKWARE APPNOTE.TXT (ZIP);
- POSIX ustar (IEEE 1003.1), cu numele lungi GNU și antetul pax;
- RFC 1951 (DEFLATE) și RFC 1952 (gzip).

Nimic din zlib, Info-ZIP sau libarchive. Python și GNU tar au fost folosite doar pe calculator, pentru verificare.
