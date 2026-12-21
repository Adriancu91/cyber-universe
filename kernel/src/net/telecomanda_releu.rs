//! The remote screen through the relay (P6-491, PLAN-OS step 2.3 c): the OS calls out to the relay on the lab laptop
//! (TUF, behind Tailscale Funnel), waits there for Adrian's phone, and then runs the usual session of `telecomanda.rs`
//! over that link. Nothing is open in the workstation's router, and the relay only passes bytes: the screen stays
//! encrypted end to end with `telecomanda.cheie`, which the relay does not have.
//!
//! The address is one line, `<name>[:port]` (443 when missing), in `telecomanda.releu` on the stick or the disk. It is
//! no key, but it is the public address, so it never appears in the log, the status or the reports.
//! P6-567 (the centre's "da", 21 Dec 08:02): `<name>[:port]/<sign>` when the relay has a secret sign: the OS then asks for
//! `/os/<sign>`, so a stranger from the internet cannot hold the one place of the OS. Without a sign: `/os`, as before.
//!
//! Over TLS 1.3 (`tls_link.rs`, the certificate checked):
//! ```text
//! OS -> relay   GET /os HTTP/1.1 + Upgrade: cyber-releu/1          (409 = another OS holds the one place)
//! relay -> OS   101, then lines: ASTEPT (no phone yet), ping (we answer pong), PERECHE (a phone joined)
//! after PERECHE the session's bytes, both ways, until either side closes
//! ```
//! We send `ping` after 60 s of silence; with no word for 20 s more the link is dead. After any end the OS calls again:
//! 5 s after a link that worked, else 5 s, 10 s, 20 s ... at most 5 min. It starts with `telecomanda releu porneste`,
//! or by itself at boot when the address file is there (P6-492, step 2.3 d), and stops with `telecomanda releu opreste`, `telecomanda opreste`, or after 10 wrong keys.

use super::Ipv4;
use super::telecomanda::{self, Pipe};
use super::tls_link::{self, Link};
use crate::sched::{self, Mutex};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};

/// Where the relay's address is looked for, in order.
pub const FILES: &[&str] = &["/usb/telecomanda.releu", "/disk/telecomanda.releu"];
const PORT_DEFAULT: u16 = 443;
/// The relay may ask the OS already there for a sign of life (5 s) before it answers us.
const ANSWER_MS: u64 = 15_000;
#[cfg(not(feature = "qemu-test"))]
pub(super) const SILENCE_MS: u64 = 60_000;
#[cfg(feature = "qemu-test")]
pub(super) const SILENCE_MS: u64 = 4_000;
#[cfg(not(feature = "qemu-test"))]
pub(super) const PONG_MS: u64 = 20_000;
#[cfg(feature = "qemu-test")]
pub(super) const PONG_MS: u64 = 3_000;
const REDIAL_FIRST_S: u64 = 5;
const REDIAL_MAX_S: u64 = 300;
const HEAD_MAX: usize = 4096;
const LINE_MAX: usize = 64;
/// The certificate checks and the session run deeper than a plain kernel thread's 16 KiB.
const STACK: usize = 128 * 1024;

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static TARGET: Mutex<Option<Target>> = Mutex::new(None);
static STATE: Mutex<State> = Mutex::new(State::new());

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Target {
    pub(super) host: String,
    pub(super) port: u16,
    /// Only in the QEMU tests: the address of the test relay (its name is in no DNS).
    pub(super) address: Option<Ipv4>,
    /// What the OS asks the relay for: `/os` or `/os/<sign>`.
    pub(super) path: String,
}

/// What `telecomanda stare` and the proof of step 2.3 count.
struct State {
    started: u64,
    linked_since: Option<u64>,
    /// Time spent linked, before the present link.
    linked_ms: u64,
    links: u32,
    phones: u32,
    last_error: String,
}

impl State {
    const fn new() -> State {
        State { started: 0, linked_since: None, linked_ms: 0, links: 0, phones: 0, last_error: String::new() }
    }
}

pub(super) fn now_ms() -> u64 {
    crate::time::uptime_ms().unwrap_or(0)
}

