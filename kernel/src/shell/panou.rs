//! P6-TUF-01 step 3 (C-179 "panou"): the fast channel of the live panel. The OS sends its state, by itself, to the
//! panel's server on the TUF laptop every few seconds; nothing ever connects into the OS.
//!
//!   panou <secunde>   start the sender on a system thread (1..300 s); the shell (or the automatic list) goes on
//!   panou opreste     stop it
//!   panou stare       how many states were sent, refused, lost
//!
//! Each state is one HTTP/1.0 `POST /os/stare` (plain TCP: on the home network or QEMU's user network only) with a
//! JSON body of the form `cyber-panou-1` (docs/plans/P6-TUF-01.md) and the header
//! `X-Cyber-Semnatura: <HMAC-SHA-256 hex>` over `cyber-panou-1\n<body>`, with the key `<hub>/panou.cheie` (at least 32
//! bytes, kernel-only like `live.cheie`, but a different key: the panel only reads, it never gives commands).
//! The address is in `<hub>/panou.conf` (`adresa = A.B.C.D:PORT`), never in code. The server answers 200 (taken),
//! 403 (bad signature), 409 (old number) or 410 (the panel does not want states any more: three in a row stop the
//! sender). A state that does not leave is not repeated: the next one comes `<secunde>` later.
//! Reads only: nothing on the stick is written, the video card is never touched.
//!
//! P6-TUF-03 (SARCINA-03, plan approved by the centre 5 Dec 12:38): the panel's buttons. With a second key
//! `<hub>/panou-comenzi.cheie` on the stick (none = no commands, as before), after every state taken the sender asks
//! `POST /os/comenzi` ("I wait for nr N", signed with `panou.cheie`) and may get one command in the live channel's
//! form `cyber-live-1` (session `panou`), signed with `panou-comenzi.cheie`. It goes through the same gate as the live
//! channel (`live::Gate`, its own journal `<hub>/panou-jurnal.txt`: the number written BEFORE it runs, never twice),
//! then through the kernel's own levels, whatever the panel says: green = the automatic list's allow-list, yellow =
//! the short `yellow` list, anything else (red: the board, the tests, restarts) refused. While the board may be busy
//! (`busy`: `laborator-ocupat.txt` not LIBER, `auto/teste.txt`, a version on trial, a long job) no command runs, not
//! even a green one. The answer (`r-N`, the exact echo, the output) goes back with `POST /os/raspuns`.
//!
//! Idea: status beacons of hardware test farms (the machine reports, the dashboard listens); our own code.

use super::auto;
use crate::fs;
use alloc::{format, string::{String, ToString}, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use cyber_crypto::sha2::Sha256;
use cyber_json::Value;

/// The version tag of the body and of the signed text.
pub const FORM: &str = "cyber-panou-1";
pub const KEY_FILE: &str = "panou.cheie";
pub const CONF_FILE: &str = "panou.conf";
/// Shortest key accepted (bytes).
pub const MIN_KEY: usize = 32;
/// Interval limits (seconds).
pub const MIN_SECS: u64 = 1;
pub const MAX_SECS: u64 = 300;
/// Log lines in a state, and their longest length (characters).
const LOG_LINES: usize = 20;
const LOG_COLS: usize = 200;
/// Largest body sent (bytes): the log lines are dropped first when it would be bigger.
pub const MAX_BODY: usize = 16 * 1024;
/// So many 410 answers in a row stop the sender.
const GONE_STOP: u32 = 3;
const CONNECT_MS: u64 = 3_000;
const IO_MS: u64 = 5_000;

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static INTERVAL_MS: AtomicU64 = AtomicU64::new(5_000);
static NEXT_NR: AtomicU32 = AtomicU32::new(1);
static SENT: AtomicU32 = AtomicU32::new(0);
static REFUSED: AtomicU32 = AtomicU32::new(0);
static LOST: AtomicU32 = AtomicU32::new(0);

/// P6-TUF-03: the panel's command key (not `live.cheie`, not `panou.cheie`), its journal and the session name.
pub const COMMAND_KEY_FILE: &str = "panou-comenzi.cheie";
pub const COMMAND_JOURNAL: &str = "panou-jurnal.txt";
pub const SESSION: &str = "panou";
/// The largest output sent back (the end is kept) and the largest command answer read.
const ANSWER_OUT: usize = 16 * 1024;
const MAX_REPLY: usize = 64 * 1024;
/// P6-TUF-43: the largest picture sent (the panel takes up to the same).
pub const MAX_PICTURE: usize = 4 * 1024 * 1024;
static COMMANDS_RUN: AtomicU32 = AtomicU32::new(0);
static COMMANDS_REFUSED: AtomicU32 = AtomicU32::new(0);

/// The hub folder of the stick (`/etc/hub` in the QEMU test).
fn dir() -> &'static str {
    #[cfg(any(feature = "test-panou", feature = "test-aplicatii", feature = "test-sanatate"))]
    return "/etc/hub";
    #[cfg(not(any(feature = "test-panou", feature = "test-aplicatii", feature = "test-sanatate")))]
    return super::hubcmd::dir();
}

/// The folder of the panel's keys (`arata` keeps its pictures next to it, P6-TUF-43).
pub fn hub_dir() -> &'static str {
    dir()
}

