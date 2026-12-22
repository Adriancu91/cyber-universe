//! System settings, kept in `PATHS` (stick first) as `key = "value"` lines (the same small TOML subset as module.toml).
//! Keys: `fus_orar` (hours added to the computer's clock, e.g. "+3"), `tastatura` ("us" or "ro") and `putere` (the power
//! profile, P6-TUF-31: "economic", "echilibrat", "performanta"). C-195: `ceas_placa` = "local" when the computer's clock
//! (RTC) keeps the local time, as Windows leaves it; otherwise (missing or "utc") the clock is UTC.

/// P6-61 (C-84 item 7): the settings live on the stick when it is mounted with writing (they travel with it);
/// the test disk / older place `/disk/config/` is the fallback (read when the stick has none, written when the
/// stick cannot be written).
pub const PATHS: [(&str, &str); 2] = [("/usb/config", "/usb/config/settings.toml"), ("/disk/config", "/disk/config/settings.toml")];
/// Where a new copy is written before it replaces the file (P6-TUF-42).
const NEW_PATHS: [&str; 2] = ["/usb/config/settings.toml.nou", "/disk/config/settings.toml.nou"];

/// Reads the first settings file that exists into `buf`; empty text if there is none.
pub fn read(buf: &mut [u8]) -> &str {
    for (_, path) in PATHS {
        let fd = crate::open(path);
        if fd < 0 {
            continue;
        }
        let n = crate::read(fd, buf).max(0) as usize;
        let mut more = [0u8; 1];
        let cut = n == buf.len() && crate::read(fd, &mut more) > 0;
        CUT.store(cut, core::sync::atomic::Ordering::Relaxed);
        crate::close(fd);
        if cut {
            // Only whole lines (a cut UTF-8 character would make the whole text unreadable).
            let end = buf[..n].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
            return core::str::from_utf8(&buf[..end]).unwrap_or("");
        }
        return core::str::from_utf8(&buf[..n]).unwrap_or("");
    }
    ""
}

/// P6-TUF-42: set by `read` when the file did not fit in the caller's buffer: a text built from it would lose the
/// lines that did not fit, so `save` refuses until a whole read.
static CUT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// `save`'s answer when the last `read` was cut: the settings file is bigger than this program can hold.
pub const E_TOO_BIG: i64 = -28;

/// Writes `text` to the first place that accepts it; returns that path, or the last error.
/// P6-TUF-42: the text goes to `<path>.nou` first and replaces the old file only when it was written whole, so a full
/// disk leaves the old settings as they were.
pub fn save(text: &[u8]) -> Result<&'static str, i64> {
    if CUT.load(core::sync::atomic::Ordering::Relaxed) {
        return Err(E_TOO_BIG);
    }
    let mut last = -3;
    for ((dir, path), new) in PATHS.into_iter().zip(NEW_PATHS) {
        let _ = crate::create(dir, true); // may exist already; fails (and so does the file) when nothing is mounted there
        let _ = crate::remove(new);
        let r = crate::create(new, false);
        let fd = if r < 0 { r } else { crate::open(new) };
        if fd < 0 {
            last = fd;
            continue;
        }
        let n = crate::write(fd as u64, text);
        crate::close(fd);
        if n != text.len() as i64 {
            let _ = crate::remove(new);
            last = if n < 0 { n } else { -10 };
            continue;
        }
        let r = crate::remove(path);
        let r = if r < 0 && r != -3 { r } else { crate::rename(new, path) };
        if r >= 0 {
            return Ok(path);
        }
        last = r;
    }
    Err(last)
}

/// The value of `key` in settings text.
pub fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        let v = v.trim();
        (k.trim() == key && v.len() >= 2 && v.starts_with('"') && v.ends_with('"')).then(|| &v[1..v.len() - 1])
    })
}

/// P6-TUF-25 step 3: the release the daily check announced (`actualizeaza --automat` writes it on the stick, or on the
/// test disk), as (tag, kind, notes); None when nothing waits for Adrian's click.
pub const ANNOUNCED: [&str; 2] = ["/usb/actualizare-disponibila.txt", "/disk/actualizare-disponibila.txt"];

pub fn announced(buf: &mut [u8]) -> Option<(&str, &str, &str)> {
    for path in ANNOUNCED {
        let fd = crate::open(path);
        if fd < 0 {
            continue;
        }
        let n = crate::read(fd, buf).max(0) as usize;
        crate::close(fd);
        let mut lines = core::str::from_utf8(&buf[..n]).ok()?.lines();
        let tag = lines.next().filter(|t| t.starts_with("os-"))?;
        return Some((tag, lines.next().unwrap_or("?"), lines.next().unwrap_or("")));
    }
    None
}