pub(super) fn span(ms: u64) -> String {
    match ms / 1000 {
        s @ 0..60 => format!("{} s", s),
        s @ 60..3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

/// The first line that is not empty and not a `#` comment: `<name>[:port][/<sign>]`.
fn parse_target(text: &str) -> Result<Target, &'static str> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).ok_or("fisierul e gol")?;
    let mut words = line.split_whitespace();
    let name = words.next().unwrap_or("");
    let address = if cfg!(feature = "qemu-test") { words.next().and_then(super::parse_ip) } else { None };
    if words.next().is_some() {
        return Err("un singur cuvant: <nume>[:port][/<semn>]");
    }
    // Long enough not to be guessed, and nothing in it that a request line could take for something else.
    let (name, path) = match name.split_once('/') {
        Some((n, sign)) if (16..=64).contains(&sign.len()) && sign.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') => (n, format!("/os/{}", sign)),
        Some(_) => return Err("dupa `/` vine semnul releului: 16-64 de litere, cifre, `-` sau `_`; fara https://"),
        None => (name, String::from("/os")),
    };
    let (host, port) = match name.split_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok().filter(|p| *p != 0).ok_or("portul: 1-65535")?),
        None => (name, PORT_DEFAULT),
    };
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if host.len() > 253 || !host.contains('.') || !host.split('.').all(label) {
        return Err("numele: litere, cifre, `-` si puncte, fara https://");
    }
    Ok(Target { host: host.to_ascii_lowercase(), port, address, path })
}

/// The relay's address and the file it came from (also for the Claude bridge, `punte.rs`).
pub(super) fn read_target() -> Result<(Target, &'static str), String> {
    for &path in FILES {
        let Ok(raw) = crate::fs::read_all(path) else { continue };
        let text = core::str::from_utf8(&raw).map_err(|_| "nu e text");
        return match text.and_then(parse_target) {
            Ok(t) => Ok((t, path)),
            Err(why) => Err(format!("{} nu e bun: {} (nu pornesc)", path, why)),
        };
    }
    Err(String::from("lipseste adresa: pune un fisier telecomanda.releu (un rand: <nume>[:port]) pe stick sau pe disc (nu pornesc)"))
}

/// Starts calling the relay. The text says what happened (for the shell), never the address.
pub fn start() -> Result<String, String> {
    if running() {
        return Err(String::from("telecomanda: releu: merge deja (`telecomanda releu stare`)"));
    }
    let (target, from) = read_target().map_err(|why| format!("telecomanda: releu: {}", why))?;
    let (key, key_from) = telecomanda::find_key()?;
    if !telecomanda::has_screen() {
        return Err(String::from("telecomanda: releu: nu am ecran (nu pornesc)"));
    }
    *TARGET.lock() = Some(target);
    *STATE.lock() = State { started: now_ms(), ..State::new() };
    STOP.store(false, Ordering::Release);
    telecomanda::take_key(key, key_from, &RUNNING);
    crate::info!("telecomanda: releu porneste (configurat din {}; cheia din {})", from, key_from);
    sched::spawn_with_stack(service, STACK);
    Ok(format!("telecomanda: releu porneste (configurat din {}); `telecomanda releu stare` arata legatura, `telecomanda releu opreste` o opreste", from))
}

/// P6-492 (PLAN-OS 2.3 d): at boot, after the automatic list: with an address file on the stick or the disk the relay is
/// called with nobody at the keyboard. Without the file: nothing. `true` if it was there.
#[cfg_attr(all(feature = "qemu-test", not(feature = "test-telecomanda-releu")), allow(dead_code))]
pub fn start_at_boot() -> bool {
    let asked = FILES.iter().any(|p| crate::fs::kind(p).is_ok());
    if asked {
        sched::spawn(|| {
            // Without an address yet it starts all the same: the calls go on until the network is there.
            super::wait_ready(30_000);
            match start() {
                Ok(_) => crate::info!("telecomanda: releu: pornit singur (telecomanda.releu)"),
                Err(why) => crate::warn!("{}", why),
            }
        });
    }
    asked
}

