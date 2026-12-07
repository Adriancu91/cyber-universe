//! The remote screen (task P6-399, command C-189 step 2: "see the screen"): the OS's screen over the home network,
//! view only.
//!
//! `telecomanda porneste [port]` (default 2324) reads the key from `telecomanda.cheie` on the stick or on the disk (never
//! in the repository; its own key, not the remote console's), then listens on the TCP port. The handshake and the
//! records are the remote console's (`remote_crypto.rs`: X25519 + HKDF + ChaCha20-Poly1305) with their own labels
//! (`CYBER-ECRAN 1`), so the two services never share record keys. Wrong key → `GRESIT`; 3 in a row → a pause; 10 in
//! total → the service stops itself (same rules as `remote`).
//!
//! After `AUTH` the server sends messages, each one = 4 bytes of length (little-endian) + the body, cut into records:
//! - `TXT ` + text (the greeting);
//! - a frame (`cyber_ecran`, `CEC2`): only the 64×64 tiles that changed, each raw or as runs of one color; the first
//!   frame of a session has every tile. At most 5 frames a second; a frame is the screen as it is when it is cut, so
//!   while the network is slow the frames in between are simply never made (nothing waits in a queue);
//! - `HSH ` + frame number (u32) + a hash of the whole screen in that frame (u64), after a `verifica` from the client:
//!   the client's copy must give the same hash.
//! The client sends lines: `verifica` (a frame now + its hash) or `gata` (end of the session). Nothing the client sends
//! reaches the keyboard or the mouse (that is step 4, with its own one-time password). One session at a time; every
//! connection is logged. Nothing of the screen is written anywhere (not to the stick, not to the hub).

use super::remote_crypto::{self, Channel, HELLO_LEN, Hello};
use super::tcp;
use crate::sched::{self, Mutex};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering};
use cyber_ecran::{Tracker, screen_hash};

pub const PORT_DEFAULT: u16 = 2324;
/// Where the key is looked for, in order.
pub const KEY_FILES: &[&str] = &["/usb/telecomanda.cheie", "/disk/telecomanda.cheie"];
const KEY_MIN: usize = 16;
const KEY_MAX: usize = 256;
const SALT_LABEL: &[u8] = b"cyber-ecran cheie\0";
const TH_LABEL: &[u8] = b"CYBER-ECRAN 1";
pub const GREETING: &str = "CYBER-ECRAN 1\n";
const INBOX_MAX: usize = 3 * (remote_crypto::MAX_PLAIN + 18);
const FAILS_IN_ROW: u32 = 3;
const FAILS_MAX: u32 = 10;
#[cfg(not(feature = "qemu-test"))]
const PAUSE_MS: u64 = 60_000;
#[cfg(feature = "qemu-test")]
const PAUSE_MS: u64 = 3_000;
const HANDSHAKE_MS: u64 = 15_000;
/// Time between two looks at the screen (at most 5 frames a second).
const FRAME_MS: u64 = 200;
/// How long one frame may take to leave (a whole 2560×1440 screen of noise is ~15 MB).
const SEND_MS: u64 = 60_000;
/// A session ends after this long (the client reconnects if it wants more).
const SESSION_MS: u64 = 4 * 60 * 60_000;

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static PORT: AtomicU16 = AtomicU16::new(0);
static FAILS: AtomicU32 = AtomicU32::new(0);
static SESSIONS: AtomicU32 = AtomicU32::new(0);
static KEY: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static KEY_FROM: Mutex<&'static str> = Mutex::new("");
static CLIENT: Mutex<Option<(super::Ipv4, u16)>> = Mutex::new(None);

fn ip(a: super::Ipv4) -> String {
    format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
}

fn now_ms() -> u64 {
    crate::time::uptime_ms().unwrap_or(0)
}

fn read_key() -> Result<(Vec<u8>, &'static str), String> {
    for &path in KEY_FILES {
        let Ok(raw) = crate::fs::read_all(path) else { continue };
        let key: Vec<u8> = raw.trim_ascii().to_vec();
        if key.len() < KEY_MIN || key.len() > KEY_MAX || key.iter().any(|&b| !(0x21..0x7f).contains(&b)) {
            return Err(format!(
                "telecomanda: cheia din {} nu e buna: trebuie {}-{} caractere vizibile, fara spatii (nu pornesc)",
                path, KEY_MIN, KEY_MAX
            ));
        }
        return Ok((key, path));
    }
    Err(format!(
        "telecomanda: lipseste cheia: pune un fisier telecomanda.cheie (cel putin {} caractere) pe stick sau pe disc (nu pornesc)",
        KEY_MIN
    ))
}

