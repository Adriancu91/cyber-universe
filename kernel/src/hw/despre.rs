//! P6-TUF-06: the facts for the "Despre sistem" (about this computer) window, as `key: value` lines: the OS version,
//! the computer model, processor, memory, screen, graphics and network cards, disks, time since boot, temperature.
//! Reads only (the same sources as `hw`); no serial numbers, no network addresses, so a screenshot can be shared.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Name of a PCI function from our tables, or its numbers.
fn pci_name(d: &crate::pci::Device) -> String {
    match (super::names::pci_vendor(d.vendor), super::names::pci_device(d.vendor, d.device)) {
        (Some(v), Some(n)) => format!("{} {}", v, n),
        (Some(v), None) => format!("{} {:04x}", v, d.device),
        _ => format!("{:04x}:{:04x}", d.vendor, d.device),
    }
}

pub fn lines() -> Vec<String> {
    use crate::mem::{frame, map::PAGE_SIZE};
    let mut out = Vec::new();
    out.push(format!("sistem: Cyber Universe OS {}", env!("CARGO_PKG_VERSION")));
    let stick = crate::fs::read_all("/usb/VERSIUNE")
        .ok()
        .and_then(|v| String::from_utf8_lossy(&v).lines().next().map(|l| String::from(l.trim())))
        .filter(|l| !l.is_empty());
    out.push(format!("versiunea pornita: {}", crate::versiune::running().as_deref().unwrap_or("-")));
    out.push(format!("versiunea de pe stick: {}", stick.as_deref().unwrap_or("-")));
    if let Some((_, now)) = crate::versiune::restart_needed() {
        out.push(format!("repornire necesara: da (pe stick e {}; porneste la repornire)", now));
    }
    out.push(format!("cyber-gpu: {}", crate::drivers::gpu::CYBER_GPU_REV));
    let smbios = super::smbios::lines();
    if let Some(first) = smbios.first() {
        out.push(String::from(first.trim()));
    }
    if let Some(more) = smbios.get(1) {
        out.push(format!("detalii: {}", more.trim()));
    }
    // P6-568: the other processors start when a program needs them (`cpu porneste`); the row has to say it, or it reads as a fault.
    let (all, on) = (crate::acpi::madt::get().cpu_count, crate::sched::running_cpus());
    let rest = if (on as u64) < all as u64 { "; celelalte pornesc la cerere" } else { "" };
    out.push(format!("procesor: {} ({} procesoare, {} pornite{})", crate::shell::cpu_name().trim(), all, on, rest));
    let (used, free) = (frame::used_frames() * PAGE_SIZE, frame::free_frames() * PAGE_SIZE);
    out.push(format!("memorie: {} MiB ({} MiB libere)", (used + free) >> 20, free >> 20));
    match crate::gfx::framebuffer::boot_info() {
        Some((_, _, w, h, _, bpp)) => out.push(format!("ecran: {}x{}, {} biti", w, h, bpp)),
        None => out.push(String::from("ecran: fara imagine de la pornire")),
    }
    let pci = crate::pci::devices();
    let of_class = |class: u8| pci.iter().filter(|d| d.class == class).map(pci_name).collect::<Vec<_>>();
    let video = of_class(0x03);
    out.push(format!("placa video: {}", if video.is_empty() { String::from("-") } else { video.join("; ") }));
    let net = of_class(0x02);
    out.push(format!("retea: {}", if net.is_empty() { String::from("-") } else { net.join("; ") }));
    for (path, what) in [("/disk", "discul calculatorului"), ("/usb", "stickul")] {
        let state = match crate::fs::list(path) {
            Ok(e) => format!("montat ({} intrari)", e.len()),
            Err(_) => String::from("nemontat"),
        };
        out.push(format!("{} {}: {}", what, path, state));
    }
    let s = crate::time::uptime_ms().unwrap_or(0) / 1000;
    out.push(format!("pornit de: {} h {} min {} s", s / 3600, s / 60 % 60, s % 60));
    out.push(super::temp::line());
    out
}