/// `adresa = A.B.C.D:PORT` (comments with `#`, other names ignored) -> the address.
pub fn parse_conf(text: &str) -> Result<(crate::net::Ipv4, u16), String> {
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((name, value)) = line.split_once('=') else { continue };
        if name.trim() != "adresa" {
            continue;
        }
        let value = value.trim();
        let (ip, port) = value.rsplit_once(':').ok_or_else(|| format!("adresa fara port: `{}` (forma A.B.C.D:PORT)", value))?;
        let parts: Vec<&str> = ip.split('.').collect();
        let mut out = [0u8; 4];
        if parts.len() != 4 {
            return Err(format!("adresa IPv4 gresita: `{}`", ip));
        }
        for (o, p) in out.iter_mut().zip(&parts) {
            *o = p.parse::<u8>().map_err(|_| format!("adresa IPv4 gresita: `{}`", ip))?;
        }
        let port = port.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(|| format!("port gresit: `{}`", port))?;
        return Ok((out, port));
    }
    Err(String::from("lipseste randul `adresa = A.B.C.D:PORT`"))
}

/// The signature of a body: HMAC-SHA-256 over `cyber-panou-1\n<body>`, 64 lowercase hex digits.
pub fn sign(key: &[u8], body: &str) -> String {
    let mut text = String::with_capacity(FORM.len() + 1 + body.len());
    text.push_str(FORM);
    text.push('\n');
    text.push_str(body);
    let mut tag = [0u8; 32];
    cyber_crypto::hmac::hmac::<Sha256>(key, text.as_bytes(), &mut tag);
    tag.iter().map(|b| format!("{:02x}", b)).collect()
}

/// P6-TUF-43: the signature of a picture of `app`: HMAC-SHA-256 over `cyber-panou-1 captura <app>\n<png>` (the name
/// is signed too, so a picture cannot be passed off as another app's).
pub fn sign_picture(key: &[u8], app: &str, png: &[u8]) -> String {
    let mut text = format!("{} captura {}\n", FORM, app).into_bytes();
    text.extend_from_slice(png);
    let mut tag = [0u8; 32];
    cyber_crypto::hmac::hmac::<Sha256>(key, &text, &mut tag);
    tag.iter().map(|b| format!("{:02x}", b)).collect()
}

/// P6-TUF-43: sends the picture `arata <app>` left to the panel (`POST /os/captura`): the HTTP code or why not.
pub fn send_picture(key: &[u8], ip: crate::net::Ipv4, port: u16, app: &str) -> Result<u16, String> {
    let png = fs::read_all(&super::arata::picture(app)).map_err(|_| String::from("captura lipseste"))?;
    if png.len() > MAX_PICTURE {
        return Err(format!("captura are {} octeti (cel mult {})", png.len(), MAX_PICTURE));
    }
    let extra = format!("X-Cyber-Aplicatie: {}\r\n", app);
    exchange_raw(ip, port, "/os/captura", "image/png", &extra, &png, &sign_picture(key, app, &png), 0).map(|(code, _)| code)
}

fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => String::from(s),
    }
}

fn strings(lines: &[String]) -> Value {
    Value::Array(lines.iter().map(|l| Value::str(&cut(l, LOG_COLS))).collect())
}

/// The body of one state (compact JSON). `log` = the newest lines of the system log.
pub fn body(nr: u32, log: &[String]) -> String {
    use crate::mem::{frame, map::PAGE_SIZE};
    let stick = fs::read_all("/usb/VERSIUNE")
        .map(|v| String::from(String::from_utf8_lossy(&v).lines().next().unwrap_or("").trim()))
        .unwrap_or_else(|_| String::from("-"));
    let temp = crate::hw::temp::read().ok().and_then(|r| r.hottest());
    let mut log: Vec<String> = log[log.len().saturating_sub(LOG_LINES)..].to_vec();
    loop {
        let v = Value::object([
            ("forma", Value::str(FORM)),
            ("nr", Value::int(nr as i64)),
            ("ora", Value::str(&auto::now_text())),
            ("pornit_s", Value::int((crate::time::uptime_ms().unwrap_or(0) / 1000) as i64)),
            ("versiune", Value::str(&format!("cyber-universe {} (cyber-gpu {})", env!("CARGO_PKG_VERSION"), crate::drivers::gpu::CYBER_GPU_REV))),
            ("stick", Value::str(&stick)),
            ("memorie_libera_mib", Value::int((frame::free_frames() * PAGE_SIZE / (1024 * 1024)) as i64)),
            ("temp_c", temp.map(|t| Value::int(t as i64)).unwrap_or(Value::Null)),
            ("temperatura", Value::str(&crate::hw::temp::line())),
            ("teste_placa", Value::int(super::ciclu::board_runs() as i64)),
            ("tablou_placa", strings(&crate::drivers::gpu_tur::dashboard_status())),
            ("sesiune_vie", Value::Bool(super::live::in_session())),
            ("paza", Value::str(&super::live::guard_state())),
            ("jurnal", strings(&log)),
        ]);
        let text = v.to_string();
        if text.len() <= MAX_BODY || log.is_empty() {
            return text;
        }
        log.remove(0);
    }
}

/// One `POST /os/stare`: the HTTP status, or why it did not leave.
pub fn post(ip: crate::net::Ipv4, port: u16, body: &str, signature: &str) -> Result<u16, String> {
    exchange(ip, port, "/os/stare", body, signature, 0).map(|(code, _)| code)
}

