# P6-TUF-33 — Ajutorul din OS (coada #31 a laboratorului TUF, O2)

## Scop
Adrian află, din OS, ce face fiecare unealtă și cu ce taste, fără să caute în repo. Comanda `ajutor <subiect>` din terminal și o fereastră cu căutare arată pagini scurte în română.

## Pași
1. **Paginile:** câte un fișier text pentru fiecare unealtă, în `boot/initrd/ajutor/<subiect>.txt`. Ajung în `/ajutor` din initrd, deci sunt pe stick odată cu OS-ul.
   - Formatul: `# Titlu`, `cuvinte: …` (cuvinte de căutare), `program: <program> [argument]`, un rând gol, apoi textul.
   - Textul e fără diacritice, ca restul textelor din OS: fontul ferestrelor și terminalul serial.
2. **Programul `ajutor`:**
   - fără nimic: fereastra, cu subiectele în stânga și pagina în dreapta. Scrisul caută în titlu, cuvinte și text, iar fiecare cuvânt trebuie să se potrivească. Sus / Jos aleg; Enter pornește programul paginii; Esc șterge căutarea sau închide;
   - `ajutor lista`;
   - `ajutor <subiect>`, care se poate scrie și pe scurt („fis” = Fișiere);
   - `ajutor cauta <cuvinte>`.
3. **Lansatorul** îl găsește la „help”, „manual”, „cum fac”.

## Fișiere
- `boot/initrd/ajutor/*.txt` (35 de pagini);
- `user/src/bin/ajutor.rs`;
- `user/src/bin/lansator.rs`, pentru rândul din catalog;
- `kernel/src/main.rs` (`test_help`), `kernel/Cargo.toml` (`test-ajutor`), `tests/scenarios.txt`.

## Test
Scenariul QEMU `ajutor` verifică:
- fiecare pagină are titlu și cuvinte, iar programul ei există în `/bin`;
- `ajutor lista`, `ajutor fis`, `ajutor cauta parola`;
- un subiect necunoscut iese cu codul 1;
- fereastra: „seif” scris găsește Seiful, iar Enter pornește `seif`, care scrie starea seifului. Esc de două ori închide fereastra;
- captura `tests/screens/ajutor.png`.

## Riscuri
- **Paginile rămân în urmă când o unealtă se schimbă.** Testul prinde programele care nu mai există. Restul se ține la zi odată cu unealta: cine schimbă tastele unei unelte schimbă și pagina ei.
- **Uneltele de pe alte ramuri** (de exemplu coșul de pe `wip/tuf-cos`) au pagini scrise după ce face unealta pe ramura asta.

## Surse
Idei din paginile `man` / `help` și din ferestrele de ajutor cu căutare ale sistemelor desktop. Textul și codul sunt ale noastre.

## Stare
- **5 dec:** gata pe `wip/tuf-ajutor`. Are 35 de pagini, iar testul QEMU `ajutor` a trecut.
