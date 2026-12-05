# P6-TUF-49 — Diacriticele românești (ă â î ș ț) în toate aplicațiile, testate (coada #47)

## Scop
Adrian scrie cu diacritice oriunde se scrie text, iar căutările găsesc la fel cu sau fără ele.

## Ce exista deja
Aranjamentul românesc al tastaturii (PS/2 și USB, testat în `test_keyboard_romanian`), literele ă â î ș ț (și
majusculele) în font, editorul, notițele, terminalul, Kronos, ceasul, căutarea în fișiere și jurnalele primeau deja
orice literă; FAT scrie numele lungi în UTF-16.

## Pași
1. `user/src/text.rs`: `typed(c)` (o tastă care e text: nu Enter/Esc/săgeți) și `fold_char(c)` (literă mică fără
   diacritice, ş ţ cu sedilă incluse).
2. Lansatorul, Setările și Ajutorul primeau doar ASCII în căutare: acum primesc orice literă, iar potrivirea se face
   pe textul „împăturit” (setări = setari).
3. Magazinul: căutarea primește litere cu diacritice, catalogul e căutat împăturit.
4. Prima pornire: numele poate avea diacritice (limita rămâne 32 de octeți).
5. Desktopul: o literă cu diacritice tastată pe desktop deschide lansatorul cu ea.
6. Fișiere: redenumirea/dosarul nou nu mai iau tastele săgeți drept caractere.
7. Căutarea în fișiere folosește aceeași funcție `fold_char`.
8. Seiful rămâne cu parole doar ASCII: la deblocare tastatura poate fi pe alt aranjament.

## Fișiere
`user/src/text.rs`, `user/src/bin/{lansator,settings,ajutor,magazin,prima-pornire,desktop,files,cauta}.rs`,
`kernel/src/main.rs` (`test_diacritics`), `kernel/Cargo.toml` (`test-diacritice`), `tests/scenarios.txt`,
`tests/screens/diacritice.png`, `boot/initrd/ajutor/taste.txt`.

## Test
Scenariul `diacritice`: lansatorul găsește Setări din „setări”, Setările găsesc Tema din „temă”, Ajutorul găsește
pagini din „tastatură”; „ș” pe desktop deschide lansatorul; editorul salvează `/disk/însemnări.txt` cu textul
„Știință și țară în ăst an: Ă Â Î Ș Ț”, citit înapoi identic, iar numele lung apare la fel în listă (captura).

## Riscuri
Lățimile calculate pe octeți în câteva locuri (centrare de etichete) pot muta puțin un text cu diacritice.

## Surse
Fără surse externe; aranjamentul tastaturii era deja făcut din datele publice Microsoft (KBDROST).
