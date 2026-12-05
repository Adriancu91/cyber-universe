# P6-TUF-29 — Discuri, doar citire (coada #27 a Laboratorului TUF, idei #9)

## Scop
Un program **„Discuri”**: ce discuri vede OS-ul (SSD NVMe, SATA, stickuri), ce partiții au, cât e de plină fiecare partiție
montată și ce spune discul despre sănătatea lui (SMART). Totul **doar citire**: nimic nu se scrie pe un disc, nici
pornirea SMART. Scrierea (formatare, partiționare) nu face parte din sarcină.

## Pași
1. Nucleul păstrează lista discurilor văzute la pornire (`block::register`), cu partițiile și locul montării
   (`fs::mount_own` pentru NVMe/SATA, `fs::mount_best` pentru stickuri).
2. Metode noi ale dispozitivelor bloc: `model()` și `health()`.
   - NVMe: Get Log Page 02h.
   - SATA: SMART RETURN STATUS, READ DATA, READ THRESHOLDS, numai cu SMART deja pornit.
   - Stickurile nu au sănătate (răspuns clar).
3. Apelul `SYS_DISKS` (50, grupa de citire a fișierelor): op 0 = lista ca text, op 1 = sănătatea discului n, cerută acum.
4. Programul `discuri`:
   - fereastra: lista discurilor în stânga; în dreapta fâșia partițiilor, rândurile lor cu spațiul liber, verdictul și valorile;
   - `discuri lista` și `discuri sanatate <n>` pentru terminal și agent.
5. Lansatorul („disc”, „ssd”, „partitii”, „sanatate”, „smart”…), README-uri.

## Fișiere
`kernel/src/block/mod.rs`, `kernel/src/drivers/{nvme,ahci}.rs`, `kernel/src/drivers/usb/storage.rs` (numele
stickului), `kernel/src/fs/mod.rs`, `kernel/src/syscall/mod.rs`, `user/src/lib.rs`, `user/src/bin/discuri.rs`,
`user/src/bin/lansator.rs`, `tests/scenarios.txt`, `tools/build.sh`.

## Test
Scenariul `discuri` în QEMU are un SSD NVMe cu GPT și trei partiții (EFI, date cu `cyber.rw`, Linux), discul SATA de test și un stick.
- Lista: toate trei discurile, partițiile cu tipul, formatul și montarea, spațiul liber.
- Sănătatea NVMe: temperatura din QEMU, 50 C.
- SATA: SMART cu verdict „in regula” și pragurile.
- Stickul: „nu spune nimic”. Discul 9: cod 1.
- Fereastra: captura `tests/screens/discuri.png`.
- Sumele primului MiB al fiecărui disc sunt identice înainte și după.

## Riscuri
- Discurile reale pot răspunde altfel la SMART: un eșec dă doar „necunoscut”, fără reîncercări agresive.
- Comenzile sunt doar de citire și nu se trimit în timpul unui test de placă (programul se pornește doar la cerere).
- Pe TUF-ul real trebuie încercat cu Adrian de față: NVMe-ul laptopului.

## Surse
- NVM Express Base Specification 1.4 (Get Log Page, SMART / Health Information).
- ATA8-ACS (SMART), Serial ATA AHCI 1.3.1.
- Semnificația uzuală a atributelor SMART (documentația publică a producătorilor de discuri).
- Idei (fără cod) din uneltele de discuri ale sistemelor desktop.
- Codul e scris de la zero.
