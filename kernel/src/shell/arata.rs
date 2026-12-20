//! P6-TUF-43 (coada #41 of the TUF lab): `arata <aplicatie>` — starts one harmless app in a window, waits until it
//! has drawn, takes a picture of the whole screen with `/bin/captura` (P6-TUF-18), closes the app again. The picture
//! stays at `<root>/capturi/panou-<aplicatie>.png`; the live panel's command channel then sends it to the panel on TUF
//! (`POST /os/captura`, see panou.rs), whose tab "Aplicatii" shows it.
//!
//! Only the apps of `APPS` (they only show things: no network writes, no board, no power, no vault), and never while
//! the vault's window is open (P6-359: the picture is of the whole screen; P6-557: nor when it opens meanwhile); the panel's
//! catalog (`tools/panou/catalog.json`, field `arata`) holds the same list (test_panou.py checks).
//! Idea: the "screenshot of a running app" of remote device dashboards; our own code.

use crate::{fs, proc, sched, ui};
use alloc::{format, string::String};
use core::cell::Cell;

/// The apps `arata` may start (the same list as `arata` in tools/panou/catalog.json).
pub const APPS: &[&str] = &[
    "files", "monitor", "settings", "terminal", "memorie", "fire", "modules", "network", "editor", "web", "ajutor",
    "despre", "jurnale", "ceas", "calculator", "notite", "imagini", "harta", "discuri", "arhive", "lansator", "demo", "copii",
];
/// How long the app has to open its window, and how long it may draw before the picture.
const OPEN_MS: u64 = 10_000;
const DRAW_MS: u64 = 1_500;
/// The refusal while the vault's window may be on the screen.
const VAULT_OPEN: &str = "fereastra seifului e deschisa: nicio captura cat se vede seiful";
/// How long `/bin/captura` may take.
const CAPTURE_MS: u64 = 30_000;

/// The folder of the pictures: next to the panel's keys (`/usb`; `/etc` in the QEMU tests).
fn root() -> String {
    let d = super::panou::hub_dir();
    match d.rsplit_once('/') {
        Some(("", _)) | None => String::from("/"),
        Some((r, _)) => String::from(r),
    }
}

/// Where the picture of `app` is kept.
pub fn picture(app: &str) -> String {
    format!("{}/capturi/panou-{}.png", root(), app)
}

/// Waits until `ok()` or `ms` milliseconds passed; whether `ok()` came true.
fn wait_until(ms: u64, ok: &dyn Fn() -> bool) -> bool {
    let mut left = ms;
    while !ok() {
        if left == 0 {
            return false;
        }
        sched::sleep_ms(50);
        left = left.saturating_sub(50);
    }
    true
}

/// Stops a program and takes its exit (so it is not left in the list of finished programs).
fn stop(id: u64) {
    if proc::kill(id) {
        proc::wait(id);
    }
}

/// Whether the vault app (`/bin/seif`) is running: its window may be on the screen.
pub fn vault_on_screen() -> bool {
    proc::list().iter().any(|(_, name)| name == "seif")
}

/// `arata <aplicatie>`: Ok(the line to show) or why not.
pub fn run(app: &str) -> Result<String, String> {
    if !APPS.contains(&app) {
        return Err(format!("{}: nu e pe lista aplicatiilor de aratat ({})", app, APPS.join(", ")));
    }
    if ui::screen_size().is_none() {
        return Err(String::from("nu e niciun ecran grafic (fara ecran nu am ce arata)"));
    }
    // P6-359 (OS check of the merge): the picture is of the whole screen and goes over the home network signed but not
    // encrypted, so none while the vault's window is open (it may show a password or a secret).
    if vault_on_screen() {
        return Err(String::from(VAULT_OPEN));
    }
    let bin = format!("/bin/{}", app);
    if fs::kind(&bin).is_err() {
        return Err(format!("{} nu exista in aceasta versiune", bin));
    }
    let id = proc::spawn_path(&bin, &[app]).map_err(|e| format!("{} nu porneste ({})", bin, e.message()))?;
    if !wait_until(OPEN_MS, &|| ui::has_window(id) || !proc::running(id)) || !proc::running(id) {
        stop(id);
        return Err(format!("{} nu a deschis nicio fereastra in {} s", app, OPEN_MS / 1000));
    }
    // P6-557: the app needs seconds to open and draw; the vault may open its window meanwhile (the desktop starts it).
    if wait_until(DRAW_MS, &vault_on_screen) || vault_on_screen() {
        stop(id);
        return Err(String::from(VAULT_OPEN));
    }
    let path = picture(app);
    let dir = format!("{}/capturi", root());
    if fs::kind(&dir).is_err() {
        let _ = fs::create(&dir, fs::Kind::Dir);
    }
    let _ = fs::remove(&path);
    let shot = proc::spawn_path("/bin/captura", &["captura", "ecran", &path]);
    let vault_seen = Cell::new(false);
    let done = match shot {
        Ok(c) => {
            let ended = wait_until(CAPTURE_MS, &|| {
                vault_seen.set(vault_seen.get() || vault_on_screen());
                !proc::running(c)
            });
            if ended {
                proc::wait(c) == 0
            } else {
                stop(c);
                false
            }
        }
        Err(_) => false,
    };
    stop(id);
    if vault_seen.get() || vault_on_screen() {
        // The picture may hold the vault's window: it must not stay, nor be sent.
        let _ = fs::remove(&path);
        return Err(String::from(VAULT_OPEN));
    }
    let size = fs::read_all(&path).map(|v| v.len()).unwrap_or(0);
    if !done || size == 0 {
        return Err(format!("{}: captura nu a reusit (/bin/captura)", app));
    }
    Ok(format!("arata: {}: captura {} ({} octeti), aplicatia inchisa", app, path, size))
}

/// The shell command.
pub fn command(args: &[&str]) -> String {
    match args {
        [app] => match run(app) {
            Ok(line) => format!("{}\n", line),
            Err(why) => {
                super::LAST_EXIT.store(1, core::sync::atomic::Ordering::Relaxed);
                format!("arata: {}\n", why)
            }
        },
        _ => format!("folosire: arata <aplicatie>   ({})\n", APPS.join(", ")),
    }
}