/// One signed `POST <path>` (HTTP/1.0: the server closes after the answer): the status and up to `max_body` bytes of
/// the answer's body (0 = only the status line is read).
fn exchange(ip: crate::net::Ipv4, port: u16, path: &str, body: &str, signature: &str, max_body: usize) -> Result<(u16, Vec<u8>), String> {
    exchange_raw(ip, port, path, "application/json", "", body.as_bytes(), signature, max_body)
}

/// The same with any body: its type and extra header lines (each ending in `\r\n`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn exchange_raw(
    ip: crate::net::Ipv4,
    port: u16,
    path: &str,
    ctype: &str,
    extra: &str,
    body: &[u8],
    signature: &str,
    max_body: usize,
) -> Result<(u16, Vec<u8>), String> {
    use crate::net::tcp;
    let c = tcp::connect(ip, port, CONNECT_MS).map_err(|e| String::from(e.message()))?;
    let mut req = format!(
        "POST {} HTTP/1.0\r\nHost: panou\r\nContent-Type: {}\r\n{}X-Cyber-Semnatura: {}\r\nContent-Length: {}\r\n\r\n",
        path,
        ctype,
        extra,
        signature,
        body.len()
    )
    .into_bytes();
    req.extend_from_slice(body);
    // A picture of a few hundred KiB needs longer than a state.
    let sent = tcp::send(c, &req, IO_MS + (body.len() as u64 / 1024) * 20);
    let mut got = Vec::new();
    if sent.is_ok() {
        loop {
            let enough = if max_body == 0 { got.contains(&b'\n') || got.len() >= 64 } else { got.len() >= max_body + 4096 };
            if enough {
                break;
            }
            match tcp::recv(c, 4096, IO_MS) {
                Ok(d) if !d.is_empty() => got.extend_from_slice(&d),
                _ => break,
            }
        }
    }
    tcp::close(c, 1_000);
    sent.map_err(|e| String::from(e.message()))?;
    // "HTTP/1.x NNN ..."
    let end = got.iter().position(|&b| b == b'\n').unwrap_or(got.len());
    let code = String::from_utf8_lossy(&got[..end])
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| String::from("raspuns HTTP fara cod"))?;
    let body = match got.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(i) if max_body > 0 => got[i + 4..].iter().copied().take(max_body).collect(),
        _ => Vec::new(),
    };
    Ok((code, body))
}

/// P6-TUF-03: why the panel's commands must wait now (the same rules as the version swap, plus a long job), if so.
/// `root` = the stick (`/usb`; `/etc` in the QEMU test).
pub fn busy(root: &str) -> Option<String> {
    if let Ok(v) = fs::read_all(&format!("{}/laborator-ocupat.txt", root)) {
        let first = String::from_utf8_lossy(&v).lines().next().unwrap_or("").trim().to_ascii_uppercase();
        if !first.starts_with("LIBER") {
            return Some(String::from("placa e ocupata (laborator-ocupat.txt nu spune LIBER)"));
        }
    }
    if fs::kind(&format!("{}/auto/teste.txt", root)).is_ok() {
        return Some(String::from("lista automata de teste (auto/teste.txt) e pe stick"));
    }
    if fs::kind(&format!("{}/boot/incercare.txt", root)).is_ok() {
        return Some(String::from("o versiune noua e in incercare"));
    }
    super::lucrare::running_job().map(|n| format!("lucrarea {} e in curs", n))
}

/// P6-TUF-03 step 3: the yellow commands of v2 (they change something small; the panel asks "Sigur?" first). Adrian
/// adds others; until then they are refused like the red ones.
pub fn yellow(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    matches!(
        words.as_slice(),
        ["ora"] | ["ora", _] | ["tastatura", "ro" | "us"] | ["ping", _] | ["host", _] | ["lucrare", "opreste" | "reia", _] | ["hub", "opreste"] | ["trimite"]
    )
}

/// P6-TUF-03: the kernel's own level of a panel command: Ok("verde" / "galben") or why it is refused.
pub fn level(text: &str) -> Result<&'static str, String> {
    if super::live::writes_to_board(text) {
        return Err(String::from("rosu: scrie in placa video; blocat in v2"));
    }
    if text.split_whitespace().next() == Some("live") {
        return Err(String::from("rosu: sesiunea vie ramane a centrului"));
    }
    match auto::allowed(text) {
        Ok(()) => Ok("verde"),
        Err(_) if yellow(text) => Ok("galben"),
        Err(why) => Err(format!("blocat in v2 (rosu sau galben neaprobat inca): {}", why)),
    }
}

/// The command key, if the stick has one (none = the sender only sends states, as before P6-TUF-03).
fn command_key() -> Option<Vec<u8>> {
    fs::read_all(&format!("{}/{}", dir(), COMMAND_KEY_FILE)).ok().filter(|k| k.len() >= MIN_KEY)
}

fn journal_line(line: &str) {
    let path = format!("{}/{}", dir(), COMMAND_JOURNAL);
    let old = fs::read_all(&path).unwrap_or_default();
    if old.is_empty() {
        let _ = fs::create(&path, fs::Kind::File);
    }
    let _ = fs::write(&path, old.len() as u64, format!("{}\n", line).as_bytes());
    let _ = fs::flush(dir());
}

/// The end of `s`, at most `max` bytes (on a character boundary).
fn tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        return String::from(s);
    }
    let mut i = s.len() - max;
    while !s.is_char_boundary(i) {
        i += 1;
    }
    format!("…{}", &s[i..])
}