/// Asks the link to end (an open session too). `false` if it was not running.
pub fn stop() -> bool {
    if !running() {
        return false;
    }
    STOP.store(true, Ordering::Release);
    true
}

pub fn running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// Whether the relay has us now (waiting for a phone, or in a session).
#[cfg_attr(not(feature = "test-telecomanda-releu"), allow(dead_code))]
pub fn linked() -> bool {
    STATE.lock().linked_since.is_some()
}

/// (links made, phones joined, last error), for the self-test.
#[cfg(feature = "test-telecomanda-releu")]
pub fn counters() -> (u32, u32, String) {
    let s = STATE.lock();
    (s.links, s.phones, s.last_error.clone())
}

pub fn status() -> String {
    if !running() {
        return String::from("telecomanda: releu: oprit (`telecomanda releu porneste`; adresa: telecomanda.releu pe stick sau pe disc)");
    }
    let s = STATE.lock();
    let now = now_ms();
    let (what, present) = match s.linked_since {
        Some(t) => (format!("legat de {}", span(now - t)), now - t),
        None => (String::from("nelegat (sun din nou singur)"), 0),
    };
    format!(
        "telecomanda: releu: {}; telefoane: {}, refaceri: {}, fara releu: {}; ultima eroare: {}",
        what,
        s.phones,
        s.links.saturating_sub(1),
        span((now - s.started).saturating_sub(s.linked_ms + present)),
        if s.last_error.is_empty() { "niciuna" } else { &s.last_error }
    )
}

/// Seconds to wait before the next call after `fails` calls in a row without a link.
pub(super) fn redial_s(fails: u32) -> u64 {
    (REDIAL_FIRST_S << fails.saturating_sub(1).min(10)).min(REDIAL_MAX_S)
}

/// How a link ended.
enum End {
    /// A phone's session ran and ended.
    Session,
    /// The relay had us, then the link fell.
    Fell(String),
    /// The relay never took us.
    Refused(String),
}

fn service() {
    let target = TARGET.lock().clone();
    let mut fails = 0u32;
    let mut last = String::new();
    while let Some(t) = target.as_ref().filter(|_| !STOP.load(Ordering::Acquire)) {
        let end = tls_link::with_tls(&t.host, t.address, t.port, |link| talk(link, &t.host, &t.path)).unwrap_or_else(End::Refused);
        {
            let mut s = STATE.lock();
            if let Some(since) = s.linked_since.take() {
                s.linked_ms += now_ms() - since;
            }
        }
        if STOP.load(Ordering::Acquire) {
            break;
        }
        let (wait, why) = match end {
            End::Session => {
                fails = 0;
                last.clear();
                crate::info!("telecomanda: releu: sesiune incheiata; sun din nou in {} s", REDIAL_FIRST_S);
                (REDIAL_FIRST_S, None)
            }
            End::Fell(why) => {
                fails = 0;
                last.clear();
                (REDIAL_FIRST_S, Some(format!("cazut ({})", why)))
            }
            End::Refused(why) => {
                fails += 1;
                (redial_s(fails), Some(why))
            }
        };
        if let Some(why) = why {
            // The same refusal for hours (the laptop is off): after the first ones, about one line an hour.
            if why != last || fails <= 7 || fails % 12 == 0 {
                crate::warn!("telecomanda: releu: {}; refac in {} s (incercarea {})", why, wait, fails.max(1));
            }
            last.clone_from(&why);
            STATE.lock().last_error = why;
        }
        let until = now_ms() + wait * 1000;
        while now_ms() < until && !STOP.load(Ordering::Acquire) {
            sched::sleep_ms(100);
        }
    }
    *TARGET.lock() = None;
    telecomanda::drop_key(&RUNNING);
    crate::info!("telecomanda: releu: oprit");
}

