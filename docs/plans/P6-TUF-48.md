# P6-TUF-48 — Teme de culoare (întunecat / luminos, fără roz) și mărimea textului (coada #46)

## Scop
Adrian alege din Setări culorile desktopului (întunecat sau luminos) și litere mai mari, fără să umble în fișiere.

## Pași
1. Nucleul: serverul grafic are două seturi de culori pentru rame și fundal (`ui/server.rs`, `set_light`), apelul
   de sistem `SYS_UI_THEME` (52, drept P_UI) le schimbă pe loc și redesenează; la pornire `tema = "luminos"` din
   setări alege tema luminoasă.
2. `user/src/tema.rs`: paletele `DARK` (aspectul de până acum) și `LIGHT`, citirea cheilor `tema` și `text`.
3. Desktopul: toate culorile din paletă; textul mare = litere ×3 pe bară și în meniul Start (butoane și rânduri mai
   mari); recitește alegerea la 2 secunde și se redesenează.
4. Lansatorul: paleta și, la text mare, litere ×3 și rânduri mai înalte.
5. Setări: panoul nou „Aspect” cu „Tema” și „Mărimea textului”; Salvează scrie cheile și cheamă `set_ui_theme`;
   `settings aspect` deschide direct panoul.
6. Ajutor: `aspect.txt`, trimiteri din `setari.txt` și `desktop.txt`.

## Fișiere
`kernel/src/ui/server.rs`, `kernel/src/ui/mod.rs`, `kernel/src/syscall/mod.rs`, `kernel/src/main.rs`
(`apply_settings`, `test_themes`), `kernel/Cargo.toml` (`test-teme`), `user/src/lib.rs`, `user/src/tema.rs`,
`user/src/bin/desktop.rs`, `user/src/bin/lansator.rs`, `user/src/bin/settings.rs`, `boot/initrd/ajutor/*.txt`,
`tests/scenarios.txt`, `tests/screens/teme.png`.

## Test
Scenariul `teme`: Setări > Aspect, „schimbă” pe Temă și pe Mărimea textului, Salvează: ramele trec pe luminos,
`settings.toml` de pe disc are `tema = "luminos"` și `text = "mare"`, desktopul se redesenează luminos cu litere mari;
captura cu meniul Start deschis. Scenariile `desktop`, `lansator`, `setari` și celelalte cu desktop trec neschimbate
(tema întunecată păstrează exact culorile vechi).

## Riscuri
Aplicațiile care își desenează singure fundalul (editor, monitor...) rămân cu culorile lor; doar ramele, desktopul și
lansatorul urmează tema acum. Meniul Start la text mare arată cât încape deasupra barei.

## Surse
Idei doar: comutatorul luminos / întunecat și mărimea textului din setările sistemelor de birou. Culorile alese de noi.