/// P6-TUF-03: one question for a command after a state was taken; runs it (or refuses it) and sends the answer.
/// Returns what happened, for the test (None = nothing waited).
pub fn take_command(key: &[u8], command_key: &[u8], ip: crate::net::Ipv4, port: u16) -> Option<String> {
    use super::live::{Gate, Outcome, Verdict, answer};
    let journal = fs::read_all(&format!("{}/{}", dir(), COMMAND_JOURNAL)).unwrap_or_default();
    let mut gate = Gate::from_journal(SESSION, &String::from_utf8_lossy(&journal));
    let root = dir().rsplit_once('/').map_or("/usb", |(r, _)| r);
    let root = if root.is_empty() { "/" } else { root };
    let occupied = busy(root);
    let mut ask = String::from("{");
    let mut field = |name: &str, v: Value| {
        if ask.len() > 1 {
            ask.push(',');
        }
        cyber_json::write_string(name, &mut ask);
        ask.push(':');
        v.write_to(&mut ask);
    };
    field("forma", Value::str(FORM));
    field("fel", Value::str("astept"));
    field("astept", Value::int(i64::from(gate.next)));
    field("ocupat", occupied.as_deref().map_or(Value::Null, Value::str));
    ask.push('}');
    let (code, raw) = exchange(ip, port, "/os/comenzi", &ask, &sign(key, &ask), MAX_REPLY).ok()?;
    if code != 200 || raw.is_empty() {
        return None;
    }
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (nr, result): (Option<u32>, Result<Outcome, String>) = match gate.check(command_key, false, &raw) {
        Verdict::Refused { nr, why } => (nr, Err(why)),
        Verdict::Run(cmd) => {
            let refused = |why: String| {
                journal_line(&format!("{} refuz {}", cmd.nr, why));
                Err(why)
            };
            gate.take(cmd.nr);
            let r = if let Some(why) = &occupied {
                refused(format!("ocupat: {}; revin dupa", why))
            } else if cmd.kind == "stare" {
                journal_line(&format!("{} stare", cmd.nr));
                Ok(Outcome { output: super::live::system_text(), ..Outcome::default() })
            } else if cmd.kind != "comanda" {
                refused(format!("felul {} nu e pentru panou (doar comanda, stare)", cmd.kind))
            } else {
                match level(&cmd.text) {
                    Err(why) => refused(why),
                    Ok(lvl) => {
                        journal_line(&format!("{} incepe {} {}", cmd.nr, lvl, cmd.text));
                        let start = crate::time::uptime_ms().unwrap_or(0);
                        super::LAST_EXIT.store(0, Ordering::Relaxed);
                        let output = super::live::run_captured(&cmd.text);
                        let ms = crate::time::uptime_ms().unwrap_or(0).saturating_sub(start);
                        let code = super::LAST_EXIT.load(Ordering::Relaxed);
                        journal_line(&format!("{} gata {} {} ms", cmd.nr, code, ms));
                        let mut output = tail(&output, ANSWER_OUT);
                        // P6-TUF-43: the picture goes before the answer, so the panel has it when it shows the answer.
                        if let (["arata", app], 0) = (cmd.text.split_whitespace().collect::<Vec<_>>().as_slice(), code) {
                            let sent = send_picture(key, ip, port, app);
                            journal_line(&format!("{} captura {:?}", cmd.nr, sent));
                            output.push_str(&match sent {
                                Ok(200) => String::from("captura trimisa panoului\n"),
                                Ok(c) => format!("captura refuzata de panou (HTTP {})\n", c),
                                Err(e) => format!("captura netrimisa: {}\n", e),
                            });
                        }
                        Ok(Outcome { code, ms, output, ..Outcome::default() })
                    }
                }
            };
            (Some(cmd.nr), r)
        }
    };
    let what = match &result {
        Ok(o) => {
            COMMANDS_RUN.fetch_add(1, Ordering::Relaxed);
            format!("comanda nr {} rulata (cod {}, {} ms)", nr.unwrap_or(0), o.code, o.ms)
        }
        Err(why) => {
            COMMANDS_REFUSED.fetch_add(1, Ordering::Relaxed);
            format!("comanda nr {:?} REFUZATA: {}", nr, why)
        }
    };
    auto::say(&format!("panou: {}\n", what));
    let reply = answer(SESSION, nr, &raw, result.as_ref().map_err(|e| e.as_str()));
    let _ = exchange(ip, port, "/os/raspuns", &reply, &sign(key, &reply), 0);
    Some(what)
}

/// P6-TUF-47: the key and the address, for `sanatate trimite`.
pub fn target() -> Result<(Vec<u8>, crate::net::Ipv4, u16), String> {
    setup()
}

/// The key and the address from the stick, or why the sender cannot start.
fn setup() -> Result<(Vec<u8>, crate::net::Ipv4, u16), String> {
    let d = dir();
    let key = fs::read_all(&format!("{}/{}", d, KEY_FILE))
        .map_err(|_| format!("cheia {}/{} lipseste (cel putin {} octeti; nu e cheia live.cheie)", d, KEY_FILE, MIN_KEY))?;
    if key.len() < MIN_KEY {
        return Err(format!("cheia {}/{} e prea scurta ({} octeti, cel putin {})", d, KEY_FILE, key.len(), MIN_KEY));
    }
    let conf = fs::read_all(&format!("{}/{}", d, CONF_FILE)).map_err(|_| format!("{}/{} lipseste (randul `adresa = A.B.C.D:PORT`)", d, CONF_FILE))?;
    let (ip, port) = parse_conf(&String::from_utf8_lossy(&conf)).map_err(|e| format!("{}/{}: {}", d, CONF_FILE, e))?;
    Ok((key, ip, port))
}

