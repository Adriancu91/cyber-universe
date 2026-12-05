//! P6-TUF-54: the facts behind the "Dispozitive" window (device manager), read only.
//!
//! One tab-separated line per PCI function, USB device and always-present kernel driver:
//! `pci<TAB>bus:dev.fn<TAB>vvvv:dddd<TAB>name<TAB>class<TAB>driver<TAB>state`,
//! `usb<TAB>port<TAB>vvvv:pppp<TAB>vendor<TAB>kind<TAB>speed<TAB>driver<TAB>state`,
//! `nucleu<TAB>driver<TAB>what it does`.
//! The state says whether our driver started the device ("pornit", from `pci::Device::claim`), exists but is not
//! started ("nepornit"), or there is none. Nothing here writes to a device. Inspired by the device managers of desktop
//! systems (a list grouped by kind, with the driver of each); no code from them.

use super::names;
use crate::pci::Device;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Our driver for a PCI function, whether or not it started it. `None` = we have none.
pub fn known_driver(d: &Device) -> Option<&'static str> {
    match (d.class, d.subclass, d.prog_if) {
        (0x01, 0x06, 0x01) => Some("ahci"),
        (0x01, 0x08, 0x02) => Some("nvme"),
        (0x0C, 0x03, 0x30) => Some("xhci"),
        (0x04, 0x03, _) => Some("hda"),
        (0x02, 0x00, _) => crate::drivers::nic::driver_for(d.vendor, d.device),
        _ => None,
    }
}

/// Functions that work without a driver of ours: bridges, the SMBus, system peripherals.
fn needs_none(d: &Device) -> bool {
    matches!(d.class, 0x06 | 0x08 | 0x05 | 0x11) || (d.class, d.subclass) == (0x0C, 0x05)
}

fn pci_state(d: &Device) -> (&'static str, &'static str) {
    if let Some(drv) = d.driver() {
        return (drv, "pornit");
    }
    if let Some(drv) = known_driver(d) {
        return (drv, "nepornit");
    }
    if d.class == 0x03 {
        return ("-", "imagine prin firmware, fara driver propriu");
    }
    if names::is_wifi(d.vendor, d.device, d.class, d.subclass) {
        return ("-", "doar identificat (fara driver Wi-Fi)");
    }
    if needs_none(d) {
        return ("-", "nu are nevoie de driver");
    }
    ("-", "fara driver")
}

fn clean(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\n' { ' ' } else { c }).collect()
}

pub fn lines() -> Vec<String> {
    let mut out = Vec::new();
    for d in crate::pci::devices() {
        let name = match (names::pci_vendor(d.vendor), names::pci_device(d.vendor, d.device)) {
            (Some(v), Some(n)) => format!("{} {}", v, n),
            (Some(v), None) => String::from(v),
            (None, _) => String::from("furnizor necunoscut"),
        };
        let (driver, state) = pci_state(&d);
        out.push(format!(
            "pci\t{}\t{:04x}:{:04x}\t{}\t{}\t{}\t{}",
            d.address(), d.vendor, d.device, clean(&name), clean(names::pci_class(d.class, d.subclass, d.prog_if)), driver, state
        ));
    }
    for d in crate::drivers::usb::devices() {
        let (driver, state) = crate::drivers::usb::driver_of(&d);
        out.push(format!(
            "usb\t{}\t{:04x}:{:04x}\t{}\t{}\t{}\t{}\t{}",
            d.location(), d.vendor, d.product, names::usb_vendor(d.vendor).unwrap_or("furnizor necunoscut"), d.kind(),
            names::usb_speed(d.speed), driver, state
        ));
    }
    for (drv, what) in [
        ("ps2", "tastatura si mouse-ul PS/2 (ale laptopului)"),
        ("rtc", "ceasul cu baterie"),
        ("serial", "portul serial (jurnalul pentru teste)"),
        ("framebuffer", "ecranul primit de la firmware (UEFI GOP)"),
    ] {
        out.push(format!("nucleu\t{}\t{}", drv, what));
    }
    out
}
