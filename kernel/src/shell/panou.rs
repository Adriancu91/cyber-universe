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

/// The hub folder of the stick (`/etc/hub` in the QEMU test).
fn dir() -> &'static str {
    #[cfg(feature = "test-panou")]
    return "/etc/hub";
    #[cfg(not(feature = "test-panou"))]
    return super::hubcmd::dir();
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
    use crate::net::tcp;
    let c = tcp::connect(ip, port, CONNECT_MS).map_err(|e| String::from(e.message()))?;
    let req = format!(
        "POST /os/stare HTTP/1.0\r\nHost: panou\r\nContent-Type: application/json\r\nX-Cyber-Semnatura: {}\r\nContent-Length: {}\r\n\r\n{}",
        signature,
        body.len(),
        body
    );
    let sent = tcp::send(c, req.as_bytes(), IO_MS);
    let mut head = Vec::new();
    if sent.is_ok() {
        while head.len() < 64 && !head.contains(&b'\n') {
            match tcp::recv(c, 256, IO_MS) {
                Ok(d) if !d.is_empty() => head.extend_from_slice(&d),
                _ => break,
            }
        }
    }
    tcp::close(c, 1_000);
    sent.map_err(|e| String::from(e.message()))?;
    // "HTTP/1.x NNN ..."
    let line = String::from_utf8_lossy(&head);
    line.split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| String::from("raspuns HTTP fara cod"))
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
            _ => {
                gone = 0;
                last_lost = None;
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
        "{} trimise, {} refuzate, {} pierdute",
        SENT.load(Ordering::Relaxed),
        REFUSED.load(Ordering::Relaxed),
        LOST.load(Ordering::Relaxed)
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
}