/// What one round did.
#[derive(Debug, PartialEq, Eq)]
pub enum Round {
    Taken,
    Refused(u16),
    Gone,
    Lost(String),
}

/// One state built, signed and sent; the counters updated.
pub fn round(key: &[u8], ip: crate::net::Ipv4, port: u16) -> Round {
    let nr = NEXT_NR.fetch_add(1, Ordering::Relaxed);
    let text = body(nr, &crate::log::recent());
    let r = match post(ip, port, &text, &sign(key, &text)) {
        Ok(200) => Round::Taken,
        Ok(410) => Round::Gone,
        Ok(code) => Round::Refused(code),
        Err(why) => Round::Lost(why),
    };
    match r {
        Round::Taken => SENT.fetch_add(1, Ordering::Relaxed),
        Round::Refused(_) | Round::Gone => REFUSED.fetch_add(1, Ordering::Relaxed),
        Round::Lost(_) => LOST.fetch_add(1, Ordering::Relaxed),
    };
    r
}

/// The sender's loop (a system thread): until `panou opreste` or three 410 in a row. `max_rounds` only for the test.
fn run(max_rounds: Option<u32>) -> String {
    let (key, ip, port) = match setup() {
        Ok(s) => s,
        Err(why) => {
            RUNNING.store(false, Ordering::Release);
            return format!("panou: {}", why);
        }
    };
    let commands = command_key();
    let mut gone = 0u32;
    let mut rounds = 0u32;
    let mut last_lost: Option<String> = None;
    let end = loop {
        if STOP.load(Ordering::Acquire) {
            break String::from("oprit (panou opreste)");
        }
        match round(&key, ip, port) {
            Round::Gone => {
                gone += 1;
                if gone >= GONE_STOP {
                    break format!("oprit: serverul panoului a raspuns de {} ori 410 (nu mai vrea stari)", GONE_STOP);
                }
            }
            Round::Lost(why) => {
                gone = 0;
                if last_lost.as_deref() != Some(why.as_str()) {
                    auto::say(&format!("panou: o stare nu a plecat: {} (urmatoarea peste {} s)\n", why, INTERVAL_MS.load(Ordering::Relaxed) / 1000));
                }
                last_lost = Some(why);
            }
            r => {
                gone = 0;
                last_lost = None;
                // P6-TUF-47: the first state taken = the panel is there: the boot's health report goes once.
                if r == Round::Taken {
                    super::sanatate::send_once(&key, ip, port);
                }
                // P6-TUF-03: after a state taken, the panel may have a command (only with the command key).
                if let (Round::Taken, Some(ck)) = (&r, &commands) {
                    let _ = take_command(&key, ck, ip, port);
                }
            }
        }
        rounds += 1;
        if max_rounds.is_some_and(|m| rounds >= m) {
            break String::from("oprit dupa numarul de runde al testului");
        }
        let interval = INTERVAL_MS.load(Ordering::Relaxed);
        let mut waited = 0u64;
        while waited < interval && !STOP.load(Ordering::Acquire) {
            let step = (interval - waited).min(200);
            crate::sched::sleep_ms(step);
            waited += step;
        }
    };
    RUNNING.store(false, Ordering::Release);
    format!("panou: {}; {}", end, counts())
}

fn counts() -> String {
    format!(
        "{} trimise, {} refuzate, {} pierdute; comenzi: {} rulate, {} refuzate",
        SENT.load(Ordering::Relaxed),
        REFUSED.load(Ordering::Relaxed),
        LOST.load(Ordering::Relaxed),
        COMMANDS_RUN.load(Ordering::Relaxed),
        COMMANDS_REFUSED.load(Ordering::Relaxed)
    )
}

fn thread() {
    let line = run(None);
    auto::say(&format!("{}\n", line));
}

/// Starts the sender (checks the key and the address first, so a mistake shows at once).
pub fn start(secs: u64) -> Result<String, String> {
    if !(MIN_SECS..=MAX_SECS).contains(&secs) {
        return Err(format!("secundele intre {} si {}", MIN_SECS, MAX_SECS));
    }
    let (_, ip, port) = setup()?;
    if RUNNING.swap(true, Ordering::Acquire) {
        return Err(String::from("trimiterea ruleaza deja (`panou opreste`)"));
    }
    STOP.store(false, Ordering::Release);
    INTERVAL_MS.store(secs * 1000, Ordering::Relaxed);
    crate::sched::spawn_system(thread);
    Ok(format!(
        "panou: trimit starea la fiecare {} s spre {}.{}.{}.{}:{} (forma {}, semnata; `panou opreste`)\n",
        secs, ip[0], ip[1], ip[2], ip[3], port, FORM
    ))
}

/// P6-TUF-03 (B): the OS in QEMU on TUF (the `cyber-os-qemu` service) starts the sender by itself at boot when its stick
/// has `<hub>/panou-la-pornire` (the seconds between two states). No such file on the workstation's stick = nothing.
pub const AT_BOOT_FILE: &str = "panou-la-pornire";