/// Asks the relay for the place at `path`, as protocol `upgrade`. `Ok` = what came after the answer's head in the same record.
pub(super) fn open(link: &mut Link, host: &str, path: &str, upgrade: &str, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    let ask = format!("GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: {}\r\nConnection: Upgrade\r\n\r\n", path, host, upgrade);
    link.send(ask.as_bytes())?;
    let deadline = now_ms() + ANSWER_MS;
    let mut got: Vec<u8> = Vec::new();
    let head_end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if got.len() > HEAD_MAX {
            return Err(String::from("raspuns prea lung"));
        }
        match next(link, deadline, stop)? {
            Some(d) => got.extend_from_slice(&d),
            None => return Err(String::from("niciun raspuns de la releu")),
        }
    };
    check_answer(&got[..head_end], upgrade)?;
    got.drain(..head_end);
    Ok(got)
}

/// One link, from the request to its end.
fn talk(link: &mut Link, host: &str, path: &str) -> End {
    let deadline = now_ms() + ANSWER_MS;
    let mut got = match open(link, host, path, "cyber-releu/1", &STOP) {
        Ok(rest) => rest,
        Err(why) => return End::Refused(why),
    };

    // The lines, until a phone joins.
    let mut taken_at = None;
    let mut heard = now_ms();
    let mut pinged = None;
    loop {
        while let Some(i) = got.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = got.drain(..=i).collect();
            heard = now_ms();
            pinged = None;
            match line.trim_ascii() {
                b"ping" => {
                    if let Err(e) = link.send(b"pong\n") {
                        return End::Fell(e);
                    }
                }
                word @ (b"ASTEPT" | b"PERECHE") => {
                    let since = *taken_at.get_or_insert_with(|| taken(link));
                    if word == b"PERECHE" {
                        STATE.lock().phones += 1;
                        crate::info!("telecomanda: releu: PERECHE dupa {}; sesiune prin releu", span(now_ms() - since));
                        telecomanda::serve(&mut RelayPipe { link, early: got }, "releu");
                        return End::Session;
                    }
                }
                // `pong`, or a word of a newer relay.
                _ => {}
            }
        }
        if got.len() > LINE_MAX {
            return lost(taken_at, String::from("raspuns neasteptat de la releu"));
        }
        // `ASTEPT` must come at once; after it, our `ping` when the relay is silent.
        let until = match (taken_at, pinged) {
            (None, _) => deadline,
            (_, None) => heard + SILENCE_MS,
            (_, Some(at)) => at + PONG_MS,
        };
        match next(link, until, &STOP) {
            Ok(Some(d)) => got.extend_from_slice(&d),
            Ok(None) if STOP.load(Ordering::Acquire) => return End::Fell(String::from("oprit")),
            Ok(None) if taken_at.is_none() => return End::Refused(String::from("releul nu a spus ASTEPT")),
            Ok(None) if pinged.is_some() => return End::Fell(format!("fara pong {} s", PONG_MS / 1000)),
            Ok(None) => {
                if let Err(e) = link.send(b"ping\n") {
                    return End::Fell(e);
                }
                pinged = Some(now_ms());
            }
            Err(e) => return lost(taken_at, e),
        }
    }
}

fn lost(taken_at: Option<u64>, why: String) -> End {
    if taken_at.is_some() { End::Fell(why) } else { End::Refused(why) }
}

/// The relay gave us its place: counted, logged; returns the time.
fn taken(link: &Link) -> u64 {
    let now = now_ms();
    let mut s = STATE.lock();
    s.links += 1;
    s.linked_since = Some(now);
    let (dns, tcp, tls) = link.times;
    crate::info!("telecomanda: releu: legat (DNS {} ms, TCP {} ms, TLS {} ms, certificat verificat); astept un telefon", dns, tcp, tls);
    now
}

/// The next bytes before `until`; `Ok(None)` = nothing came, or we were asked to stop.
pub(super) fn next(link: &mut Link, until: u64, stop: &AtomicBool) -> Result<Option<Vec<u8>>, String> {
    while now_ms() < until && !stop.load(Ordering::Acquire) {
        match link.poll(200) {
            Ok(Some(d)) if d.is_empty() => return Err(String::from("releul a inchis legatura")),
            Ok(Some(d)) => return Ok(Some(d)),
            Ok(None) => {}
            Err(_) => return Err(String::from("legatura s-a rupt")),
        }
    }
    Ok(None)
}

