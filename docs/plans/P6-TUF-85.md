# P6-TUF-85 — Acceleratorul de descărcare (coada #84 a Laboratorului TUF)

## Scop
Un fișier mare se descarcă mai repede și nu se pierde la o întrerupere. Fișierul se împarte în 4–8 bucăți, descărcate
în paralel cu cereri HTTP `Range`. Descărcarea continuă de unde a rămas, iar la final suma SHA-256 e verificată.
Serverele sunt respectate:
- cel mult 8 conexiuni la un server;
- cererile de pauză (429 / 503 cu `Retry-After`) sunt ascultate;
- nicio limită a serverului nu e ocolită.

**Fără împărțire pe mai multe legături de rețea** (Adrian, 5 dec 20:45).

## Pași
1. **Programul `/bin/descarca`** (`user/src/bin/descarca.rs`): `descarca <adresa> [destinatie] [--bucati 1-8] [--sha256 <hex | adresa>]`.
   - Destinația implicită e `<acasa>/descarcari/<nume>`, unde „acasă” vine de la P6-TUF-81.
   - Merge pe `http://` și `https://`; HTTPS-ul are certificatul verificat, ca în celelalte programe.
2. **Sonda:** o cerere `Range: bytes=0-0` urmează până la 5 redirectări și află patru lucruri:
   - mărimea;
   - dacă serverul dă bucăți (răspunde 206);
   - `ETag` / `Last-Modified`;
   - adresa finală.

   Un server fără `Range` primește o singură conexiune. Un server care nu spune mărimea e refuzat, pentru că fără mărime nu se pot face nici bucăți, nici reluare.
3. **Câte bucăți:**
   - 1 sub 2 MiB;
   - 4 până la 256 MiB;
   - 8 peste;
   - sau `--bucati`.

   Fiecare bucată are un fir și o singură conexiune deodată, deci cel mult 8 conexiuni la server.
4. **Fiecare încercare scrie un fișier-segment nou**, `<dest>.descarc/s<început în hex>.bin`.
   - Partea deja descărcată se află din mărimile segmentelor; nu se recitește nimic.
   - O conexiune tăiată duce la o încercare nouă, din locul exact unde a rămas. Pauzele cresc: 1, 2, 4, 8, 16 s, cel mult 6 încercări.
   - `If-Range` cu validatorul: un fișier schimbat pe server nu e amestecat cu cel vechi.
5. **Reluarea:** `stare.txt` din dosarul de lucru ține adresa, mărimea, validatorii și bucățile.
   - Aceeași comandă, rulată din nou, cere doar ce lipsește.
   - Dacă fișierul s-a schimbat pe server, segmentele vechi se șterg și descărcarea pornește de la zero.
6. **Finalul:**
   - bucățile se lipesc în ordine, în `<dest>.nou`, cu SHA-256 calculat pe drum;
   - mărimea e verificată;
   - `--sha256` se compară; dacă nu se potrivește, rezultatul și bucățile se șterg;
   - apoi urmează redenumirea în destinație și ștergerea dosarului de lucru;
   - SHA-256 se afișează mereu.
7. **Mesaje și cod de ieșire:** progresul și viteza pe rulare. Codurile: 0 = gata, 2 = întrerupt („reia cu aceeași comandă”), 1 = eroare.

## Fișiere
- `user/src/bin/descarca.rs`
- `boot/initrd/ajutor/descarca.txt`
- `tools/descarca-test-server.py`, `tools/before-descarca.sh`, `tools/after-descarca.sh`
- `kernel/src/main.rs` (`test_download`)
- `kernel/Cargo.toml` (`test-descarca`)
- `tests/scenarios.txt`

## Test
Scenariul `descarca`, cu serverul de test pe gazdă (10.0.2.2:18471), verifică:
- **4 bucăți în paralel**, cu redirectare și suma luată de la server: identic;
- **8 bucăți pe un server care taie** prima conexiune a fiecărei bucăți și cere o dată pauză 503: totul trece, cu cel mult 8 conexiuni deodată;
- **oprire intenționată după 1,2 MB**, apoi reluarea: la a doua rulare serverul vede cereri **doar din mijlocul bucăților**; nicio bucată nu e cerută din nou de la început;
- **un server fără Range:** o singură conexiune;
- **o sumă greșită:** totul se șterge;
- **o destinație care există deja:** refuzată.

`after-descarca.sh` verifică pe imaginea de disc sumele fișierelor și că nu a rămas nimic de lucru.

În QEMU: o conexiune merge cu ~760 KiB/s, iar 4 conexiuni cu ~1 200 KiB/s.

## Riscuri
- **Serverele care limitează pe conexiune vs. pe client:** ajutăm doar unde serverul permite. 429/503 sunt ascultate, nu ocolite.
- **Mai multe descărcări deodată, spre același server**, ar putea trece de 8 conexiuni în total. Limita e pe program; o limită comună pe server, peste programe, rămâne pentru mai târziu.
- **Pe un stick FAT32:** fișierele de peste 4 GiB nu încap. Programul spune asta prin eroarea de scriere; se pot folosi `fs::bucati` (P6-146) mai târziu.

## Surse (doar comportament public)
Descărcătoarele pe segmente, `curl --range`, `wget -c`; RFC 9110 §14 (Range, If-Range, Content-Range). Cod scris de noi.