/// Starts the service on `port`. The text says what happened (for the shell).
pub fn start(port: u16) -> Result<String, String> {
    if RUNNING.load(Ordering::Acquire) {
        return Err(format!("telecomanda: merge deja pe portul {}", PORT.load(Ordering::Relaxed)));
    }
    let (key, from) = read_key()?;
    if crate::gfx::console::capture_rgb().is_none() {
        return Err(String::from("telecomanda: nu am ecran (nu pornesc)"));
    }
    tcp::listen(port).map_err(|e| format!("telecomanda: nu pot asculta pe portul {}: {}", port, e.message()))?;
    *KEY.lock() = key;
    *KEY_FROM.lock() = from;
    PORT.store(port, Ordering::Relaxed);
    FAILS.store(0, Ordering::Relaxed);
    STOP.store(false, Ordering::Release);
    RUNNING.store(true, Ordering::Release);
    let addr = super::config().map(|c| ip(c.ip)).unwrap_or_default();
    crate::info!("telecomanda: pornit pe {}:{} (cheia din {}; doar vedere)", addr, port, from);
    sched::spawn(service);
    Ok(format!("telecomanda: pornit pe {}:{}, cheia din {}, doar vedere; `telecomanda opreste` il opreste", addr, port, from))
}

/// Asks the service to stop (it closes the open session too). `false` if it was not running.
pub fn stop() -> bool {
    if !RUNNING.load(Ordering::Acquire) {
        return false;
    }
    STOP.store(true, Ordering::Release);
    true
}

pub fn running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// Whether a viewer's session is open now.
#[cfg_attr(not(feature = "test-telecomanda"), allow(dead_code))]
pub fn watching() -> bool {
    CLIENT.lock().is_some()
}

pub fn status() -> String {
    if !running() {
        return String::from("telecomanda: oprit (`telecomanda porneste` il porneste; cheia: telecomanda.cheie pe stick sau pe disc)");
    }
    let client = match *CLIENT.lock() {
        Some((a, p)) => format!("se uita: {}:{}", ip(a), p),
        None => String::from("nimeni nu se uita"),
    };
    format!(
        "telecomanda: merge pe portul {} (cheia din {}, doar vedere); {}; sesiuni: {}; chei gresite: {}",
        PORT.load(Ordering::Relaxed),
        *KEY_FROM.lock(),
        client,
        SESSIONS.load(Ordering::Relaxed),
        FAILS.load(Ordering::Relaxed)
    )
}

fn service() {
    let port = PORT.load(Ordering::Relaxed);
    let mut in_row = 0u32;
    let mut paused_until = 0u64;
    while !STOP.load(Ordering::Acquire) {
        match tcp::accept(port, 200) {
            Ok(id) => connection(id, &mut in_row, &mut paused_until),
            Err(tcp::Error::Timeout) => {}
            Err(_) => sched::sleep_ms(200),
        }
    }
    tcp::unlisten(port);
    KEY.lock().fill(0);
    KEY.lock().clear();
    *CLIENT.lock() = None;
    RUNNING.store(false, Ordering::Release);
    crate::info!("telecomanda: oprit");
}

fn read_exact(id: u32, got: &mut Vec<u8>, n: usize, deadline: u64) -> bool {
    while got.len() < n {
        if now_ms() >= deadline || STOP.load(Ordering::Acquire) {
            return false;
        }
        match tcp::recv(id, 2048, 100) {
            Ok(d) if d.is_empty() => return false,
            Ok(d) => got.extend_from_slice(&d),
            Err(tcp::Error::Timeout) => {}
            Err(_) => return false,
        }
    }
    true
}

/// Same as the remote console's: `Ok(bytes after AUTH)`, `Err(true)` = wrong key, `Err(false)` = nothing in time.
fn handshake(id: u32, ch_out: &mut Option<Channel>) -> Result<Vec<u8>, bool> {
    let deadline = now_ms() + HANDSHAKE_MS;
    let ours = Hello::new();
    let mut hello = Vec::from(GREETING.as_bytes());
    hello.extend_from_slice(&ours.bytes);
    if tcp::send(id, &hello, 5000).is_err() {
        return Err(false);
    }
    let mut got = Vec::new();
    if !read_exact(id, &mut got, HELLO_LEN, deadline) {
        return Err(false);
    }
    let mut client = [0u8; HELLO_LEN];
    client.copy_from_slice(&got[..HELLO_LEN]);
    let mut inbox = got.split_off(HELLO_LEN);
    let Some(mut ch) = remote_crypto::derive_labeled(SALT_LABEL, TH_LABEL, &KEY.lock(), &ours, &ours.bytes, &client, true) else {
        return Err(true);
    };
    loop {
        match ch.open(&mut inbox) {
            Ok(Some(p)) if p == remote_crypto::AUTH => break,
            Ok(Some(_)) | Err(_) => return Err(true),
            Ok(None) => {
                let have = inbox.len();
                if have > INBOX_MAX || !read_exact(id, &mut inbox, have + 1, deadline) {
                    return Err(have > 0);
                }
            }
        }
    }
    *ch_out = Some(ch);
    Ok(inbox)
}