/// `101` with our protocol, or why not. The header names are compared without case and in any order: Funnel may pass
/// the answer through an HTTP proxy of its own.
fn check_answer(head: &[u8], upgrade: &str) -> Result<(), String> {
    let text = core::str::from_utf8(head).map_err(|_| String::from("raspuns care nu e HTTP"))?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let code = match (first.next(), first.next().map(str::parse::<u16>)) {
        (Some(v), Some(Ok(code))) if v.starts_with("HTTP/1.") => code,
        _ => return Err(String::from("raspuns care nu e HTTP")),
    };
    match code {
        101 => {}
        409 => return Err(String::from("409 (alt OS tine locul)")),
        502..=504 => return Err(format!("{} (releul nu merge pe TUF)", code)),
        _ => return Err(format!("raspuns HTTP {}", code)),
    }
    let ours = lines
        .filter_map(|l| l.split_once(':'))
        .any(|(k, v)| k.trim().eq_ignore_ascii_case("upgrade") && v.trim().eq_ignore_ascii_case(upgrade));
    if ours { Ok(()) } else { Err(format!("101 fara Upgrade: {}", upgrade)) }
}

/// The session's pipe: the TLS link, after `PERECHE`.
struct RelayPipe<'a, 'b> {
    link: &'a mut Link<'b>,
    /// What came in the same record after `PERECHE`.
    early: Vec<u8>,
}

impl Pipe for RelayPipe<'_, '_> {
    fn send(&mut self, data: &[u8], timeout_ms: u64) -> bool {
        self.link.send_within(data, timeout_ms).is_ok()
    }
    fn recv(&mut self, wait_ms: u64) -> Result<Vec<u8>, bool> {
        if !self.early.is_empty() {
            return Ok(core::mem::take(&mut self.early));
        }
        match self.link.poll(wait_ms) {
            Ok(Some(d)) => Ok(d),
            Ok(None) => Err(true),
            Err(_) => Err(false),
        }
    }
    fn stopped(&self) -> bool {
        STOP.load(Ordering::Acquire)
    }
}

/// Self-test without the network: the address line, the relay's answer, the waits between calls.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    let t = parse_target("# releul\n\n  Calc.Exemplu.ts.net:8443 \n").expect("telecomanda: releu: adresa");
    assert!(t.host == "calc.exemplu.ts.net" && t.port == 8443 && t.address.is_none() && t.path == "/os");
    let t = parse_target("a.ts.net/Semn_de-proba-0123").expect("telecomanda: releu: semnul");
    assert!(t.host == "a.ts.net" && t.port == PORT_DEFAULT && t.path == "/os/Semn_de-proba-0123");
    assert_eq!(parse_target("a.ts.net").map(|t| t.port), Ok(PORT_DEFAULT));
    for bad in ["", "# doar atat", "https://a.ts.net", "a.ts.net/os", "a.ts.net/", "a.ts.net/semn-prea-scurt", "a.ts.net/semn-cu/bara-0123456", "a.ts.net/semn-cu?intrebare-01", "a.ts.net:0", "a.ts.net:99999", "fara-punct", "a..net", "a.ts.net 10.0.2.2 x"] {
        assert!(parse_target(bad).is_err(), "telecomanda: releu: adresa gresita primita: {:?}", bad);
    }
    assert!(check_answer(b"HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nUPGRADE: Cyber-Releu/1\r\n\r\n", "cyber-releu/1").is_ok());
    for (bad, why) in [
        (&b"HTTP/1.1 409 Conflict\r\n\r\n"[..], "alt OS"),
        (b"HTTP/1.1 502 Bad Gateway\r\n\r\n", "nu merge"),
        (b"HTTP/1.1 404 Not Found\r\n\r\n", "404"),
        (b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n", "fara Upgrade"),
        (b"SSH-2.0-x\r\n\r\n", "nu e HTTP"),
    ] {
        assert!(check_answer(bad, "cyber-releu/1").is_err_and(|e| e.contains(why)), "telecomanda: releu: raspunsul {:?}", why);
    }
    assert_eq!([1, 2, 3, 6, 7, 100].map(redial_s), [5, 10, 20, 160, 300, 300]);
    crate::info!("test: telecomanda: releu: adresa, raspunsul si pauzele OK");
}
