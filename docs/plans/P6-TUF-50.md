# P6-TUF-50 — Ajutor contextual: F1 în orice aplicație deschide pagina ei din manual (coada #48)

## Scop
Când Adrian nu știe ce face o fereastră, apasă F1 și citește pagina ei din manual (#31), fără să caute.

## Pași
1. Tastatura: F1 devine tasta `Key::F1` (PS/2 cod 0x3B, USB cod 0x3A); spre programe ar ajunge ca U+F704
   (`gfx::KEY_F1`).
2. Serverul grafic păstrează F1 pentru el (programul din față nu-l vede) și notează proprietarul ferestrei din față.
   Firul de intrare, după ce eliberează serverul, pornește `/bin/ajutor pentru <program>` (numele procesului).
3. `ajutor pentru <program>`: fereastra Ajutorului deschisă la pagina programului: subiectul cu același nume,
   altfel pagina al cărei rând `program:` îl pornește (Setările → `setari`); fără pagină, pagina Ajutorului și
   un mesaj „nu există o pagină pentru …”. Doar desktopul deschis → pagina desktopului.
4. Ajutor: F1 scris în `taste.txt` și `ajutor.txt`; titlul paginii Aspect scurtat (ieșea din listă).

## Fișiere
`kernel/src/drivers/keyboard.rs`, `kernel/src/drivers/usb/hid.rs`, `kernel/src/syscall/ui.rs`,
`kernel/src/ui/server.rs`, `kernel/src/ui/mod.rs`, `user/src/gfx.rs`, `user/src/bin/ajutor.rs`,
`kernel/src/main.rs` (`test_f1_help`), `kernel/Cargo.toml` (`test-f1`), `boot/initrd/ajutor/*.txt`,
`tests/scenarios.txt`, `tests/screens/f1.png`.

## Test
Scenariul `f1`: F1 peste editor → pagina editorului (captura), peste Setări → `setari`, doar desktopul → `desktop`;
programul din față rămâne deschis; `ajutor pentru zzz` → pagina Ajutorului. Trec și `ajutor`, `editor`, `setari`,
`desktop`, `terminal`, testele de tastatură (PS/2, USB, românească).

## Riscuri
Consola text (fără desktop) nu are F1. O aplicație fără pagină arată pagina Ajutorului.

## Surse
Idei doar: tasta F1 pentru ajutor din sistemele de birou. Codurile de tastă: tabelele publice de scan-coduri set 1 și
HID Usage Tables (pagina tastaturii).