pub fn start_at_boot() {
    let Ok(v) = fs::read_all(&format!("{}/{}", dir(), AT_BOOT_FILE)) else { return };
    let secs = String::from_utf8_lossy(&v).trim().parse::<u64>().unwrap_or(2);
    match start(secs) {
        Ok(t) => crate::info!("{}", t.trim()),
        Err(why) => crate::warn!("panou la pornire: {}", why),
    }
}

/// `panou …` in the shell (and the line `panou <secunde>` of the automatic list).
pub fn command(args: &[&str]) -> String {
    match args {
        ["opreste"] => {
            if RUNNING.load(Ordering::Acquire) {
                STOP.store(true, Ordering::Release);
                String::from("panou: trimiterea se opreste\n")
            } else {
                String::from("panou: nicio trimitere nu ruleaza\n")
            }
        }
        ["stare"] => format!(
            "panou: {}; {}\n",
            if RUNNING.load(Ordering::Acquire) { "trimite" } else { "oprit" },
            counts()
        ),
        [s] if s.parse::<u64>().is_ok() => match start(s.parse().unwrap_or(0)) {
            Ok(t) => t,
            Err(why) => {
                super::LAST_EXIT.store(1, Ordering::Relaxed);
                format!("panou: {}\n", why)
            }
        },
        _ => format!(
            "folosire: panou <secunde> | panou opreste | panou stare   (starea trimisa spre panoul de pe TUF, {}-{} s; {}/{} si {}/{})\n",
            MIN_SECS, MAX_SECS, dir(), KEY_FILE, dir(), CONF_FILE
        ),
    }
}

