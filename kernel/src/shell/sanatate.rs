//! Coada #45 (P6-TUF-47): the OS's health report at boot — disk, stick, memory, network, clock, temperature, what
//! crashed (the reports `raport/cadere-*.txt` left on the stick or disk), the errors of this boot's log and the services
//! turned off — sent once to the live panel on TUF, so a problem shows there without opening anything.
//!
//!   sanatate          the report now (each row: bun / atentie / rau)
//!   sanatate trimite  the report to the panel now (needs `<hub>/panou.cheie` and `<hub>/panou.conf`, as `panou`)
//!
//! At boot the panel's sender (`panou`) sends it before its first state; without a panel it only goes to the log
//! (one line) and to `/etc/sanatate.txt`. The body is JSON of the form `cyber-sanatate-1`, `POST /os/sanatate`, signed
//! like a state but over `cyber-sanatate-1\n<body>` (the same key `panou.cheie`: the panel only reads it).
//! Reads only: nothing is written outside `/etc`, the video card is never touched.
//! Inspiration (ideas only): the boot-time health summaries of servers and the "system health" pages of NAS boxes.

use crate::fs;
use alloc::{format, string::{String, ToString}, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};
use cyber_json::Value;

pub const FORM: &str = "cyber-sanatate-1";
pub const PATH: &str = "/os/sanatate";
pub const LOCAL: &str = "/etc/sanatate.txt";
/// The report was taken by the panel (200) / the boot's one try was made.
static SENT: AtomicBool = AtomicBool::new(false);
static TRIED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Good,
    Warn,
    Bad,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Good => "bun",
            Level::Warn => "atentie",
            Level::Bad => "rau",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub level: Level,
    pub detail: String,
}

fn check(name: &'static str, level: Level, detail: String) -> Check {
    Check { name, level, detail }
}

fn mib(b: u64) -> u64 {
    b >> 20
}

/// The level of a free share: under 5 % bad, under 15 % a warning.
pub fn space_level(total: u64, free: u64) -> Level {
    if total == 0 || free * 100 < total * 5 {
        Level::Bad
    } else if free * 100 < total * 15 {
        Level::Warn
    } else {
        Level::Good
    }
}

fn place(name: &'static str, root: &str, what: &str) -> Check {
    if !matches!(fs::kind(root), Ok(fs::Kind::Dir)) {
        return check(name, Level::Warn, format!("{} nu e montat ({})", what, root));
    }
    let writable = fs::kind(&format!("{}/cyber.rw", root)).is_ok();
    match fs::space(root) {
        Ok(Some((total, free))) => check(
            name,
            space_level(total, free),
            format!("{}: {} MiB liberi din {} MiB ({}%){}", root, mib(free), mib(total), free * 100 / total.max(1), if writable { ", scriere permisa" } else { ", doar citire" }),
        ),
        _ => check(name, Level::Good, format!("{} montat (spatiul nu se poate afla)", root)),
    }
}

/// Programs whose crash report is on the stick or the disk: (place, program, when).
fn crash_reports() -> Vec<(String, String, String)> {
    let mut v = Vec::new();
    for root in ["/usb", "/disk"] {
        for (name, _) in fs::list(&format!("{}/raport", root)).unwrap_or_default() {
            let Some(program) = name.strip_prefix("cadere-").and_then(|n| n.strip_suffix(".txt")) else { continue };
            let text = fs::read_all(&format!("{}/raport/{}", root, name)).unwrap_or_default();
            let when = String::from_utf8_lossy(&text)
                .lines()
                .find_map(|l| l.strip_prefix("cand: ").map(|w| String::from(w.split(" (").next().unwrap_or(w))))
                .unwrap_or_default();
            v.push((String::from(root), String::from(program), when));
        }
    }
    v
}

/// The report now.
pub fn checks() -> Vec<Check> {
    use crate::mem::{frame, map::PAGE_SIZE};
    let mut out = Vec::new();
    out.push(place("disc", "/disk", "discul intern"));
    out.push(place("stick", "/usb", if fs::started_from_own_disk() { "discul de pornire" } else { "stick-ul" }));
    let (used, free) = (frame::used_frames() * PAGE_SIZE, frame::free_frames() * PAGE_SIZE);
    let total = used + free;
    let lvl = if free * 100 < total * 10 { Level::Bad } else if free * 100 < total * 25 { Level::Warn } else { Level::Good };
    out.push(check("memorie", lvl, format!("{} MiB libera din {} MiB ({}%)", mib(free), mib(total), free * 100 / total.max(1))));
    out.push(match crate::net::config() {
        None => check("retea", Level::Warn, String::from("nicio placa de retea cunoscuta")),
        Some(c) if c.ip == [0; 4] => check("retea", Level::Bad, String::from("placa exista, dar DHCP nu a dat nicio adresa")),
        Some(c) => check(
            "retea",
            Level::Good,
            format!("adresa {}.{}.{}.{}, poarta {}.{}.{}.{}", c.ip[0], c.ip[1], c.ip[2], c.ip[3], c.gateway[0], c.gateway[1], c.gateway[2], c.gateway[3]),
        ),
    });
    out.push(match crate::drivers::rtc::now() {
        Some(t) if t.year >= 2024 => check("ceas", Level::Good, format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute)),
        Some(t) => check("ceas", Level::Warn, format!("ceasul arata anul {} (bateria?)", t.year)),
        None => check("ceas", Level::Warn, String::from("fara ceas")),
    });
    out.push(match crate::hw::temp::too_hot() {
        Some(why) => check("temperatura", Level::Bad, why),
        None => check("temperatura", Level::Good, crate::hw::temp::line()),
    });
    let crashes = crash_reports();
    let now = crate::cadere::count();
    out.push(if crashes.is_empty() && now == 0 {
        check("caderi", Level::Good, String::from("niciun program cazut, niciun raport de cadere"))
    } else {
        let list: Vec<String> = crashes.iter().map(|(r, p, w)| if w.is_empty() { format!("{} ({})", p, r) } else { format!("{} ({}, {})", p, r, w) }).collect();
        check(
            "caderi",
            if now > 0 { Level::Bad } else { Level::Warn },
            format!("{} de la pornire; rapoarte: {}", now, if list.is_empty() { String::from("-") } else { list.join(", ") }),
        )
    });
    let log = crate::log::recent();
    // (the report's own warnings at boot do not count)
    let log: Vec<&String> = log.iter().filter(|l| !l.contains("sanatate: ")).collect();
    let errors: Vec<&String> = log.iter().copied().filter(|l| l.contains(" ERR ")).collect();
    let warnings = log.iter().filter(|l| l.contains(" WARN ")).count();
    out.push(match errors.first() {
        Some(first) => check("jurnal", Level::Bad, format!("{} erori, {} avertismente; prima: {}", errors.len(), warnings, first.trim())),
        None if warnings > 0 => check("jurnal", Level::Warn, format!("{} avertismente, nicio eroare", warnings)),
        None => check("jurnal", Level::Good, String::from("nicio eroare, niciun avertisment")),
    });
    let off: Vec<&str> = crate::servicii::names().into_iter().filter(|n| !crate::servicii::enabled(n)).collect();
    out.push(check(
        "servicii",
        Level::Good,
        if off.is_empty() { String::from("toate pornite") } else { format!("oprite din Setari > Pornire: {}", off.join(", ")) },
    ));
    out
}