fn connection(id: u32, in_row: &mut u32, paused_until: &mut u64) {
    let (addr, port) = tcp::peer(id).unwrap_or(([0; 4], 0));
    let who = format!("{}:{}", ip(addr), port);
    crate::info!("telecomanda: conexiune de la {}", who);
    if now_ms() < *paused_until {
        let secs = (*paused_until - now_ms()).div_ceil(1000);
        let _ = tcp::send(id, format!("{}REFUZAT: prea multe chei gresite; mai incearca peste {} s\n", GREETING, secs).as_bytes(), 5000);
        tcp::close(id, 1000);
        crate::warn!("telecomanda: {} refuzat: pauza dupa {} chei gresite ({} s ramase)", who, FAILS_IN_ROW, secs);
        return;
    }
    let mut channel = None;
    let early = match handshake(id, &mut channel) {
        Ok(early) => early,
        Err(false) => {
            crate::warn!("telecomanda: {} nu a trimis cheia la timp", who);
            tcp::close(id, 500);
            return;
        }
        Err(true) => {
            *in_row += 1;
            let total = FAILS.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = tcp::send(id, b"GRESIT\n", 5000);
            tcp::close(id, 1000);
            crate::warn!("telecomanda: cheie gresita de la {} ({} la rand, {} in total)", who, in_row, total);
            if *in_row >= FAILS_IN_ROW {
                *in_row = 0;
                *paused_until = now_ms() + PAUSE_MS;
                crate::warn!("telecomanda: pauza {} s: refuz orice conexiune", PAUSE_MS / 1000);
            }
            if total >= FAILS_MAX {
                crate::warn!("telecomanda: {} chei gresite: opresc serviciul (`telecomanda porneste` il reporneste)", total);
                STOP.store(true, Ordering::Release);
            }
            return;
        }
    };
    let Some(mut ch) = channel else { return };
    *in_row = 0;
    SESSIONS.fetch_add(1, Ordering::Relaxed);
    *CLIENT.lock() = Some((addr, port));
    crate::info!("telecomanda: sesiune deschisa pentru {} (criptata, doar vedere)", who);
    let (frames, bytes, why) = session(id, &mut ch, early);
    *CLIENT.lock() = None;
    tcp::close(id, 2000);
    crate::info!("telecomanda: sesiune inchisa ({}): {} cadre, {} KiB trimisi; {}", who, frames, bytes / 1024, why);
}

/// One message (4 bytes of length + body), sealed into records and sent.
fn send_msg(id: u32, ch: &mut Channel, body: &[u8]) -> Option<usize> {
    let mut plain = Vec::with_capacity(4 + body.len());
    plain.extend_from_slice(&(body.len() as u32).to_le_bytes());
    plain.extend_from_slice(body);
    let wire = ch.seal_all(&plain);
    tcp::send(id, &wire, SEND_MS).ok().map(|_| wire.len())
}