/// QEMU test (scenario `panou`): the form, the refusals before start, then the real sender against the test server
/// (`tools/before-panou.sh`: the panel in its test mode on 127.0.0.1:18460 = 10.0.2.2:18460 for the guest).
#[cfg(feature = "test-panou")]
pub fn self_test() {
    use crate::info;
    let put = |name: &str, data: &[u8]| {
        let path = format!("{}/{}", dir(), name);
        let _ = fs::remove(&path);
        fs::create(&path, fs::Kind::File).expect("test: fisier");
        fs::write(&path, 0, data).expect("test: fisier");
    };
    let _ = fs::create(dir(), fs::Kind::Dir);

    // The address form.
    assert_eq!(parse_conf("# x\nadresa = 10.0.2.2:18460\n"), Ok(([10, 0, 2, 2], 18460)));
    for bad in ["", "adresa = 10.0.2.2", "adresa = 10.0.2:1", "adresa = 10.0.2.300:1", "adresa = 10.0.2.2:0", "adresa = a.b.c.d:1"] {
        assert!(parse_conf(bad).is_err(), "test: panou.conf `{}` trebuia refuzat", bad);
    }
    // The signature: a fixed vector, checked the same way by tools/panou/panou.py (test_panou.py).
    assert_eq!(
        sign(b"cheie-de-test-panou-cyber-universe-0123456789", "{\"nr\":1}"),
        "3e527d476f3084b6c44013ffec4a2be46761b212aac35cc1b35bf0c936119311",
        "test: semnatura panoului"
    );
    // The body: the form, the fields, the log cut, no more than MAX_BODY.
    let long: Vec<String> = (0..500).map(|i| format!("rand {} {}", i, "x".repeat(300))).collect();
    let b = body(7, &long);
    assert!(b.len() <= MAX_BODY, "test: corpul are {} octeti", b.len());
    let v = cyber_json::parse(&b).expect("test: corpul nu e JSON");
    assert_eq!(v.get("forma").and_then(|x| x.as_str()), Some(FORM));
    assert_eq!(v.get("nr").and_then(|x| x.as_i64()), Some(7));
    let log = v.get("jurnal").and_then(|x| x.as_array()).expect("test: jurnal");
    assert!(!log.is_empty() && log.len() <= LOG_LINES, "test: {} randuri de jurnal", log.len());
    assert!(log.iter().all(|l| l.as_str().is_some_and(|s| s.chars().count() <= LOG_COLS + 1)), "test: rand prea lung");
    for k in ["ora", "pornit_s", "versiune", "memorie_libera_mib", "temp_c", "temperatura", "teste_placa", "sesiune_vie", "paza"] {
        assert!(v.get(k).is_some(), "test: lipseste campul {}", k);
    }
    info!("test: panou: forma cyber-panou-1 (campuri, jurnalul taiat la {} octeti), semnatura, adresa OK", b.len());

    // Refused before starting: no key, short key, no address. Nothing is sent.
    let _ = fs::remove(&format!("{}/{}", dir(), KEY_FILE));
    assert!(command(&["5"]).contains("lipseste"), "test: fara cheie");
    put(KEY_FILE, b"scurta");
    assert!(command(&["5"]).contains("prea scurta"), "test: cheie scurta");
    put(KEY_FILE, b"cheie-de-test-panou-cyber-universe-0123456789");
    let _ = fs::remove(&format!("{}/{}", dir(), CONF_FILE));
    assert!(command(&["5"]).contains(CONF_FILE), "test: fara adresa");
    assert!(command(&["0"]).contains("secundele"), "test: 0 secunde");
    assert!(command(&["opreste"]).contains("nicio"), "test: opreste fara trimitere");
    info!("test: panou: refuzat fara cheie, cu cheie scurta, fara adresa, cu 0 s OK");

    // The real exchange with the test server.
    assert!(crate::net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    put(CONF_FILE, b"# test\nadresa = 10.0.2.2:18460\n");
    let (key, ip, port) = setup().expect("test: setup");
    // A wrong signature is refused (403) and so is an old number (409); neither stops anything.
    let t = body(1000, &[]);
    assert_eq!(post(ip, port, &t, &sign(b"alta-cheie-alta-cheie-alta-cheie-00", &t)), Ok(403), "test: semnatura gresita");
    assert_eq!(post(ip, port, &t, &sign(&key, &t)), Ok(200), "test: starea nr 1000");
    assert_eq!(post(ip, port, &t, &sign(&key, &t)), Ok(409), "test: aceeasi stare din nou");
    info!("test: panou: serverul refuza semnatura gresita (403) si numarul repetat (409) OK");
    // The sender: the server takes 6 states, then answers 410; three of them stop the sender by itself.
    NEXT_NR.store(1001, Ordering::Relaxed);
    SENT.store(0, Ordering::Relaxed);
    REFUSED.store(0, Ordering::Relaxed);
    INTERVAL_MS.store(300, Ordering::Relaxed);
    RUNNING.store(true, Ordering::Release);
    let line = run(Some(30));
    info!("{}", line);
    assert!(line.contains("410"), "test: trimiterea nu s-a oprit la 410: {}", line);
    assert_eq!((SENT.load(Ordering::Relaxed), REFUSED.load(Ordering::Relaxed)), (6, 3), "test: {}", line);
    assert!(!RUNNING.load(Ordering::Acquire));
    info!("test: panou: 6 stari primite de server, oprit singur dupa 3 raspunsuri 410 OK");

    // P6-TUF-03: the buttons. The test server sends, whatever the OS says: a green command, a red one signed right,
    // one signed with the state key, the first one again, a yellow one, one while the board is busy; then nothing.
    put(COMMAND_KEY_FILE, b"cheie-de-test-comenzi-panou-cyber-universe-987654321");
    let _ = fs::remove(&format!("{}/{}", dir(), COMMAND_JOURNAL));
    let _ = fs::remove("/etc/laborator-ocupat.txt");
    let ck = command_key().expect("test: cheia comenzilor");
    let mut next = || take_command(&key, &ck, ip, port).unwrap_or_default();
    let r = next();
    assert!(r.contains("nr 1 rulata"), "test: comanda verde: {}", r);
    let r = next();
    assert!(r.contains("Some(2) REFUZATA") && r.contains("blocat in v2"), "test: comanda rosie: {}", r);
    let r = next();
    assert!(r.contains("REFUZATA: semnatura gresita"), "test: semnata cu cheia starii: {}", r);
    let r = next();
    assert!(r.contains("REFUZATA: comanda repetata"), "test: comanda repetata: {}", r);
    let r = next();
    assert!(r.contains("nr 3 rulata"), "test: comanda galbena: {}", r);
    let _ = fs::create("/etc/laborator-ocupat.txt", fs::Kind::File);
    fs::write("/etc/laborator-ocupat.txt", 0, b"OCUPAT: test os-999\n").expect("test: laborator-ocupat");
    let r = next();
    assert!(r.contains("Some(4) REFUZATA: ocupat: placa e ocupata"), "test: ocupat: {}", r);
    let _ = fs::remove("/etc/laborator-ocupat.txt");
    assert!(take_command(&key, &ck, ip, port).is_none(), "test: dupa lista, nicio comanda");
    let j = String::from_utf8_lossy(&fs::read_all(&format!("{}/{}", dir(), COMMAND_JOURNAL)).unwrap_or_default()).into_owned();
    assert!(j.contains("1 incepe verde uptime") && j.contains("1 gata 0") && j.contains("2 refuz") && j.contains("3 incepe galben tastatura us") && j.contains("4 refuz ocupat"), "test: jurnalul: {}", j);
    assert!(yellow("ping cyber.local") && !yellow("run demo") && level("gpu i6 --scrie").is_err() && level("live 5").is_err() && level("help") == Ok("verde"));
    // The OS check of the merge: the command key and its journal are kernel-only secrets (no `cat`, no program).
    for name in [COMMAND_KEY_FILE, COMMAND_JOURNAL] {
        let c = crate::proc::rights::canonical(&format!("{}/{}", dir(), name)).expect("test: cale");
        assert!(crate::proc::rights::is_kernel_only(&c), "test: {} trebuie sa fie doar a nucleului", name);
    }
    info!("test: panou: cheia comenzilor si jurnalul lor sunt doar ale nucleului OK");
    info!("test: panou: butoanele: verde rulat, rosu/cheie gresita/repetata/ocupat refuzate de nucleu, galben rulat, jurnal OK");
}

/// P6-TUF-43: the QEMU scenario `aplicatii` against `panou.py --test-aplicatii` (10.0.2.2:18462): `arata settings` runs,
/// its picture reaches the panel before the answer; `arata putere` (not on the list) is refused by the kernel.
#[cfg(feature = "test-aplicatii")]
pub fn self_test_apps() {
    use crate::info;
    let put = |name: &str, data: &[u8]| {
        let path = format!("{}/{}", dir(), name);
        let _ = fs::remove(&path);
        fs::create(&path, fs::Kind::File).expect("test: fisier");
        fs::write(&path, 0, data).expect("test: fisier");
    };
    let _ = fs::create(dir(), fs::Kind::Dir);
    assert!(super::arata::command(&["putere"]).contains("nu e pe lista"), "test aplicatii: putere");
    assert!(super::arata::command(&[]).contains("folosire"), "test aplicatii: fara nume");
    // P6-359: no picture while the vault's window is open (the picture is of the whole screen).
    // P6-557: a real closed vault (test password), so that its window stays open: `seif` alone only prints the state and
    // ends, and whether it was still running when `arata` looked was a matter of luck (CI 781).
    let seif = |args: &[&str]| crate::proc::wait(crate::proc::spawn_path("/bin/seif", args).expect("test aplicatii: /bin/seif"));
    let password = "/disk/parola-aplicatii.txt";
    let _ = fs::remove(password);
    fs::create(password, fs::Kind::File).expect("test aplicatii: parola");
    fs::write(password, 0, b"parola-de-test-aplicatii\n").expect("test aplicatii: parola");
    assert!(seif(&["seif", "creeaza", "--test", "--parola-din", password]) == 0 && seif(&["seif", "inchide"]) == 0, "test aplicatii: seiful de test");
    let close_vault = || {
        for (id, _) in crate::proc::list().into_iter().filter(|(_, n)| n == "seif") {
            if crate::proc::kill(id) {
                crate::proc::wait(id);
            }
        }
        assert!(!super::arata::vault_on_screen(), "test aplicatii: seiful a ramas deschis");
    };
    let refused = |what: &str| {
        let r = super::arata::command(&["ceas"]);
        assert!(r.contains("seifului e deschisa"), "test aplicatii: {}: {}", what, r);
        assert!(fs::kind(&super::arata::picture("ceas")).is_err(), "test aplicatii: {}: captura a ramas", what);
        assert!(!crate::proc::list().iter().any(|(_, n)| n == "ceas"), "test aplicatii: {}: Ceas a ramas deschis", what);
    };
    let vault = crate::proc::spawn_path("/bin/seif", &["seif", "fereastra"]).expect("test aplicatii: /bin/seif");
    let mut left = 500;
    while !crate::ui::has_window(vault) && left > 0 {
        crate::sched::sleep_ms(20);
        left -= 1;
    }
    assert!(crate::ui::has_window(vault), "test aplicatii: fereastra seifului nu s-a deschis");
    refused("captura cu seiful deschis");
    close_vault();
    // The vault opens after the check at the start, while the app draws: still no picture.
    crate::sched::spawn(|| {
        for _ in 0..1000 {
            if crate::proc::list().iter().any(|(id, n)| n == "ceas" && crate::ui::has_window(*id)) {
                let _ = crate::proc::spawn_path("/bin/seif", &["seif", "fereastra"]);
                return;
            }
            crate::sched::sleep_ms(10);
        }
    });
    refused("seiful deschis cat deseneaza aplicatia");
    close_vault();
    for f in [password, "/disk/seif.cus"] {
        let _ = fs::remove(f);
    }
    info!("test: aplicatii: nicio captura cu seiful deschis, nici daca se deschide intre timp OK");
    assert!(level("arata settings") == Ok("verde") && level("arata putere").is_err() && level("arata").is_err(), "test aplicatii: nivelurile");
    // A fixed vector, checked the same way by tools/panou/panou.py (picture_signature).
    assert_eq!(sign_picture(b"cheie-de-test-panou-cyber-universe-0123456789", "ceas", b"x"), "185270be58516c18c22b6db2ef3dd8402d37f53a1ab9f7a429f24a54881d4f5e", "test aplicatii: semnatura");
    info!("test: aplicatii: lista, nivelurile, folosirea OK");

    assert!(crate::net::wait_ready(5000), "test: DHCP nu a dat nicio adresa");
    put(KEY_FILE, b"cheie-de-test-panou-cyber-universe-0123456789");
    put(CONF_FILE, b"# test\nadresa = 10.0.2.2:18462\n");
    put(COMMAND_KEY_FILE, b"cheie-de-test-comenzi-panou-cyber-universe-987654321");
    let _ = fs::remove(&format!("{}/{}", dir(), COMMAND_JOURNAL));
    let _ = fs::remove("/etc/laborator-ocupat.txt");
    let (key, ip, port) = setup().expect("test: setup");
    let ck = command_key().expect("test: cheia comenzilor");
    let r = take_command(&key, &ck, ip, port).unwrap_or_default();
    assert!(r.contains("nr 1 rulata (cod 0"), "test aplicatii: arata settings: {}", r);
    let png = fs::read_all(&super::arata::picture("settings")).expect("test aplicatii: captura lipseste");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "test aplicatii: captura nu e PNG");
    assert!(!crate::proc::list().iter().any(|(_, n)| n == "settings"), "test aplicatii: Setari a ramas deschisa");
    let j = String::from_utf8_lossy(&fs::read_all(&format!("{}/{}", dir(), COMMAND_JOURNAL)).unwrap_or_default()).into_owned();
    assert!(j.contains("1 incepe verde arata settings") && j.contains("1 captura Ok(200)"), "test aplicatii: jurnalul: {}", j);
    info!("test: aplicatii: arata settings: captura de {} octeti primita de panou (200), Setari inchisa", png.len());
    let r = take_command(&key, &ck, ip, port).unwrap_or_default();
    assert!(r.contains("Some(2) REFUZATA"), "test aplicatii: arata putere: {}", r);
    assert!(take_command(&key, &ck, ip, port).is_none(), "test aplicatii: dupa lista, nicio comanda");
    info!("test: aplicatii OK");
}

