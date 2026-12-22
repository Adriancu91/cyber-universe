//! P6-TUF-40 (coada #38 of the TUF lab): the start-up manager. What starts with the OS, each with on / off kept in the
//! settings file (`pornire_<nume> = "oprit"`; no line = on, as before this existed). The Settings app shows the same
//! list (panel "Pornire", turning one off asks "Sigur?" first); the shell has `servicii`.
//! The safety pieces (the automatic test list, the return to the old version) are shown but never turned off here.
//!
//! Idea: the start-up list of every desktop OS (on / off per item); our own code.

use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};

/// One thing that starts with the OS: its name (the settings key is `pornire_<name>`), what it is, whether it may be
/// turned off.
pub struct Service {
    pub name: &'static str,
    pub label: &'static str,
    pub changeable: bool,
}

/// The same names as `cyber_user::settings::SERVICES` (the Settings app).
pub const SERVICES: [Service; 9] = [
    Service { name: "desktop", label: "desktopul grafic (oprit = consola text)", changeable: true },
    Service { name: "actualizari", label: "verificarea actualizarilor, in fundal", changeable: true },
    Service { name: "consola", label: "consola de la distanta (cand exista remote.porneste)", changeable: true },
    Service { name: "hub", label: "comenzile din hub (cand exista hub/la-pornire)", changeable: true },
    Service { name: "seif", label: "fereastra seifului la pornire", changeable: true },
    Service { name: "copii", label: "copiile de rezerva programate (cand exista cheia copiilor)", changeable: true },
    Service { name: "punte", label: "puntea Claude (cand exista punte.cheie si telecomanda.releu)", changeable: true },
    Service { name: "teste-automate", label: "lista automata de teste (auto/teste.txt)", changeable: false },
    Service { name: "revenire", label: "revenirea la versiunea veche daca cea noua nu porneste", changeable: false },
];

/// The settings files, the stick's first (the same order as the Settings app).
const PATHS: [(&str, &str); 2] = [("/usb/config", "/usb/config/settings.toml"), ("/disk/config", "/disk/config/settings.toml")];

fn read() -> Option<(&'static str, String)> {
    PATHS.iter().find_map(|(_, p)| {
        restore(p);
        fs::read_all(p).ok().map(|t| (*p, String::from_utf8_lossy(&t).into_owned()))
    })
}

/// Both writers (`set` here and `settings::save` in the apps) write `<path>.nou` whole, remove the old file, then
/// rename. A stop between the last two steps leaves only `<path>.nou`, already whole: it is put back in its place
/// instead of the settings looking gone (a `.nou` next to an existing file is an unfinished write and is ignored).
fn restore(path: &str) {
    if fs::kind(path).is_ok() {
        return;
    }
    let new = format!("{}.nou", path);
    if fs::kind(&new) == Ok(Kind::File) && fs::rename(&new, path).is_ok() {
        crate::warn!("servicii: {} pus la loc din {} (scrierea de dinainte se oprise la redenumire)", path, new);
    }
}

fn key(name: &str) -> String {
    format!("pornire_{}", name)
}

/// The value of `key` in settings text (`key = "value"`).
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        let v = v.trim();
        (k.trim() == key && v.len() >= 2 && v.starts_with('"') && v.ends_with('"')).then(|| &v[1..v.len() - 1])
    })
}

/// P6-TUF-74 (coada #73): the profile's name and colour for the live panel, unless the profile says `profil_panou =
/// "nu"` or has no name. Only these two travel (never the picture or anything else of the settings).
pub fn profile_for_panel() -> Option<(String, String)> {
    let (_, t) = read()?;
    if value(&t, "profil_panou") == Some("nu") {
        return None;
    }
    let name: String = value(&t, "nume")?.trim().chars().filter(|c| !c.is_control()).take(32).collect();
    if name.is_empty() {
        return None;
    }
    Some((name, String::from(value(&t, "culoare_profil").unwrap_or("albastru"))))
}