/// "8 verificari: 6 bune, 1 atentie, 1 rau".
pub fn summary(c: &[Check]) -> String {
    let n = |l: Level| c.iter().filter(|x| x.level == l).count();
    format!("{} verificari: {} bune, {} atentie, {} rele", c.len(), n(Level::Good), n(Level::Warn), n(Level::Bad))
}

pub fn text(c: &[Check]) -> String {
    let mut t = format!("sanatate: {}\n", summary(c));
    for x in c {
        t.push_str(&format!("  {:<8} {:<12} {}\n", x.level.word(), x.name, x.detail));
    }
    t
}

/// The JSON body for the panel.
pub fn body(c: &[Check]) -> String {
    Value::object([
        ("forma", Value::str(FORM)),
        ("ora", Value::str(&super::auto::now_text())),
        ("pornit_s", Value::int((crate::time::uptime_ms().unwrap_or(0) / 1000) as i64)),
        ("versiune", Value::str(&format!("cyber-universe {}", env!("CARGO_PKG_VERSION")))),
        (
            "verificari",
            Value::Array(
                c.iter()
                    .map(|x| {
                        let d: String = x.detail.chars().take(300).collect();
                        Value::object([("nume", Value::str(x.name)), ("nivel", Value::str(x.level.word())), ("detaliu", Value::str(&d))])
                    })
                    .collect(),
            ),
        ),
    ])
    .to_string()
}

pub fn signature(key: &[u8], body: &str) -> String {
    let mut msg = Vec::from(FORM.as_bytes());
    msg.push(b'\n');
    msg.extend_from_slice(body.as_bytes());
    let mut tag = [0u8; 32];
    cyber_crypto::hmac::hmac::<cyber_crypto::sha2::Sha256>(key, &msg, &mut tag);
    tag.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Sends the report now: the panel's answer (`200 ...`) or why not.
pub fn send(key: &[u8], ip: crate::net::Ipv4, port: u16) -> Result<String, String> {
    let c = checks();
    let b = body(&c);
    let (code, _) = super::panou::exchange_raw(ip, port, PATH, "application/json", "", b.as_bytes(), &signature(key, &b), 0)?;
    if code == 200 {
        SENT.store(true, Ordering::Release);
    }
    Ok(format!("{} ({})", code, summary(&c)))
}

/// Once per boot, after the panel sender's first state taken (a panel without the endpoint is not asked again).
pub fn send_once(key: &[u8], ip: crate::net::Ipv4, port: u16) {
    if SENT.load(Ordering::Acquire) || TRIED.swap(true, Ordering::AcqRel) {
        return;
    }
    match send(key, ip, port) {
        Ok(r) => crate::info!("sanatate: raportul de la pornire trimis panoului: {}", r),
        Err(e) => crate::warn!("sanatate: raportul nu a ajuns la panou: {}", e),
    }
}

/// At boot (after the network had its chance): the report to the log and to `/etc/sanatate.txt`.
pub fn at_boot() {
    let c = checks();
    crate::info!("sanatate: {}", summary(&c));
    for x in c.iter().filter(|x| x.level != Level::Good) {
        crate::warn!("sanatate: {} {}: {}", x.level.word(), x.name, x.detail);
    }
    let t = text(&c);
    let _ = fs::remove(LOCAL);
    if fs::create(LOCAL, fs::Kind::File).is_ok() {
        let _ = fs::write(LOCAL, 0, t.as_bytes());
    }
}

/// `sanatate …` in the shell.
pub fn command(args: &[&str]) -> String {
    match args {
        [] => text(&checks()),
        ["trimite"] => match super::panou::target() {
            Ok((key, ip, port)) => match send(&key, ip, port) {
                Ok(r) => format!("sanatate: trimis panoului: {}\n", r),
                Err(e) => format!("sanatate: nu a ajuns la panou: {}\n", e),
            },
            Err(e) => format!("sanatate: {}\n", e),
        },
        _ => String::from("folosire: sanatate | sanatate trimite\n"),
    }
}