/// P6-TUF-25 step 3: "Sari peste versiunea asta": the announcement goes and the daily check stays quiet about `tag`
/// (`actualizare-sarita.txt` next to it). Returns the announcement's place, or the error.
pub fn skip_announced(tag: &str) -> Result<&'static str, i64> {
    for path in ANNOUNCED {
        if crate::remove(path) < 0 {
            continue;
        }
        let skipped = if path.starts_with("/usb") { "/usb/actualizare-sarita.txt" } else { "/disk/actualizare-sarita.txt" };
        let _ = crate::remove(skipped);
        let r = crate::create(skipped, false);
        let fd = if r < 0 { r } else { crate::open(skipped) };
        if fd < 0 {
            return Err(fd);
        }
        let line = [tag.as_bytes(), b"\n"];
        for part in line {
            crate::write(fd as u64, part);
        }
        crate::close(fd);
        return Ok(skipped);
    }
    Err(-3)
}

/// The time zone in hours (from "+3", "-1", "0"); 0 if not set.
pub fn time_zone(text: &str) -> i32 {
    let Some(v) = value(text, "fus_orar") else { return 0 };
    let (sign, digits) = match v.strip_prefix('-') {
        Some(d) => (-1, d),
        None => (1, v.trim_start_matches('+')),
    };
    digits.parse::<i32>().map(|h| (sign * h).clamp(-12, 14)).unwrap_or(0)
}

/// C-195 point 5: the computer's clock (RTC) keeps the local time (`ceas_placa = "local"`, as Windows leaves it).
pub fn rtc_local(text: &str) -> bool {
    value(text, "ceas_placa") == Some("local")
}

/// C-195: hours to ADD to the computer's clock for the local time shown: the time zone, or 0 when the clock is already
/// local.
pub fn display_zone(text: &str) -> i32 {
    if rtc_local(text) { 0 } else { time_zone(text) }
}

/// C-195: hours to SUBTRACT from the computer's clock for UTC: 0, or the time zone when the clock keeps the local time.
pub fn utc_shift(text: &str) -> i32 {
    if rtc_local(text) { time_zone(text) } else { 0 }
}

/// P6-TUF-31: the power profiles (setting value, name shown, what it is meant to do). Only the choice and its display
/// exist; nothing changes on the machine yet (that needs the centre's thermal guard first).
pub const POWER: [(&str, &str, &str); 3] = [
    ("economic", "Economic", "mai putina caldura si zgomot: un singur nucleu, lucrari grele amanate"),
    ("echilibrat", "Echilibrat", "implicit: cum merge sistemul azi"),
    ("performanta", "Performanta", "tot procesorul la lucru, pentru compilari si calcule lungi"),
];
/// The profile used when none is chosen.
pub const POWER_DEFAULT: usize = 1;

/// The power profile in settings text (index in `POWER`); `POWER_DEFAULT` when not set or unknown.
pub fn power(text: &str) -> usize {
    value(text, "putere").and_then(|v| POWER.iter().position(|p| p.0 == v)).unwrap_or(POWER_DEFAULT)
}

/// Settings text with `key = "value"` set, written into `out`: the key's line replaced, or added at the end; every
/// other line kept. Returns the length, or None when `out` is too small.
/// P6-TUF-40: what starts with the OS (the same names as `kernel/src/servicii.rs`): name, what it is, may be turned
/// off. The settings key is `pornire_<name>`; `"oprit"` = off, anything else (or no line) = on.
pub const SERVICES: [(&str, &str, bool); 9] = [
    ("desktop", "desktopul grafic (oprit = consola text)", true),
    ("actualizari", "verificarea actualizarilor, in fundal", true),
    ("consola", "consola de la distanta (cu remote.porneste)", true),
    ("hub", "comenzile din hub (cu hub/la-pornire)", true),
    ("seif", "fereastra seifului la pornire", true),
    ("copii", "copiile de rezerva programate", true),
    ("punte", "puntea Claude (cu punte.cheie)", true),
    ("teste-automate", "lista automata de teste", false),
    ("revenire", "revenirea la versiunea veche", false),
];

/// Whether service `name` starts with the OS, after the settings text.
pub fn service_on(text: &str, name: &str) -> bool {
    let mut key = [0u8; 40];
    let k = b"pornire_";
    if k.len() + name.len() > key.len() {
        return true;
    }
    key[..k.len()].copy_from_slice(k);
    key[k.len()..k.len() + name.len()].copy_from_slice(name.as_bytes());
    let key = core::str::from_utf8(&key[..k.len() + name.len()]).unwrap_or("");
    !SERVICES.iter().any(|s| s.0 == name && s.2) || value(text, key) != Some("oprit")
}

pub fn with(text: &str, key: &str, value: &str, out: &mut [u8]) -> Option<usize> {
    let mut n = 0;
    let mut put = |s: &str, n: &mut usize| -> Option<()> {
        let end = n.checked_add(s.len()).filter(|&e| e <= out.len())?;
        out[*n..end].copy_from_slice(s.as_bytes());
        *n = end;
        Some(())
    };
    let mut done = false;
    for line in text.lines() {
        if line.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
            if done {
                continue;
            }
            done = true;
            for part in [key, " = \"", value, "\"\n"] {
                put(part, &mut n)?;
            }
        } else {
            put(line, &mut n)?;
            put("\n", &mut n)?;
        }
    }
    if !done {
        for part in [key, " = \"", value, "\"\n"] {
            put(part, &mut n)?;
        }
    }
    Some(n)
}
