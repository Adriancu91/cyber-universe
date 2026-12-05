# P6-TUF-07 — „Repornire necesară” după `actualizeaza`

> Coada laboratorului TUF, unealta #5 (`laborator-tuf/COADA-UNELTE.md`, ideea #2 din `idei-ubuntu.md`). Ramura
> `wip/tuf-repornire`, pornită din `wip/tuf-despre` (care conține și `wip/tuf-jurnale`).

## Scop
După `actualizeaza`, pe stick e versiunea nouă, dar merge tot cea veche până la repornire. Până acum asta se vedea doar
în ultimul rând scris de `actualizeaza`. Acum OS-ul ține minte cu ce versiune a pornit și, cât timp pe stick e alta:
- bara desktopului arată, pe galben, „Repornire necesară: pe stick e os-N (merge os-M)”;
- „Despre sistem” are rândurile „versiunea pornită” și „repornire necesară: da”.

## Pași
1. Nucleul, `kernel/src/versiune.rs`: la pornire, după montarea stickului, se citește primul rând din `/usb/VERSIUNE`
   (`versiune: pornit cu …` în jurnal). `restart_needed()` îl compară cu ce e acum pe stick.
2. `sysinfo` tip 5: `versiunea pornită<TAB>versiunea de pe stick` când diferă, altfel nimic;
   `cyber_user::restart_needed(buf)`.
3. Desktopul se uită la 5 secunde și desenează anunțul pe bară (litere mari dacă încap până la ceas, altfel mici).
4. „Despre sistem”: rândurile noi.

## Fișiere
`kernel/src/versiune.rs` (nou), `kernel/src/main.rs` (chemarea la pornire + testul), `kernel/src/syscall/mod.rs` +
`README.md`, `kernel/src/hw/despre.rs`, `user/src/lib.rs`, `user/src/bin/desktop.rs`, `kernel/Cargo.toml`,
`tests/scenarios.txt` (scenariul nou și `desktop` fără număr fix de programe), `tests/screens/repornire.png`,
`user/README.md`.

## Test
Scenariul QEMU `repornire`, cu stickul de test (VERSIUNE = „test usb-pick”):
- la pornire versiunea e ținută minte și nu se cere repornire;
- testul scrie pe stick o VERSIUNE nouă, cum face `actualizeaza` la sfârșit;
- nucleul cere repornirea, cu perechea corectă;
- desktopul scrie `desktop: repornire necesara (…)`, iar „Despre sistem” are cele trei rânduri;
- captura `tests/screens/repornire.png` arată bara galbenă și fereastra.

## Riscuri
- **Fără stick la pornire** nu se ține minte nimic, deci nu se cere niciodată repornire (corect: nu are ce actualiza).
- **Revenirea automată** (P6-50) nu e atinsă: anunțul doar citește.
- **Butonul „Repornește acum”** pe desktop ar avea nevoie de un apel de sistem nou pentru repornire. Nu l-am pus; din
  shell merge `reboot`. Se poate adăuga dacă centrul vrea.

## Surse (clean-room: idei, niciun cod citit sau copiat)
Comportamentul observat al anunțului „Repornire necesară” din Windows Update și Ubuntu (Software Updater); ideea #2 din
`laborator-tuf/idei-ubuntu.md`.
