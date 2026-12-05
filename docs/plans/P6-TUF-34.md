# P6-TUF-34 — Prima pornire (coada #32 a laboratorului TUF, O2)

## Scop
Un stick nou nu mai pornește cu setări ghicite. Un singur ecran cu pași întreabă limba și tastatura, fusul orar, numele și arată rețeaua. Nu se cere și nu se salvează nicio parolă.

## Pași
1. **Programul `prima-pornire`.** O fereastră cu 5 pași:
   1. limba (doar română deocamdată) și tastatura: 1 = română, 2 = engleză;
   2. fusul orar: Stânga / Dreapta, cu ora cum va fi;
   3. numele: doar pentru salut, poate rămâne gol;
   4. rețeaua: ce are cablul acum (`net::info`); „r” verifică din nou. Wi-Fi nu există. Mai spune că tokenurile merg în seif;
   5. gata: rezumatul; „Termină” scrie `tastatura`, `fus_orar` și `nume` în setări, păstrând celelalte rânduri.

   Tastele: Enter = înainte, Backspace = înapoi, Esc = mai târziu (nimic salvat).
2. **Pornirea.** Nucleul pornește desktopul cu `desktop pornire`. Când nu există încă niciun fișier de setări, desktopul deschide `prima-pornire`.
   - Testele care pornesc desktopul fără `pornire` nu văd pașii.
   - Programul se poate porni și din meniu oricând; pleacă de la setările salvate.
3. **Desktopul** arată „Salut, <nume>!” sub logo.

## Fișiere
- `user/src/bin/prima-pornire.rs` (nou);
- `user/src/bin/desktop.rs`;
- `kernel/src/main.rs`: `run_desktop(args)` și `test_first_start`;
- `kernel/Cargo.toml` (`test-prima-pornire`);
- `boot/initrd/ajutor/prima-pornire.txt`;
- `user/src/bin/lansator.rs`;
- `tests/scenarios.txt`.

## Test
Scenariul QEMU `prima-pornire`, fără setări:
- `desktop pornire` arată pașii;
- Esc nu salvează nimic;
- a doua oară: engleză, apoi română, fusul +3, numele „Proba Test”, apoi Termină. Setările au cele trei rânduri;
- cu setări, pașii nu mai apar;
- captura `tests/screens/prima-pornire.png`, la pasul 5.

## Riscuri
- **Tastatura** se aplică de la pornirea următoare, ca în Setări: nucleul o citește la pornire și nu există încă un apel care s-o schimbe din program. Fereastra spune asta.
- **Un stick vechi fără setări** vede pașii o dată, ceea ce e corect: nu are setări.

## Surse
Idei din asistenții de primă pornire ai telefoanelor și sistemelor desktop (câțiva pași, înapoi / înainte). Codul e al nostru.

## Stare
- **5 dec:** gata pe `wip/tuf-prima-pornire`, plecată din `wip/tuf-ajutor`. Testul `prima-pornire` a trecut. Regresiile au trecut: `desktop`, `terminal`, `seif`, `putere`, `drepturi-aplicatii`, `lansator`, `ajutor`.
