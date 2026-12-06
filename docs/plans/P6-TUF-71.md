# P6-TUF-71 — Manualul cu capturi din QEMU (coada #69 a laboratorului TUF)

## Scop
Ajutorul din OS (P6-TUF-33, coada #31) arată pentru fiecare unealtă și o poză mică a ferestrei ei, făcută din
capturile testelor QEMU; din aceleași pagini iese și manualul complet `docs/MANUAL.md`.

## Pași
1. `tools/fa-capturi-ajutor.py`: pentru fiecare pagină `boot/initrd/ajutor/<pagina>.txt` cu o captură de test
   (`tests/screens/<x>.png`, numele diferite în `OTHER`) scrie `boot/initrd/ajutor/capturi/<pagina>.png`:
   decupată pe fereastra programului (ce nu e fundalul simplu al desktopului; paginile despre tot ecranul nu se decupează),
   micșorată la cel mult 400 × 250, 64 de culori. Rezultat: 48 de pagini, ~345 KiB în initrd; fără poză: git, github
   (unelte de terminal, fără fereastră).
2. `ajutor`: sub textul paginii desenează poza (decodată cu `png.rs` al nostru, micșorată doar dacă nu încape, cu ramă);
   o încarcă o singură dată pe pagină. Heap 512 KiB → 2 MiB.
3. `tools/fa-manual.py`: `docs/MANUAL.md` din pagini (cuprins, „Porneste”, cuvinte de căutare, textul, poza);
   `--verifica` iese cu 1 când manualul e vechi.
4. Testul `ajutor`: fiecare poză are pagina ei, cel puțin 3/4 din pagini au poză; capturile `ajutor` și `f1` arată poza.

## Fișiere
`tools/fa-capturi-ajutor.py`, `tools/fa-manual.py`, `boot/initrd/ajutor/capturi/*.png`, `user/src/bin/ajutor.rs`,
`kernel/src/main.rs` (`test_help`), `tests/scenarios.txt`, `tests/screens/{ajutor,f1}.png`, `docs/MANUAL.md`.

## Test
`tools/test.sh ajutor f1` — trec; `tools/fa-manual.py --verifica` → „manual: la zi”.
Toate programele din /bin pentru utilizator apar în cel puțin o pagină (rămân în afară doar programele de test:
demo, hello, fire, udp, vectori, mod_salut, mod_drepturi, kronos-calcul, fetch).

## Riscuri
- Când se schimbă o captură de test, poza din ajutor rămâne veche până se rulează din nou `fa-capturi-ajutor.py`.
- Initrd-ul crește cu ~345 KiB.

## Surse
Idee: paginile de manual cu imagini ale sistemelor desktop. Cod: al nostru (Pillow e doar unealtă de laborator; OS-ul
decodează cu `png.rs` scris de noi).