/// Whether `name` starts with the OS (unknown names and the fixed ones: always).
pub fn enabled(name: &str) -> bool {
    let Some(s) = SERVICES.iter().find(|s| s.name == name) else { return true };
    if !s.changeable {
        return true;
    }
    read().is_none_or(|(_, t)| value(&t, &key(name)) != Some("oprit"))
}

/// `text` with `key = "value"` set (the line replaced, or added at the end); every other line kept.
pub fn with(text: &str, key: &str, value: &str) -> String {
    let line = format!("{} = \"{}\"", key, value);
    let mut out = String::new();
    let mut done = false;
    for l in text.lines() {
        if l.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
            if !done {
                out.push_str(&line);
                out.push('\n');
                done = true;
            }
        } else {
            out.push_str(l);
            out.push('\n');
        }
    }
    if !done {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Turns `name` on or off in the settings file; the change counts from the next start.
pub fn set(name: &str, on: bool) -> Result<String, String> {
    let s = SERVICES.iter().find(|s| s.name == name).ok_or_else(|| format!("nu exista serviciul `{}`", name))?;
    if !s.changeable {
        return Err(format!("`{}` tine de siguranta si nu se opreste de aici", name));
    }
    let (old_path, old) = read().unwrap_or(("", String::from("# Setarile Cyber Universe\n")));
    let text = with(&old, &key(name), if on { "pornit" } else { "oprit" });
    let mut last = String::from("niciun loc pentru setari");
    for (dir, path) in PATHS {
        if !old_path.is_empty() && path != old_path {
            continue; // the file that exists is the one changed
        }
        let _ = fs::create(dir, Kind::Dir);
        // P6-TUF-42: the new text goes to `<path>.nou` first; only a whole copy replaces the old file (a full disk
        // never leaves the settings half written or gone).
        let new = format!("{}.nou", path);
        let _ = fs::remove(&new);
        match fs::create(&new, Kind::File).and_then(|_| fs::write(&new, 0, text.as_bytes())) {
            Ok(n) if n == text.len() => {
                let swapped = fs::remove(path).or_else(|e| if e == fs::FsError::NotFound { Ok(()) } else { Err(e) }).and_then(|_| fs::rename(&new, path));
                match swapped {
                    Ok(()) => {
                        let _ = fs::flush(path);
                        return Ok(format!("{}: {} de la urmatoarea pornire ({})", name, if on { "porneste" } else { "oprit" }, path));
                    }
                    Err(e) => last = format!("{:?}", e),
                }
            }
            Ok(_) => {
                let _ = fs::remove(&new);
                last = String::from("scriere incompleta (discul e plin?)");
            }
            Err(e) => {
                let _ = fs::remove(&new);
                last = format!("{:?}", e);
            }
        }
    }
    Err(format!("nu pot salva: {}", last))
}

/// `servicii …` in the shell.
pub fn command(args: &[&str]) -> String {
    match args {
        [] | ["lista"] => {
            let mut out = String::from("ce porneste cu OS-ul (servicii opreste|porneste <nume>; se aplica la urmatoarea pornire):\n");
            for s in &SERVICES {
                let state = if !s.changeable { "mereu" } else if enabled(s.name) { "pornit" } else { "OPRIT" };
                out.push_str(&format!("  {:<15} {:<7} {}\n", s.name, state, s.label));
            }
            out
        }
        [verb @ ("opreste" | "porneste"), name] => match set(name, *verb == "porneste") {
            Ok(t) => format!("servicii: {}\n", t),
            Err(why) => {
                crate::shell::LAST_EXIT.store(1, core::sync::atomic::Ordering::Relaxed);
                format!("servicii: {}\n", why)
            }
        },
        _ => String::from("folosire: servicii | servicii opreste <nume> | servicii porneste <nume>\n"),
    }
}

/// The names, for the tests.
pub fn names() -> Vec<&'static str> {
    SERVICES.iter().map(|s| s.name).collect()
}
