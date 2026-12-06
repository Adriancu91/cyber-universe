# P6-TUF-54 — Gestionarul de dispozitive (coada #52 a laboratorului TUF)

## Scop
O fereastră „Dispozitive” care arată, doar citind, plăcile PCI, dispozitivele USB și driverele, cu driverul care
folosește fiecare dispozitiv și dacă a pornit. Pentru Adrian: să vadă dintr-o privire ce merge și ce nu pe un calculator.

## Pași
1. Nucleu: `pci::Device::claim(driver)` / `driver()` — driverul notează placa după ce a pornit (ahci, nvme, xhci,
   e1000 / rtl8168, hda); nu când doar încearcă.
2. Nucleu: `hw/dispozitive.rs` — rândurile `pci`, `usb`, `nucleu` (tab între câmpuri), cu numele din `hw/names.rs`;
   starea: pornit / nepornit / fără driver / nu are nevoie / imagine prin firmware / doar identificat (Wi-Fi).
   `usb::driver_of`: tastaturile și mouse-urile pornite, stick-urile, hub-urile. Apelul `sysinfo` tipul 8.
3. Program `dispozitive`: trei file (PCI, USB, Drivere), rândul ales întreg jos, raport în `raport/dispozitive.txt`.
4. Lansator, pagină de ajutor (F1), test QEMU.

## Fișiere
`kernel/src/pci/mod.rs`, `kernel/src/hw/dispozitive.rs`, `kernel/src/drivers/{nic.rs,hda.rs,usb/mod.rs,usb/xhci.rs}`,
`kernel/src/main.rs` (discurile + test), `kernel/src/syscall/mod.rs`, `user/src/lib.rs`, `user/src/bin/dispozitive.rs`,
`user/src/bin/lansator.rs`, `boot/initrd/ajutor/dispozitive.txt`.

## Test
Scenariul `dispozitive` (QEMU cu tastatură și mouse USB și placă HD Audio): ahci, e1000, xhci, hda pornite; puntea
gazdă „nu are nevoie”; placa video prin firmware; 2 dispozitive usb-hid pornite; fereastra (captură), filele USB și
Drivere, raportul salvat cu toate trei.

## Riscuri
- Nimic nu scrie în dispozitive: doar listele deja citite la pornire. Placa NVIDIA nu e atinsă (numai numele).
- Dispozitivele USB conectate după pornire apar doar dacă driverul USB le-a enumerat (tastaturi, mouse-uri).

## Surse
Specificațiile PCI și xHCI (deja folosite de `pci` și `usb`); ideea unui gestionar de dispozitive din sistemele de
birou (listă pe tipuri, cu driverul fiecăruia). Fără cod străin.
