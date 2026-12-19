//! P6-TUF-81 (coada #80 of the TUF lab = U9 "the stick is your computer"): where your data lives, and the guest mode.
//!
//! "Home" (`root`) is the one place the programs keep your files in: the stick (`/usb`) when it can be written, else the
//! computer's own disk (`/disk`, only with `cyber.rw`), else memory (`/acasa`, lost at power-off). The setting
//! `acasa = "stick" | "disc" | "auto"` changes the order (`disc` = the own disk first). The choice is published at boot in
//! `/etc/acasa.txt` for the programs (`user/src/acasa.rs`) and shown by the shell command `acasa`.
//!
//! The guest mode (`cyber.musafir` on the kernel command line, or the shell command `musafir`): from then on nothing is
//! written anywhere but memory (`/`, `/tmp`, `/acasa` work). Every write to a mounted disk is refused at two levels: the
//! file system calls (`fs::write/create/remove/rename` -> "doar citire") and, under them, the disk drivers themselves (NVMe, SATA,
//! USB storage), so no path around the file system writes either. It lasts until the next start; the vault does not
//! open; nothing is sent (hub, reports) and the start-up jobs that write (automatic list, return, history) do not run.
//! Inspiration (ideas only): the "live" mode of Linux distributions and the guest window of web browsers.

use alloc::{format, string::String};
use core::sync::atomic::{AtomicBool, Ordering};

static GUEST: AtomicBool = AtomicBool::new(false);
/// The file the programs read to find "home".
pub const FILE: &str = "/etc/acasa.txt";
/// Home in memory (guest mode, or nowhere to write).
pub const MEMORY: &str = "/acasa";

/// Whether the guest mode is on.
pub fn guest() -> bool {
    GUEST.load(Ordering::SeqCst)
}

/// Turns the guest mode on (until the next start). What was written before is put on the disks first.
pub fn enter_guest(why: &str) {
    if guest() {
        return;
    }
    let _ = crate::fs::flush_all();
    GUEST.store(true, Ordering::SeqCst);
    crate::seif::close();
    crate::info!("musafir: MOD MUSAFIR pornit ({}): nimic nu se mai scrie pe discuri sau pe stick, doar in memorie, pana la repornire", why);
}

/// Whether the kernel command line asks for the guest mode.
pub fn asked_at_boot(cmdline: &str) -> bool {
    cmdline.split_whitespace().any(|w| w == "cyber.musafir")
}

/// The file-system level check: in guest mode only paths that are on no mounted disk (memory) can change.
pub fn check(path: &str) -> Result<(), crate::fs::FsError> {
    if guest() && crate::fs::vfs::on_disk(path) {
        return Err(crate::fs::FsError::ReadOnly);
    }
    Ok(())
}

/// The order asked for in the settings (`acasa = ...`): true = the own disk first.
fn disk_first() -> bool {
    ["/usb/config/settings.toml", "/disk/config/settings.toml"]
        .into_iter()
        .find_map(|p| crate::fs::read_all(p).ok())
        .map(|t| {
            String::from_utf8_lossy(&t)
                .lines()
                .filter_map(|l| l.split_once('='))
                .any(|(k, v)| k.trim() == "acasa" && v.trim().trim_matches('"') == "disc")
        })
        .unwrap_or(false)
}

/// Home and why (one Romanian phrase).
pub fn root() -> (String, String) {
    if guest() {
        return (String::from(MEMORY), String::from("mod musafir: doar in memorie, se pierde la oprire"));
    }
    let usb = crate::fs::vfs::writable("/usb");
    let disk = crate::fs::vfs::writable("/disk");
    let stick = if crate::fs::started_from_own_disk() { "discul de pe care a pornit OS-ul" } else { "stick" };
    let order: [(&str, bool, &str); 2] = if disk_first() {
        [("/disk", disk, "discul calculatorului (acasa = \"disc\")"), ("/usb", usb, stick)]
    } else {
        [("/usb", usb, stick), ("/disk", disk, "discul calculatorului (are cyber.rw)")]
    };
    match order.iter().find(|(_, ok, _)| *ok) {
        Some((at, _, what)) => (String::from(*at), String::from(*what)),
        None => (String::from(MEMORY), String::from("niciun stick sau disc cu scriere: doar in memorie, se pierde la oprire")),
    }
}

/// The text of `/etc/acasa.txt` (and of the `acasa` command).
pub fn text() -> String {
    let (at, why) = root();
    let seif = crate::seif::PLACES.iter().find(|p| crate::fs::kind(p).is_ok()).copied().unwrap_or("-");
    format!("radacina = {}\nmotiv = {}\nmusafir = {}\nseif = {}\n", at, why, if guest() { "da" } else { "nu" }, seif)
}

/// At boot, after the disks and the settings: decides home, makes it if it is in memory, publishes it.
pub fn publish() {
    let (at, why) = root();
    if at == MEMORY {
        for d in ["config", "documente", "poze", "proiecte"] {
            let _ = crate::fs::create_dirs(&format!("{}/{}", MEMORY, d));
        }
    }
    let t = text();
    let _ = crate::fs::remove(FILE);
    let _ = crate::fs::create(FILE, crate::fs::Kind::File);
    let _ = crate::fs::write(FILE, 0, t.as_bytes());
    crate::info!("acasa: datele tale stau pe {} ({})", at, why);
}

/// `acasa` and `musafir` in the shell.
pub fn command(cmd: &str, args: &[&str], out: &mut dyn FnMut(&str)) {
    match (cmd, args) {
        ("acasa", []) => {
            for l in text().lines() {
                out(&format!("acasa: {}\n", l));
            }
        }
        ("musafir", []) => {
            if guest() {
                out("musafir: deja pornit; se opreste doar la repornire\n");
            } else {
                enter_guest("comanda musafir");
                publish();
                out("musafir: pornit; nimic nu se mai salveaza pe discuri sau pe stick pana la repornire\n");
            }
        }
        ("acasa", _) => out("folosire: acasa   (unde stau datele tale)\n"),
        _ => out("folosire: musafir   (nimic nu se mai scrie nicaieri pana la repornire)\n"),
    }
}
