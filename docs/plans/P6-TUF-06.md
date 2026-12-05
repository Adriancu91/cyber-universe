# P6-TUF-06 — „Despre sistem” (`/bin/despre`)

> Coada laboratorului TUF, unealta #4 (`laborator-tuf/COADA-UNELTE.md`, ideea #13 din `idei-ubuntu.md`). Ramura
> `wip/tuf-despre`, pornită din `wip/tuf-jurnale` (amândouă adaugă un tip nou în `sysinfo`; așa se unesc fără conflict).

## Scop
O fereastră care spune exact ce e calculatorul și ce versiune de OS merge: versiunea OS-ului și a stickului, cyber-gpu,
modelul calculatorului și placa de bază (SMBIOS), procesorul (numele exact, câte procesoare are și câte merg), memoria,
ecranul, placa video, placa de rețea, discurile, de cât timp merge, temperatura. Fără numere de serie și fără adrese de
rețea, ca o captură să poată fi trimisă oricui.

## Pași
1. Nucleul: `hw/despre.rs` adună rândurile `cheie: valoare` din aceleași surse ca `hw` (doar citiri); `sysinfo` tip 4 le
   dă programelor; `cyber_user::about(buf)` în bibliotecă.
2. `/bin/despre`: titlul mare „Cyber Universe OS x.y.z”, apoi cheile în stânga, valorile în dreapta (rândurile lungi se
   rup). „Salveaza” (`s`) scrie același text în `raport/despre-sistem.txt` pe stick (sau pe disc, fără stick), de unde
   `trimite` îl duce în hub; „Reia” (`f`) citește din nou.

## Fișiere
`kernel/src/hw/despre.rs` (nou), `kernel/src/hw/mod.rs`, `kernel/src/shell/mod.rs` (`cpu_name` vizibil în nucleu),
`kernel/src/syscall/mod.rs` + `README.md`, `user/src/lib.rs`, `user/src/bin/despre.rs` (nou), testul în
`kernel/src/main.rs` + `kernel/Cargo.toml`, `tests/scenarios.txt`, `tests/screens/despre.png`, `user/README.md`.

## Test
Scenariul QEMU `despre`: fereastra pornește, rândurile apar pe portul serial (sistem, calculator, procesor, memorie,
ecran, placă video, rețea, discuri), `s` salvează în `/disk/raport/despre-sistem.txt`, fișierul are toate cheile și
niciun „serie”; captura `tests/screens/despre.png`.

## Riscuri
- **Numele plăcilor** vin din tabelul nostru mic de nume PCI (`hw/names.rs`); o placă necunoscută apare cu numerele ei.
- **Temperatura** nu se citește în mașini virtuale (spune de ce); pe TUF / workstation se citește.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Comportamentul observat al ferestrelor „Despre” din Windows (Setări → Sistem → Despre) și Ubuntu (Setări → Despre);
ideea #13 din `laborator-tuf/idei-ubuntu.md`. Datele vin din codul nostru existent (`hw`, SMBIOS, PCI, CPUID).
