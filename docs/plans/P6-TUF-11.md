# P6-TUF-11 — Raport când o aplicație cade (coada #9 a laboratorului TUF, idei #19)

## Scop
Când un program cade, doar el se oprește. Asta era deja așa: o excepție în ring 3 sau o panică Rust.
Până acum însă rămânea doar un rând în jurnal. Acum, pentru fiecare cădere:
- **un raport pe stick** (sau pe disc): `raport/cadere-<program>.txt`, cu programul, cauza, ora, versiunea OS și ultimele 40 de rânduri din jurnalul sistemului.
  „Jurnale” îl arată la rapoarte, iar `trimite` îl duce în hub;
- **un anunț roșu pe bara desktopului:** „<program> a cazut: <cauza> - raport in Jurnale”. Un clic pe anunț îl ascunde până la următoarea cădere;
- **comanda `caderi`** în shell: ultimele 16 căderi de la pornire. E pe lista albă, fiindcă doar citește.

Panica nucleului rămâne cum era: sistemul se oprește, iar jurnalul de panică (P6-98) e scris pe stick.

## Pași
1. Modulul nou `kernel/src/cadere.rs`: `record(cauza)` scrie raportul și ține minte căderea, iar `summary` o expune ca `sysinfo` 6: numărul căderilor, apoi ultima.
   Comanda `caderi` folosește `shell_lines`.
2. Partea de excepții (`idt.rs`): o excepție venită din ring 3 trece prin `syscall::crash_exit`, care pornește întreruperile, scrie raportul și apoi încheie programul cu -1, ca înainte.
   La page fault se notează și adresa; sub `0x1000` cauza spune „pointer nul”.
3. Panica unui program: handlerul din `cyber_user` cheamă apelul nou `crash` (46) cu mesajul. Nucleul scrie raportul și încheie programul cu 101, ca înainte.
4. Desktopul verifică la 5 s, ca la „repornire necesară”. Anunțul de cădere are întâietate față de cel de repornire.
5. Programele de probă: `hello cade` scrie la adresa 8, iar `hello panica` face o panică.

## Fișiere
- `kernel/src/cadere.rs` (nou)
- `arch/x86_64/idt.rs`
- `syscall/mod.rs`
- `shell/mod.rs`
- `shell/auto.rs`
- `main.rs`
- `Cargo.toml`
- `user/src/lib.rs`
- `user/src/bin/desktop.rs`
- `user/src/bin/hello.rs`
- `tests/scenarios.txt`

## Test
Scenariul `cadere`, pe stickul de test (`snapshot=on`): 17 verificări, plus captura `tests/screens/cadere.png`. Verifică:
- `hello cade` iese cu -1 și raportul are cauza (adresa 0x8, pointer nul), ora și jurnalul;
- `hello panica` iese cu 101 și raportul are mesajul panicii;
- `caderi` arată căderile;
- desktopul arată anunțul roșu, iar un clic îl ascunde;
- sistemul merge mai departe.

Trec și `log`, `fire`, `desktop`, `repornire`, `jurnale`, `sysapps`, `boot` și `auto`.

## Riscuri
- **Raportul se scrie pe firul programului căzut,** cu întreruperile pornite. Căderea a venit din ring 3, deci firul nu ține niciun lacăt al nucleului.
- **Codul brut pornit de testele nucleului** („(cod)”, fără fișier de program) nu primește nici raport, nici anunț. Primește doar rândul din jurnal: acele căderi sunt intenționate, iar listele de fișiere ale testelor nu se schimbă.
- **Un program care cade în buclă** rescrie același fișier (`cadere-<program>.txt`). Nu umple stickul.
- **Ieșirea proprie a programului** (ce a scris pe ecran) nu e în raport. Raportul are doar jurnalul nucleului.

## Surse
Doar idei: rapoartele „programul a încetat să funcționeze” ale sistemelor desktop (o fereastră și un raport salvat). Codul e de la zero.
