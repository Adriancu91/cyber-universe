# P6-TUF-73 — aplicațiile păstrează versiunea dinainte; revenire la ea (coada #72 a laboratorului TUF)

## Scop
O actualizare de aplicație care nu merge se poate da înapoi: se păstrează 2 versiuni (cea de acum și cea dinainte).

## Pași
1. `modmgr::upgrade`: versiunea înlocuită nu se mai șterge, ci rămâne `/disk/modules/<nume>.inainte` (fără date: datele
   merg mereu cu versiunea folosită). Doar una se păstrează; o nouă actualizare o înlocuiește.
2. `modmgr::rollback(nume)`: aplicația oprită; datele (`date/`) trec la versiunea dinainte, dosarele se schimbă între
   ele (prin `<nume>.schimb`), deci cea de acum devine „dinainte” — a doua chemare revine. `remove` le șterge pe amândouă.
   `previous(nume)` = versiunea păstrată.
3. Apelul de sistem 21: `10` = înapoi, `11` = versiunea dinainte. `cyber_user::modules::{rollback, previous}`.
4. `magazin inapoi <nume>`, `mod versiuni <nume>`, `mod inapoi <nume>`; pagina de ajutor a magazinului; MANUAL.md.

## Fișiere
`kernel/src/modmgr/mod.rs`, `kernel/src/syscall/{mod.rs,README.md}`, `kernel/src/shell/mod.rs`, `user/src/lib.rs`,
`user/src/bin/magazin.rs`, `kernel/src/main.rs` (testele), `tests/scenarios.txt`, `boot/initrd/ajutor/magazin.txt`.

## Test
- `magazin`: după 1.0 → 1.1, `magazin inapoi salut` → 1.0 cu `date/scor.txt` păstrat, a doua oară → 1.1; `inapoi`
  la o aplicație fără versiune dinainte iese cu 1.
- `drepturi-aplicatii`: 2.0 → 1.0 → 2.0 prin `modmgr::rollback`, datele modulului păstrate, refuzat cât timp merge,
  `nimic` → „nu e instalat”, după ștergere nu rămâne `drepturi.inainte`.
- `modules` trece.

## Riscuri
- Spațiul: o aplicație ocupă de două ori pe disc (cea veche fără date).
- Drepturile aprobate rămân cele de acum; o versiune veche cere de obicei mai puține.
- Întreruperea la mijlocul schimbului (curent): rămâne `<nume>.schimb`; la următorul `inapoi` se șterge, iar
  aplicația instalată e întotdeauna întreagă (redenumirile sunt pe rând, fiecare completă).

## Surse
Ideea: „roll back” din gestionarele de pachete. Cod propriu.