/// The viewer's session: frames out, `verifica` / `gata` in. Returns (frames sent, bytes sent, why it ended).
fn session(id: u32, ch: &mut Channel, mut inbox: Vec<u8>) -> (u32, usize, &'static str) {
    let mut sent = 0usize;
    let mut frames = 0u32;
    let mut tracker: Option<Tracker> = None;
    let mut size = (0usize, 0usize);
    let started = now_ms();
    let mut next = 0u64;
    let mut line = Vec::new();
    let hello = b"TXT OK: Cyber Universe OS, ecranul (criptat, doar vedere)";
    match send_msg(id, ch, hello) {
        Some(n) => sent += n,
        None => return (0, 0, "clientul nu a primit salutul"),
    }
    loop {
        if STOP.load(Ordering::Acquire) {
            let _ = send_msg(id, ch, b"TXT telecomanda: serviciul a fost oprit");
            return (frames, sent, "serviciul a fost oprit");
        }
        if now_ms() - started > SESSION_MS {
            let _ = send_msg(id, ch, b"TXT telecomanda: 4 ore: inchid sesiunea (conecteaza-te din nou)");
            return (frames, sent, "4 ore");
        }
        // What the client asked for.
        let mut check = false;
        loop {
            match ch.open(&mut inbox) {
                Ok(Some(p)) => {
                    for b in p {
                        if b == b'\n' {
                            match core::str::from_utf8(&line).map(str::trim) {
                                Ok("verifica") => check = true,
                                Ok("gata") => return (frames, sent, "clientul a spus gata"),
                                _ => crate::warn!("telecomanda: cerere necunoscuta de la client (ignorata)"),
                            }
                            line.clear();
                        } else if line.len() < 64 {
                            line.push(b);
                        }
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    crate::warn!("telecomanda: record stricat de la client ({:?}): inchid sesiunea", e);
                    return (frames, sent, "record stricat");
                }
            }
        }
        if inbox.len() > INBOX_MAX {
            return (frames, sent, "prea multe date de la client");
        }
        if check || now_ms() >= next {
            next = now_ms() + FRAME_MS;
            let Some((w, h, px)) = crate::gfx::console::capture_rgb() else {
                return (frames, sent, "ecranul a disparut");
            };
            if (w, h) != size || tracker.is_none() {
                size = (w, h);
                tracker = Some(Tracker::new(w as u32, h as u32));
            }
            let Some(frame) = tracker.as_mut().and_then(|t| t.frame(&px, w)) else {
                return (frames, sent, "ecran prea mic");
            };
            if !frame.tiles.is_empty() || check {
                match send_msg(id, ch, &frame.encode_packed()) {
                    Some(n) => sent += n,
                    None => return (frames, sent, "clientul nu mai primeste"),
                }
                frames += 1;
                if frames == 1 {
                    crate::info!("telecomanda: primul cadru: ecranul {}x{}, {} placi, {} KiB", w, h, frame.tiles.len(), sent / 1024);
                }
            }
            if check {
                let mut body = Vec::from(&b"HSH "[..]);
                body.extend_from_slice(&frame.number.to_le_bytes());
                body.extend_from_slice(&screen_hash(&px, w, w as u32, h as u32).to_le_bytes());
                match send_msg(id, ch, &body) {
                    Some(n) => sent += n,
                    None => return (frames, sent, "clientul nu mai primeste"),
                }
                crate::info!("telecomanda: verificare ceruta: cadrul {} ({} placi schimbate)", frame.number, frame.tiles.len());
            }
            drop(px);
        }
        match tcp::recv(id, 2048, 50) {
            Ok(d) if d.is_empty() => return (frames, sent, "clientul a inchis"),
            Ok(d) => inbox.extend_from_slice(&d),
            Err(tcp::Error::Timeout) => {}
            Err(_) => return (frames, sent, "conexiunea s-a rupt"),
        }
    }
}

/// Self-test without the network: the packed frames rebuild the screen exactly, and the labels give other keys than
/// the remote console's.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    use cyber_ecran::{Frame, Screen};
    let (w, h) = (200u32, 130u32);
    let mut px: Vec<u32> = (0..w * h).map(|i| 0x0010_2030 + (i / 700)).collect();
    let mut t = Tracker::new(w, h);
    let mut s = Screen::new(1, 1);
    let f = t.frame(&px, w as usize).unwrap();
    s.apply(&Frame::decode(&f.encode_packed()).unwrap());
    for p in &mut px[5000..5100] {
        *p = 0x00ff_0000;
    }
    let f2 = t.frame(&px, w as usize).unwrap();
    assert!(!f2.tiles.is_empty() && f2.tiles.len() < f.tiles.len(), "telecomanda: doar placile schimbate");
    s.apply(&Frame::decode(&f2.encode_packed()).unwrap());
    assert_eq!(s.hash(), screen_hash(&px, w as usize, w, h), "telecomanda: ecranul refacut");
    let key = b"cheie-lunga-de-test-0123456789";
    let (hs, hc) = (Hello::from_random(&[3u8; 48]), Hello::from_random(&[9u8; 48]));
    let mut a = remote_crypto::derive(key, &hc, &hs.bytes, &hc.bytes, false).unwrap();
    let mut b = remote_crypto::derive_labeled(SALT_LABEL, TH_LABEL, key, &hs, &hs.bytes, &hc.bytes, true).unwrap();
    let mut rec = a.seal(remote_crypto::AUTH);
    assert!(b.open(&mut rec).is_err(), "telecomanda: cheile remote nu trebuie sa deschida ecranul");
    crate::info!("test: telecomanda: placile si cheile separate OK");
}
