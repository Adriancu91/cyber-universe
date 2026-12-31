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
//! The client sends lines: `verifica` (a frame now + its hash) or `gata` (end of the session). One session at a time;
//! every connection is logged. Nothing of the screen is written anywhere (not to the stick, not to the hub).
//!
//! Control (step 4): the session starts view-only. `control` makes the OS show a one-time password of 8 digits ON ITS
//! SCREEN (only there: never in the log, the reports or the hub), valid 2 minutes; `parola <cod>` with it turns control
//! on (3 wrong → no more control in this session). While that password is alive (asked, not yet used, not expired, not
//! blocked) the client gets NO frames: the password is on the screen, and the screen is what the client sees, so a frame
//! would hand it the password and the guard would prove nothing (step 4b). `verifica` is answered `TXT ASCUNS` meanwhile.
//! With the desktop running the console is covered, so the password is also shown in a small window of the kernel
//! (`code_window`), closed as soon as the password is no longer alive; the frames come back only after it closed. Then `tasta <nume>`, `text <text>`, `mouse <dx> <dy> <butoane>`,
//! `clic <x> <y> [stanga|dreapta]` and `atingere <x> <y>` go into the kernel's key and mouse queues, like the real
//! keyboard and mouse; `vedere` goes back to view only. Control is refused, and taken away at once, while the board is
//! busy (a board command running, the lab's lock, the automatic list, a version on trial, a long job); while control is
//! on, the console shell refuses every line that writes to the video card (`shell::run`). Every answer is a `TXT `.
//!
//! P6-460 (PLAN-OS 2.7): ~14 frames a second (10 while the board trains with the screen paced), and files both ways,
//! only with control on and the board free: `primeste <nume> <octeti> <sha256>` then `bucata <base64>` lines (at most
//! 16 KiB a line) → SHA-256 checked, written to `primite/` on the stick (`.part`, renamed) → `TXT PRIMIT`;
//! `trimite <cale>` (only from `primite/`, `auto/`, `raport/` on the stick; never a name with cheie / token / permite /
//! parola) → `FIS ` + u64 size + SHA-256 + the path, then `FIB ` + u64 offset + bytes (48 KiB each), then `TXT TRIMIS`.
//! At most 32 MiB either way. Text from the client goes in with `text` (200 characters a message), as before.
//! P6-462 (PLAN-OS 2.7 b): the system's copy memory, only with control: `copiaza` -> `CLP ` + its UTF-8 text;
//! `lipeste <base64>` -> `TXT LIPIT` (then Ctrl+V in an app).
//! P6-496 (PLAN-OS 2.6, the phone page's buttons): `stare` -> `TXT STARE: ` + one line (view only is enough: how long it
//! runs, the version, the temperature, what the board does, the next automatic restart; no address, no name);
//! `reporneste` -> `TXT REPORNESC`, the client's `gata` (or at most 5 s, P6-509), the disks flushed, the restart: only
//! with control on and the board free.
//!
//! C-211: a page that knows the new frames (`CEC3`, a few times smaller) says `salut 1 cec3` after the greeting; its frames
//! and its rows about them are in `telecomanda_cadre.rs`. Its mouse, key and text rows (`m`, `k`, `t`, `sus`, only with
//! control on, like `clic` and `tasta`) are in `telecomanda_intrari.rs`; its copied text and files, by the same rule, in
//! `telecomanda_schimb.rs`. Without `salut` everything stays as described above.
//!
//! P6-491 (PLAN-OS 2.3 c): the same session also runs over the link the OS opens to the relay (`telecomanda_releu.rs`).
//! The two ways share the key, the count of wrong keys with its pause, and the one session at a time.

use super::remote_crypto::{self, Channel, HELLO_LEN, Hello};
use super::telecomanda_cadre::{self as cadre, View};
use super::telecomanda_intrari::Hand;
use super::telecomanda_schimb::Swap;
use super::{tcp, telecomanda_releu as releu};
use crate::sched::{self, Mutex};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};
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
/// Time between two looks at the screen. P6-460 (PLAN-OS 2.7): ~14 frames a second (was 5); while the board trains
/// with the screen paced (P6-458, 2.4: the desktop at most 10 a second) at most 10 a second.
const FRAME_MS: u64 = 70;
const FRAME_MS_PACED: u64 = 100;

/// P6-460 (PLAN-OS 2.7): files through the remote screen, both ways, only while control is on.
/// Where files from the client land (the stick; never the workstation's own disks: those need Adrian's "da").
#[cfg(not(feature = "qemu-test"))]
pub(super) const FILES_IN: &str = "/usb/primite";
#[cfg(feature = "qemu-test")]
pub(super) const FILES_IN: &str = "/disk/primite";
/// The only folders a file may be sent FROM (what came in, the automatic list's reports, the gpu journals).
#[cfg(not(feature = "qemu-test"))]
const FILES_OUT: &[&str] = &["/usb/primite/", "/usb/auto/", "/usb/raport/"];
#[cfg(feature = "qemu-test")]
const FILES_OUT: &[&str] = &["/disk/primite/", "/disk/auto/", "/disk/raport/"];
/// The largest file either way (it is held whole in RAM).
const FILE_MAX: u64 = 32 << 20;
/// The bytes of one `FIB ` message going out.
const FILE_PIECE: usize = 48 << 10;
/// Words that mark a secret: a file whose name has one is never sent, wherever it is.
const SECRET_WORDS: &[&str] = &["cheie", "token", "permite", "parola", "secret", ".key"];
/// How long one frame may take to leave (a whole 2560×1440 screen of noise is ~15 MB).
const SEND_MS: u64 = 60_000;
/// P6-509: how long an accepted `reporneste` waits for the client to confirm the answer.
const RESTART_WAIT_MS: u64 = 5_000;
/// A session ends after this long (the client reconnects if it wants more).
const SESSION_MS: u64 = 4 * 60 * 60_000;

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static PORT: AtomicU16 = AtomicU16::new(0);
static FAILS: AtomicU32 = AtomicU32::new(0);
static SESSIONS: AtomicU32 = AtomicU32::new(0);
static KEY: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static KEY_FROM: Mutex<&'static str> = Mutex::new("");
/// Who watches now (for `telecomanda stare`): the address, or the relay (P6-491).
static CLIENT: Mutex<Option<String>> = Mutex::new(None);
/// Wrong keys in a row and the end of the pause after 3 of them, on whichever way they came (P6-491).
static IN_ROW: AtomicU32 = AtomicU32::new(0);
static PAUSED_UNTIL: AtomicU64 = AtomicU64::new(0);
/// A connection is being served (handshake or session), on either way (P6-491).
static SERVING: AtomicBool = AtomicBool::new(false);
/// A board command running in a shell (set by `shell::run` around it): control is refused meanwhile.
static BOARD: AtomicU32 = AtomicU32::new(0);
/// The checks (`verifica`) answered so far: the scenario writes on the screen only after the first one.
#[cfg(feature = "test-telecomanda")]
pub static CHECKS: AtomicU32 = AtomicU32::new(0);
/// Whether the open session controls the keyboard and the mouse now.
static CONTROL: AtomicBool = AtomicBool::new(false);
/// How long a one-time password is good for.
const CODE_MS: u64 = 120_000;
const CODE_TRIES: u32 = 3;
/// The longest `text` in one message (the key queue holds 64).
const TEXT_MAX: usize = 200;
/// P6-460: long enough for one `bucata <base64>` line (12 KiB of base64 = 9 KiB of file).
const LINE_MAX: usize = 16 << 10;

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
    if !has_screen() {
        return Err(String::from("telecomanda: nu am ecran (nu pornesc)"));
    }
    tcp::listen(port).map_err(|e| format!("telecomanda: nu pot asculta pe portul {}: {}", port, e.message()))?;
    PORT.store(port, Ordering::Relaxed);
    STOP.store(false, Ordering::Release);
    take_key(key, from, &RUNNING);
    let addr = super::config().map(|c| ip(c.ip)).unwrap_or_default();
    crate::info!("telecomanda: pornit pe {}:{} (cheia din {}; doar vedere)", addr, port, from);
    sched::spawn(service);
    Ok(format!("telecomanda: pornit pe {}:{}, cheia din {}, doar vedere; `telecomanda opreste` il opreste", addr, port, from))
}

pub(super) fn has_screen() -> bool {
    crate::gfx::console::capture_rgb().is_some()
}

/// The key on the stick or the disk is good (the relay's client asks before it starts): the key and where it is.
pub(super) fn find_key() -> Result<(Vec<u8>, &'static str), String> {
    read_key()
}

/// One of the two ways starts: the key is kept, its `running` flag goes up, and the wrong keys are counted from zero
/// unless the other way is already running.
pub(super) fn take_key(key: Vec<u8>, from: &'static str, running: &AtomicBool) {
    let mut kept = KEY.lock();
    if !RUNNING.load(Ordering::Acquire) && !releu::running() {
        FAILS.store(0, Ordering::Relaxed);
        IN_ROW.store(0, Ordering::Relaxed);
        PAUSED_UNTIL.store(0, Ordering::Relaxed);
    }
    *kept = key;
    *KEY_FROM.lock() = from;
    running.store(true, Ordering::Release);
}

/// One of the two ways ended: its flag goes down, and the key is forgotten when the other one does not run either.
pub(super) fn drop_key(running: &AtomicBool) {
    let mut kept = KEY.lock();
    running.store(false, Ordering::Release);
    if !RUNNING.load(Ordering::Acquire) && !releu::running() {
        kept.fill(0);
        kept.clear();
    }
}

/// Asks the service to stop (it closes the open session too), and the link to the relay with it. `false` if neither was
/// running.
pub fn stop() -> bool {
    let relay = releu::stop();
    stop_listening() || relay
}

fn stop_listening() -> bool {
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

/// Whether someone controls the keyboard and the mouse from afar now.
pub fn controlling() -> bool {
    CONTROL.load(Ordering::Acquire)
}

/// The local person takes the keyboard and the mouse back (`telecomanda vedere`). `false` if nobody controlled them.
pub fn take_control_back() -> bool {
    let was = CONTROL.swap(false, Ordering::AcqRel);
    if was {
        crate::info!("telecomanda: control oprit de pe calculator (doar vedere)");
    }
    was
}

/// Marks a board command as running (control refused) until the returned guard is dropped.
pub fn board_busy() -> BoardGuard {
    if BOARD.fetch_add(1, Ordering::AcqRel) == 0 {
        // P6-458: a stop asked for an earlier command does not reach this one.
        TRAIN_STOP.store(false, Ordering::Release);
    }
    BoardGuard(())
}

pub struct BoardGuard(());

impl Drop for BoardGuard {
    fn drop(&mut self) {
        if BOARD.fetch_sub(1, Ordering::AcqRel) == 1 {
            TRAIN_STOP.store(false, Ordering::Release);
        }
    }
}

/// P6-458: whether a board command runs now.
pub fn board_running() -> bool {
    BOARD.load(Ordering::Acquire) > 0
}

/// P6-458 (PLAN-OS 2.4, C-198; Cyber-GPU note C-198_2.4, point 4): "stop the training" from afar, asked by the viewer's
/// session (`opreste-antrenarea`) while a board command runs. It takes the same path as Esc: the GPU driver's clock asks
/// at every turn of a wait (`take_training_stop`) and the step ends cleanly with `GpuError::Aborted`. Nothing else of the
/// control reaches the machine while the board works.
static TRAIN_STOP: AtomicBool = AtomicBool::new(false);

/// P6-458: asks the running board command to stop (as Esc). `Err` with the reason when no board command runs.
pub fn request_training_stop() -> Result<(), &'static str> {
    if !board_running() {
        return Err("nu ruleaza nicio comanda pe placa");
    }
    TRAIN_STOP.store(true, Ordering::Release);
    crate::warn!("telecomanda: oprirea antrenarii ceruta de la distanta (aceeasi cale ca Esc)");
    Ok(())
}

/// P6-458: a stop asked from afar, once (the GPU driver's clock takes it, as it takes Esc).
pub fn take_training_stop() -> bool {
    TRAIN_STOP.swap(false, Ordering::AcqRel)
}

/// P6-458 (PLAN-OS 2.4): the remote screen's encoder without a client — the same work as a session's frame (the changed
/// tiles, `CEC2`, the length, the sealed records under a fresh key nobody else has), and nothing sent. Used by the
/// screen's load (`gfx::ecran_sarcina`) of the probe `--ecran-ab`, so the probe does not depend on the network.
pub struct NullCoder {
    tracker: Option<Tracker>,
    size: (usize, usize),
    ch: Channel,
}

impl NullCoder {
    pub fn new() -> Option<NullCoder> {
        let (ours, theirs) = (Hello::new(), Hello::new());
        let mut key = [0u8; 32];
        crate::random::fill(&mut key);
        let ch = remote_crypto::derive_labeled(SALT_LABEL, TH_LABEL, &key, &ours, &ours.bytes, &theirs.bytes, true);
        key.fill(0);
        Some(NullCoder { tracker: None, size: (0, 0), ch: ch? })
    }

    /// One frame of `px` (`w` x `h`, row-major): (tiles changed, bytes that would have gone out).
    pub fn frame(&mut self, px: &[u32], w: usize, h: usize) -> (usize, usize) {
        if (w, h) != self.size || self.tracker.is_none() {
            self.size = (w, h);
            self.tracker = Some(Tracker::new(w as u32, h as u32));
        }
        let Some(f) = self.tracker.as_mut().and_then(|t| t.frame(px, w)) else { return (0, 0) };
        if f.tiles.is_empty() {
            return (0, 0);
        }
        let body = f.encode_packed();
        let mut plain = Vec::with_capacity(4 + body.len());
        plain.extend_from_slice(&(body.len() as u32).to_le_bytes());
        plain.extend_from_slice(&body);
        (f.tiles.len(), self.ch.seal_all(&plain).len())
    }
}

/// P6-496: the machine in one line, for someone who may only look.
pub(super) fn state_line() -> String {
    let min = now_ms() / 60_000;
    let version = crate::versiune::running().unwrap_or_else(|| String::from("necunoscuta"));
    let heat = match crate::hw::temp::read().ok().and_then(|r| r.hottest()) {
        Some(t) => format!("{} C", t),
        None => String::from("necitita"),
    };
    let mut s = format!("pornit de {} h {} min; versiunea {}; procesorul: {}", min / 60, min % 60, version.trim(), heat);
    match busy() {
        Some(why) => s.push_str(&format!("; ocupat: {}", why)),
        None => s.push_str("; placa video: libera"),
    }
    if let Some(step) = crate::shell::urgenta::fresh_step() {
        s.push_str(&format!("; antrenarea: pasul {}", step));
    }
    if let Some(ms) = crate::shell::auto::stay_left_ms() {
        s.push_str(&format!("; repornire automata in {} min", ms.div_ceil(60_000)));
    }
    s
}

/// Why control is not allowed now, if so.
fn busy() -> Option<String> {
    if BOARD.load(Ordering::Acquire) > 0 {
        return Some(String::from("ruleaza o comanda pe placa video"));
    }
    crate::shell::panou::busy("/usb")
}

pub fn status() -> String {
    if !running() {
        if releu::running() {
            return format!("{}; pe portul local: oprit", releu::status());
        }
        return String::from("telecomanda: oprit (`telecomanda porneste` il porneste; cheia: telecomanda.cheie pe stick sau pe disc)");
    }
    let client = match &*CLIENT.lock() {
        Some(who) => format!("se uita: {}", who),
        None => String::from("nimeni nu se uita"),
    };
    // P6-404: started by a list (`telecomanda <minute>`): when the machine restarts by itself.
    let left = match crate::shell::auto::stay_left_ms() {
        Some(ms) => format!("; repornire automata in {} min {} s", ms / 60_000, ms / 1000 % 60),
        None => String::new(),
    };
    format!(
        "telecomanda: merge pe portul {} (cheia din {}); {}{}; sesiuni: {}; chei gresite: {}{}{}",
        PORT.load(Ordering::Relaxed),
        *KEY_FROM.lock(),
        client,
        if controlling() { " (CONTROL: tastatura si mouse de la distanta)" } else { " (doar vedere)" },
        SESSIONS.load(Ordering::Relaxed),
        FAILS.load(Ordering::Relaxed),
        left,
        if releu::running() { format!("\n{}", releu::status()) } else { String::new() }
    )
}

fn service() {
    let port = PORT.load(Ordering::Relaxed);
    while !STOP.load(Ordering::Acquire) {
        match tcp::accept(port, 200) {
            Ok(id) => connection(id),
            Err(tcp::Error::Timeout) => {}
            Err(_) => sched::sleep_ms(200),
        }
    }
    tcp::unlisten(port);
    drop_key(&RUNNING);
    crate::info!("telecomanda: oprit");
}

/// The pipe a session runs over (P6-457, PLAN-OS 2.3 b): the TCP connection the service accepted, or
/// the TLS link the OS opened to the relay on the lab laptop (2.3 c, `telecomanda_releu.rs`). The session itself is the same on both.
pub trait Pipe {
    /// Sends all of `data` within `timeout_ms`; false = the pipe is broken.
    fn send(&mut self, data: &[u8], timeout_ms: u64) -> bool;
    /// What arrived, waiting up to `wait_ms`: `Ok(empty)` = the other side closed, `Err(true)` = nothing yet,
    /// `Err(false)` = the pipe is broken.
    fn recv(&mut self, wait_ms: u64) -> Result<Vec<u8>, bool>;
    /// Whether the service this pipe belongs to was asked to stop.
    fn stopped(&self) -> bool;
}

/// A connection accepted on the listening port.
struct TcpPipe(u32);

impl Pipe for TcpPipe {
    fn send(&mut self, data: &[u8], timeout_ms: u64) -> bool {
        tcp::send(self.0, data, timeout_ms).is_ok()
    }
    fn recv(&mut self, wait_ms: u64) -> Result<Vec<u8>, bool> {
        match tcp::recv(self.0, 2048, wait_ms) {
            Ok(d) => Ok(d),
            Err(tcp::Error::Timeout) => Err(true),
            Err(_) => Err(false),
        }
    }
    fn stopped(&self) -> bool {
        STOP.load(Ordering::Acquire)
    }
}

fn read_exact(pipe: &mut dyn Pipe, got: &mut Vec<u8>, n: usize, deadline: u64) -> bool {
    while got.len() < n {
        if now_ms() >= deadline || pipe.stopped() {
            return false;
        }
        match pipe.recv(100) {
            Ok(d) if d.is_empty() => return false,
            Ok(d) => got.extend_from_slice(&d),
            Err(true) => {}
            Err(false) => return false,
        }
    }
    true
}

/// Same as the remote console's: `Ok(bytes after AUTH)`, `Err(true)` = wrong key, `Err(false)` = nothing in time.
fn handshake(pipe: &mut dyn Pipe, ch_out: &mut Option<Channel>) -> Result<Vec<u8>, bool> {
    let deadline = now_ms() + HANDSHAKE_MS;
    let ours = Hello::new();
    let mut hello = Vec::from(GREETING.as_bytes());
    hello.extend_from_slice(&ours.bytes);
    if !pipe.send(&hello, 5000) {
        return Err(false);
    }
    let mut got = Vec::new();
    if !read_exact(pipe, &mut got, HELLO_LEN, deadline) {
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
                if have > INBOX_MAX || !read_exact(pipe, &mut inbox, have + 1, deadline) {
                    return Err(have > 0);
                }
            }
        }
    }
    *ch_out = Some(ch);
    Ok(inbox)
}

fn connection(id: u32) {
    let (addr, port) = tcp::peer(id).unwrap_or(([0; 4], 0));
    let who = format!("{}:{}", ip(addr), port);
    crate::info!("telecomanda: conexiune de la {}", who);
    let close_ms = serve(&mut TcpPipe(id), &who);
    tcp::close(id, close_ms);
}

/// Holds the one place of a served connection until dropped.
struct Serving;

impl Drop for Serving {
    fn drop(&mut self) {
        SERVING.store(false, Ordering::Release);
    }
}

/// One connection, whatever its pipe: the pause after wrong keys, the handshake, the session. `who` goes to the log and
/// to `telecomanda stare`. Returns how long the caller should wait for the close (ms).
pub(super) fn serve(pipe: &mut dyn Pipe, who: &str) -> u64 {
    let paused_until = PAUSED_UNTIL.load(Ordering::Relaxed);
    if now_ms() < paused_until {
        let secs = (paused_until - now_ms()).div_ceil(1000);
        let _ = pipe.send(format!("{}REFUZAT: prea multe chei gresite; mai incearca peste {} s\n", GREETING, secs).as_bytes(), 5000);
        crate::warn!("telecomanda: {} refuzat: pauza dupa {} chei gresite ({} s ramase)", who, FAILS_IN_ROW, secs);
        return 1000;
    }
    // P6-491: one at a time on both ways together (the control of the keyboard, the password's window are single).
    if SERVING.swap(true, Ordering::AcqRel) {
        let _ = pipe.send(format!("{}REFUZAT: o sesiune merge deja\n", GREETING).as_bytes(), 5000);
        crate::warn!("telecomanda: {} refuzat: o sesiune merge deja", who);
        return 1000;
    }
    let _serving = Serving;
    let mut channel = None;
    let early = match handshake(pipe, &mut channel) {
        Ok(early) => early,
        Err(false) => {
            crate::warn!("telecomanda: {} nu a trimis cheia la timp", who);
            return 500;
        }
        Err(true) => {
            let in_row = IN_ROW.fetch_add(1, Ordering::Relaxed) + 1;
            let total = FAILS.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = pipe.send(b"GRESIT\n", 5000);
            crate::warn!("telecomanda: cheie gresita de la {} ({} la rand, {} in total)", who, in_row, total);
            if in_row >= FAILS_IN_ROW {
                IN_ROW.store(0, Ordering::Relaxed);
                PAUSED_UNTIL.store(now_ms() + PAUSE_MS, Ordering::Relaxed);
                crate::warn!("telecomanda: pauza {} s: refuz orice conexiune", PAUSE_MS / 1000);
            }
            if total >= FAILS_MAX {
                crate::warn!("telecomanda: {} chei gresite: opresc serviciul (`telecomanda porneste` il reporneste)", total);
                stop();
            }
            return 1000;
        }
    };
    let Some(mut ch) = channel else { return 500 };
    IN_ROW.store(0, Ordering::Relaxed);
    SESSIONS.fetch_add(1, Ordering::Relaxed);
    *CLIENT.lock() = Some(String::from(who));
    crate::info!("telecomanda: sesiune deschisa pentru {} (criptata, doar vedere)", who);
    let (frames, bytes, why) = session(pipe, &mut ch, early);
    if CONTROL.swap(false, Ordering::AcqRel) {
        crate::info!("telecomanda: control oprit (sesiunea s-a inchis)");
    }
    *CLIENT.lock() = None;
    crate::info!("telecomanda: sesiune inchisa ({}): {} cadre, {} KiB trimisi; {}", who, frames, bytes / 1024, why);
    2000
}

/// One message (4 bytes of length + body), sealed into records and sent.
fn send_msg(pipe: &mut dyn Pipe, ch: &mut Channel, body: &[u8]) -> Option<usize> {
    let mut plain = Vec::with_capacity(4 + body.len());
    plain.extend_from_slice(&(body.len() as u32).to_le_bytes());
    plain.extend_from_slice(body);
    let wire = ch.seal_all(&plain);
    pipe.send(&wire, SEND_MS).then_some(wire.len())
}

/// P6-509: before the restart, waits for the client to say it has the answer (`gata`, or it closes the connection), at
/// most `limit_ms`: an acknowledged packet may still sit behind screen frames a slow phone has not read yet. Whatever
/// else the client sends meanwhile is dropped.
fn wait_goodbye(pipe: &mut dyn Pipe, ch: &mut Channel, inbox: &mut Vec<u8>, limit_ms: u64) -> &'static str {
    let end = now_ms() + limit_ms;
    let mut line = Vec::new();
    loop {
        loop {
            match ch.open(inbox) {
                Ok(Some(p)) => {
                    for b in p {
                        if b == b'\n' {
                            if line.strip_suffix(b"\r").unwrap_or(&line) == b"gata" {
                                return "clientul a primit raspunsul";
                            }
                            line.clear();
                        } else if line.len() < LINE_MAX {
                            line.push(b);
                        }
                    }
                }
                Ok(None) => break,
                Err(_) => return "record stricat de la client",
            }
        }
        if now_ms() >= end || inbox.len() > INBOX_MAX {
            return "clientul nu a confirmat raspunsul";
        }
        match pipe.recv(100) {
            Ok(d) if d.is_empty() => return "clientul a inchis conexiunea",
            Ok(d) => inbox.extend_from_slice(&d),
            Err(true) => {}
            Err(false) => return "clientul a inchis conexiunea",
        }
    }
}

/// The viewer's session: frames out, `verifica` / `gata` in. Returns (frames sent, bytes sent, why it ended).
fn session(pipe: &mut dyn Pipe, ch: &mut Channel, mut inbox: Vec<u8>) -> (u32, usize, &'static str) {
    let mut sent = 0usize;
    let mut frames = 0u32;
    let mut tracker: Option<Tracker> = None;
    let mut size = (0usize, 0usize);
    let started = now_ms();
    // The new frames, once the page asked for them; until then it has a moment to ask before the first old frame.
    let mut view: Option<View> = None;
    let mut told = false;
    let mut next = started + cadre::GREET_MS;
    let mut line = Vec::new();
    let mut control = Control::default();
    let mut hidden = false;
    let mut next_busy = 0u64;
    let hello = b"TXT OK: Cyber Universe OS, ecranul (criptat, doar vedere; `control` cere parola unica pentru tastatura si mouse)";
    match send_msg(pipe, ch, hello) {
        Some(n) => sent += n,
        None => return (0, 0, "clientul nu a primit salutul"),
    }
    loop {
        if pipe.stopped() {
            let _ = send_msg(pipe, ch, b"TXT telecomanda: serviciul a fost oprit");
            return (frames, sent, "serviciul a fost oprit");
        }
        if now_ms() - started > SESSION_MS {
            let _ = send_msg(pipe, ch, b"TXT telecomanda: 4 ore: inchid sesiunea (conecteaza-te din nou)");
            return (frames, sent, "4 ore");
        }
        // The board got busy while someone controls: back to view only, at once.
        if CONTROL.load(Ordering::Acquire) && now_ms() >= next_busy {
            next_busy = now_ms() + 500;
            if let Some(why) = busy() {
                CONTROL.store(false, Ordering::Release);
                crate::info!("telecomanda: control oprit: {} (raman doar vedere)", why);
                let _ = send_msg(pipe, ch, format!("TXT CONTROL OPRIT: {} (raman doar vedere)", why).as_bytes());
            }
        }
        // What the client asked for.
        let mut check = false;
        let mut answers: Vec<Vec<u8>> = Vec::new();
        loop {
            match ch.open(&mut inbox) {
                Ok(Some(p)) => {
                    for b in p {
                        if b == b'\n' {
                            match core::str::from_utf8(&line).map(|l| l.trim_end_matches('\r')) {
                                Ok(l) if View::row(&mut view, l, now_ms(), &mut answers) => {
                                    // A page of the new frames also has the new mouse and text rows.
                                    if view.is_some() {
                                        control.hand.get_or_insert_with(Hand::new);
                                    }
                                }
                                Ok("verifica") => check = true,
                                Ok("gata") => return (frames, sent, "clientul a spus gata"),
                                Ok(l) => {
                                    if let Some(a) = control.line(l) {
                                        answers.push(a.into_bytes());
                                    }
                                }
                                Err(_) => answers.push(Vec::from(&b"TXT REFUZAT: randul nu e UTF-8"[..])),
                            }
                            line.clear();
                        } else if line.len() < LINE_MAX {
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
        for a in answers {
            match send_msg(pipe, ch, &a) {
                Some(n) => sent += n,
                None => return (frames, sent, "clientul nu mai primeste"),
            }
        }
        if control.restart {
            crate::warn!("telecomanda: repornire ceruta de la distanta, cu control");
            let goodbye = wait_goodbye(pipe, ch, &mut inbox, RESTART_WAIT_MS);
            // The wait is long enough for a command to start on the board from the keyboard: checked once more.
            if let Some(why) = busy() {
                control.restart = false;
                crate::info!("telecomanda: nu mai repornesc: {}", why);
                match send_msg(pipe, ch, format!("TXT REFUZAT: {} (nu mai repornesc)", why).as_bytes()) {
                    Some(n) => sent += n,
                    None => return (frames, sent, "clientul nu mai primeste"),
                }
                continue;
            }
            crate::info!("telecomanda: {}; {}; repornesc", goodbye, crate::fs::flush_all());
            crate::power::reboot(None);
        }
        // P6-460: the files asked with `trimite`, already checked by `Control::line`.
        for path in core::mem::take(&mut control.outgoing) {
            match send_file(pipe, ch, &path) {
                Ok(n) => sent += n,
                Err(None) => return (frames, sent, "clientul nu mai primeste"),
                Err(Some(why)) => match send_msg(pipe, ch, format!("TXT REFUZAT: {}", why).as_bytes()) {
                    Some(n) => sent += n,
                    None => return (frames, sent, "clientul nu mai primeste"),
                },
            }
        }
        if inbox.len() > INBOX_MAX {
            return (frames, sent, "prea multe date de la client");
        }
        // Step 4b: no frame while the one-time password is on the screen (it would carry the password to the client).
        control.tidy();
        let hide = control.hidden() || control.window.is_some();
        if hide != hidden {
            hidden = hide;
            let note: &[u8] = if hide {
                crate::info!("telecomanda: ecranul ascuns cat parola e pe ecran");
                b"TXT ASCUNS: ecranul nu se trimite cat parola unica e pe ecranul OS-ului"
            } else {
                crate::info!("telecomanda: ecranul se vede din nou");
                b"TXT VAZUT: ecranul se trimite din nou"
            };
            match send_msg(pipe, ch, note) {
                Some(n) => sent += n,
                None => return (frames, sent, "clientul nu mai primeste"),
            }
        }
        if hidden && check {
            check = false;
            match send_msg(pipe, ch, b"TXT ASCUNS: verificarea dupa ce parola nu mai e pe ecran") {
                Some(n) => sent += n,
                None => return (frames, sent, "clientul nu mai primeste"),
            }
        }
        // However the control stopped (here, on the OS's keyboard, a busy board): nothing stays held.
        if !CONTROL.load(Ordering::Acquire) {
            if let Some(h) = control.hand.as_mut() {
                h.release();
            }
            if let Some(s) = control.swap.as_mut() {
                s.release();
            }
            control.copied = crate::ui::clip::sets();
        }
        let floor = if crate::gfx::framebuffer::paced() { FRAME_MS_PACED } else { FRAME_MS };
        if let Some(v) = view.as_mut() {
            if v.silent(now_ms()) {
                return (frames, sent, "30 s fara niciun rand de la client");
            }
            if let Some(m) = v.mode(hidden, CONTROL.load(Ordering::Acquire)) {
                match send_msg(pipe, ch, m.as_bytes()) {
                    Some(n) => sent += n,
                    None => return (frames, sent, "clientul nu mai primeste"),
                }
                next = now_ms();
            }
            if !hidden && v.free() && now_ms() >= next {
                next = now_ms() + v.period(floor);
                // Taken before the picture: the page measures its delay by it.
                let hand = control.hand.as_ref().map_or((0, (0, 0)), Hand::last);
                let Some((w, h, px, places)) = crate::ui::server::capture() else {
                    return (frames, sent, "ecranul a disparut");
                };
                match v.frame(&px, w, h, places, hand, now_ms()) {
                    Ok(Some(body)) => {
                        let bytes = body.len();
                        match send_msg(pipe, ch, body) {
                            Some(n) => sent += n,
                            None => return (frames, sent, "clientul nu mai primeste"),
                        }
                        frames += 1;
                        // Not `frames == 1`: when `salut` came late an old frame has already left.
                        if !core::mem::replace(&mut told, true) {
                            crate::info!("telecomanda: primul cadru CEC3: ecranul {}x{}, {} octeti", w, h, bytes);
                        }
                    }
                    Ok(None) => {}
                    Err(why) => return (frames, sent, why),
                }
            }
        } else if !hidden && (check || now_ms() >= next) {
            next = now_ms() + floor;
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
                match send_msg(pipe, ch, &frame.encode_packed()) {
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
                match send_msg(pipe, ch, &body) {
                    Some(n) => sent += n,
                    None => return (frames, sent, "clientul nu mai primeste"),
                }
                crate::info!("telecomanda: verificare ceruta: cadrul {} ({} placi schimbate)", frame.number, frame.tiles.len());
                #[cfg(feature = "test-telecomanda")]
                CHECKS.fetch_add(1, Ordering::Release);
            }
            drop(px);
        }
        // A program of the OS copied something: said without telling what, only to who has the control.
        let mut out = None;
        if view.is_some() && control.copied != crate::ui::clip::sets() {
            control.copied = crate::ui::clip::sets();
            out = Some(Vec::from(&b"COP "[..]));
        } else if let Some(s) = control.swap.as_mut().filter(|s| s.ready()) {
            // One piece of a file between two looks at the screen, so the picture never waits behind it.
            out = s.next();
        }
        let more = out.is_some();
        if let Some(m) = out {
            match send_msg(pipe, ch, &m) {
                Some(n) => sent += n,
                None => return (frames, sent, "clientul nu mai primeste"),
            }
        }
        match pipe.recv(if more { 1 } else { 50 }) {
            Ok(d) if d.is_empty() => return (frames, sent, "clientul a inchis"),
            Ok(d) => inbox.extend_from_slice(&d),
            Err(true) => {}
            Err(false) => return (frames, sent, "conexiunea s-a rupt"),
        }
    }
}

/// One session's control state: the one-time password asked for, the wrong tries.
#[derive(Default)]
struct Control {
    code: Option<([u8; 8], u64)>,
    wrong: u32,
    /// Step 4b: the kernel's window showing the password while the desktop covers the console.
    window: Option<crate::ui::server::WindowId>,
    /// P6-451: the seconds left that the window shows now (redrawn when they change).
    shown_s: u64,
    /// P6-460: the file coming in (`primeste`), and the files to send out (`trimite`, checked).
    upload: Option<Upload>,
    /// P6-496: `reporneste` was accepted: the session restarts the machine once the answer left.
    restart: bool,
    outgoing: Vec<String>,
    /// The mouse and text rows of a page that said `salut 1 cec3`.
    hand: Option<Hand>,
    /// Its copied text and files, from the first such row; and how many times something was copied in the OS, as far as the
    /// page knows (or did itself).
    swap: Option<Swap>,
    copied: u64,
}

/// P6-460: a file the client sends: its name, size and SHA-256, and what arrived so far.
struct Upload {
    name: String,
    size: usize,
    sha: [u8; 32],
    data: Vec<u8>,
}

impl Drop for Control {
    fn drop(&mut self) {
        self.close_window();
    }
}

impl Control {
    /// Whether a one-time password is on the OS's screen and still usable: then no frame may leave (step 4b).
    fn hidden(&self) -> bool {
        self.code.is_some_and(|(_, until)| now_ms() <= until)
    }

    /// Forgets a dead password (expired) and closes its window, so the frames can come back.
    fn tidy(&mut self) {
        if self.code.is_some_and(|(_, until)| now_ms() > until) {
            self.code = None;
        }
        if self.code.is_none() {
            self.close_window();
        }
        self.countdown();
    }

    /// P6-451: the window shows how many seconds the password is still good for (redrawn once a second).
    fn countdown(&mut self) {
        let (Some(id), Some((code, until))) = (self.window, self.code) else { return };
        let left = until.saturating_sub(now_ms()).div_ceil(1000);
        if left != self.shown_s {
            self.shown_s = left;
            draw_code(id, &code, left);
        }
    }

    fn close_window(&mut self) {
        if let Some(id) = self.window.take() {
            let _ = crate::ui::close_window(0, id);
        }
    }

    /// A line from the client other than `verifica` / `gata`: the answer to send back (`TXT ...`), if any.
    fn line(&mut self, l: &str) -> Option<String> {
        let words: Vec<&str> = l.split_whitespace().collect();
        let Some((&cmd, args)) = words.split_first() else { return None };
        // Everything after the first space (`text` keeps its spaces; `parola 1234 5678` is one code).
        let rest = l.trim_start().split_once(' ').map(|(_, r)| r).unwrap_or("");
        // The rows of the new pages; for an old one they stay unknown.
        let new = self.hand.is_some() && matches!(cmd, "m" | "r" | "k" | "t" | "sus");
        let files = self.hand.is_some() && Swap::knows(cmd);
        match cmd {
            "control" => Some(self.ask()),
            "parola" => Some(self.password(rest)),
            "vedere" => {
                if CONTROL.swap(false, Ordering::AcqRel) {
                    crate::info!("telecomanda: control oprit la cererea clientului (doar vedere)");
                }
                Some(String::from("TXT VEDERE: doar vedere"))
            }
            // P6-458 (PLAN-OS 2.4): the one thing that reaches a board command from afar: stop it, as Esc.
            "opreste-antrenarea" => Some(match request_training_stop() {
                Ok(()) => String::from("TXT OPRESC: antrenarea se opreste la urmatoarea asteptare a placii (ca Esc)"),
                Err(why) => format!("TXT REFUZAT: {}", why),
            }),
            "stare" => Some(format!("TXT STARE: {}", state_line())),
            "reporneste" => Some(if !CONTROL.load(Ordering::Acquire) {
                String::from("TXT CONTROL REFUZAT: repornirea merge doar cu control (`control` si `parola <cod>`)")
            } else if let Some(why) = busy() {
                format!("TXT REFUZAT: {} (repornirea asteapta placa libera; `opreste-antrenarea` opreste antrenarea)", why)
            } else {
                self.restart = true;
                String::from("TXT REPORNESC: calculatorul reporneste acum")
            }),
            "primeste" | "bucata" | "trimite" => {
                if !CONTROL.load(Ordering::Acquire) {
                    self.upload = None;
                    return Some(String::from("TXT CONTROL REFUZAT: fisierele merg doar cu control (`control` si `parola <cod>`)"));
                }
                if let Some(why) = busy() {
                    self.upload = None;
                    return Some(format!("TXT REFUZAT: {} (fisierele asteapta placa libera)", why));
                }
                Some(match self.file_line(cmd, args) {
                    Ok(Some(a)) => a,
                    Ok(None) => return None,
                    Err(e) => format!("TXT REFUZAT: {}", e),
                })
            }
            // P6-462 (PLAN-OS 2.7 b): the system's copy memory, only with control (it may hold anything the user copied).
            "copiaza" | "lipeste" => {
                if !CONTROL.load(Ordering::Acquire) {
                    return Some(String::from("TXT CONTROL REFUZAT: memoria de copiere merge doar cu control (`control` si `parola <cod>`)"));
                }
                Some(clip_line(cmd, args))
            }
            _ if new || files || matches!(cmd, "tasta" | "text" | "mouse" | "clic" | "atingere") => {
                if !CONTROL.load(Ordering::Acquire) {
                    return Some(String::from("TXT CONTROL REFUZAT: intai `control` si `parola <cod>` (acum doar vedere)"));
                }
                if let Some(why) = busy() {
                    CONTROL.store(false, Ordering::Release);
                    crate::info!("telecomanda: control oprit: {} (raman doar vedere)", why);
                    return Some(format!("TXT CONTROL OPRIT: {} (raman doar vedere)", why));
                }
                if files {
                    return self.swap_line(cmd, l);
                }
                let done = match self.hand.as_mut() {
                    Some(h) if new => h.row(l),
                    _ => input(cmd, args, rest).map(|()| None),
                };
                match done {
                    Ok(answer) => answer,
                    Err(e) => Some(format!("TXT REFUZAT: {}", e)),
                }
            }
            _ => {
                crate::warn!("telecomanda: cerere necunoscuta de la client (ignorata)");
                Some(String::from("TXT REFUZAT: cerere necunoscuta"))
            }
        }
    }

    /// A row about copied text or files from a new page (control already checked). At most one answer.
    fn swap_line(&mut self, cmd: &str, l: &str) -> Option<String> {
        let mut out = Vec::new();
        let done = self.swap.get_or_insert_with(Swap::new).row(l, &mut out);
        if cmd == "capat" {
            self.copied = crate::ui::clip::sets(); // the page's own text is no news for it
        }
        match done {
            Ok(()) => out.pop().and_then(|m| String::from_utf8(m).ok()),
            Err(e) => Some(format!("TXT REFUZAT: {}", e)),
        }
    }

    /// P6-460: `primeste <nume> <octeti> <sha256>`, `bucata <base64>`, `trimite <cale>` (control already checked).
    /// `Ok(None)` = nothing to answer yet (a piece of a file in the middle).
    fn file_line(&mut self, cmd: &str, args: &[&str]) -> Result<Option<String>, String> {
        match (cmd, args) {
            ("primeste", [name, size, sha]) => {
                self.upload = None;
                let name = safe_name(name)?;
                let size = size.parse::<u64>().ok().filter(|n| *n <= FILE_MAX).ok_or_else(|| format!("marimea: un numar de octeti, cel mult {} MiB", FILE_MAX >> 20))?;
                let sha = unhex32(sha).ok_or("sha256: 64 de cifre hexazecimale")?;
                crate::info!("telecomanda: primesc fisierul {} ({} octeti)", name, size);
                self.upload = Some(Upload { name, size: size as usize, sha, data: Vec::with_capacity(size as usize) });
                if size == 0 {
                    return self.finish_upload().map(Some);
                }
                Ok(Some(format!("TXT ASTEPT: {} octeti (`bucata <base64>`)", size)))
            }
            ("bucata", [b64]) => {
                let Some(up) = self.upload.as_mut() else { return Err(String::from("`bucata` fara `primeste` inainte")) };
                let bytes = base64_decode(b64).ok_or_else(|| {
                    String::from("bucata nu e base64")
                });
                let bytes = match bytes {
                    Ok(b) => b,
                    Err(e) => {
                        self.upload = None;
                        return Err(e);
                    }
                };
                if up.data.len() + bytes.len() > up.size {
                    self.upload = None;
                    return Err(String::from("au venit mai multi octeti decat s-a spus; fisierul a fost lasat"));
                }
                up.data.extend_from_slice(&bytes);
                if up.data.len() == up.size { self.finish_upload().map(Some) } else { Ok(None) }
            }
            ("trimite", [path]) => {
                let size = check_out(path)?;
                crate::info!("telecomanda: trimit fisierul {} ({} octeti)", path, size);
                self.outgoing.push(String::from(*path));
                Ok(None)
            }
            _ => Err(String::from("folosire: primeste <nume> <octeti> <sha256> / bucata <base64> / trimite <cale>")),
        }
    }

    /// P6-460: the whole file arrived: SHA-256 checked, written through `<nume>.part` renamed at the end.
    fn finish_upload(&mut self) -> Result<String, String> {
        use cyber_crypto::{Digest, sha2::Sha256};
        let up = self.upload.take().ok_or("niciun fisier in lucru")?;
        let mut sum = [0u8; 32];
        let mut h = Sha256::new();
        h.update(&up.data);
        h.finish_into(&mut sum);
        if sum != up.sha {
            crate::warn!("telecomanda: fisierul {}: SHA-256 diferit, lasat", up.name);
            return Err(format!("{}: SHA-256 diferit (fisierul s-a stricat pe drum); nu s-a scris nimic", up.name));
        }
        let fe = |e: crate::fs::FsError| format!("{}: {}", FILES_IN, e.message());
        crate::fs::create_dirs(FILES_IN).map_err(fe)?;
        let path = format!("{}/{}", FILES_IN, up.name);
        let part = format!("{}.part", path);
        let _ = crate::fs::remove(&part);
        crate::fs::create(&part, crate::fs::Kind::File).map_err(fe)?;
        let mut at = 0usize;
        while at < up.data.len() {
            let end = (at + (1 << 20)).min(up.data.len());
            crate::fs::write(&part, at as u64, &up.data[at..end]).map_err(fe)?;
            at = end;
        }
        let _ = crate::fs::remove(&path);
        crate::fs::rename(&part, &path).map_err(fe)?;
        let _ = crate::fs::flush(FILES_IN);
        crate::info!("telecomanda: fisier primit: {} ({} octeti, SHA-256 verificat)", path, up.size);
        Ok(format!("TXT PRIMIT: {} ({} octeti, SHA-256 verificat)", path, up.size))
    }

    fn ask(&mut self) -> String {
        if CONTROL.load(Ordering::Acquire) {
            return String::from("TXT CONTROL OK: controlul e deja pornit");
        }
        if self.wrong >= CODE_TRIES {
            return format!("TXT CONTROL REFUZAT: {} parole gresite in sesiunea asta (conecteaza-te din nou)", CODE_TRIES);
        }
        if let Some(why) = busy() {
            crate::info!("telecomanda: control cerut, refuzat: {}", why);
            return format!("TXT CONTROL REFUZAT: {} (doar vedere)", why);
        }
        let mut r = [0u8; 8];
        crate::random::fill(&mut r);
        let code = r.map(|b| b'0' + b % 10);
        r.fill(0);
        self.code = Some((code, now_ms() + CODE_MS));
        let text = core::str::from_utf8(&code).unwrap_or("");
        // Only on the screen: `print!` does not go to the log (the reports and the hub never see it).
        crate::print!(
            "\n==== TELECOMANDA: cineva cere controlul tastaturii si al mouse-ului ====\n==== parola unica: {} {}  (valabila {} s; daca nu esti tu, scrie `telecomanda opreste`) ====\n\n",
            &text[..4],
            &text[4..],
            CODE_MS / 1000
        );
        // The desktop covers the console: the password goes into a window of the kernel too (step 4b).
        self.close_window();
        if crate::ui::running() {
            self.window = code_window(&code);
            self.shown_s = CODE_MS / 1000;
        }
        #[cfg(any(feature = "test-telecomanda", feature = "test-telecomanda-reporneste", feature = "test-telecomanda-cec3", feature = "test-telecomanda-intrari", feature = "test-telecomanda-schimb"))]
        crate::info!("test: telecomanda: parola de test {}", text);
        crate::info!("telecomanda: control cerut: parola unica afisata pe ecran (nu si in jurnal)");
        format!("TXT CONTROL: parola unica e pe ecranul OS-ului (valabila {} s): trimite `parola <cod>`", CODE_MS / 1000)
    }

    fn password(&mut self, got: &str) -> String {
        if CONTROL.load(Ordering::Acquire) {
            return String::from("TXT CONTROL OK: controlul e deja pornit");
        }
        let Some((code, until)) = self.code else {
            return String::from("TXT CONTROL REFUZAT: intai `control` (parola apare pe ecranul OS-ului)");
        };
        if now_ms() > until {
            self.code = None;
            return String::from("TXT CONTROL REFUZAT: parola a expirat; cere alta cu `control`");
        }
        let digits: Vec<u8> = got.bytes().filter(|b| !matches!(b, b' ' | b'-' | b'\t')).collect();
        // Every byte compared, whatever the first difference (no timing hint).
        let same = digits.len() == code.len() && digits.iter().zip(code.iter()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0;
        if !same {
            self.wrong += 1;
            crate::warn!("telecomanda: parola de control gresita ({} din {})", self.wrong, CODE_TRIES);
            if self.wrong >= CODE_TRIES {
                self.code = None;
                return format!("TXT CONTROL REFUZAT: {} parole gresite: controlul e blocat in sesiunea asta", CODE_TRIES);
            }
            return format!("TXT CONTROL REFUZAT: parola gresita ({} incercari ramase)", CODE_TRIES - self.wrong);
        }
        self.code = None;
        if let Some(why) = busy() {
            return format!("TXT CONTROL REFUZAT: {} (doar vedere)", why);
        }
        CONTROL.store(true, Ordering::Release);
        crate::warn!("telecomanda: CONTROL PORNIT: tastatura si mouse-ul de la distanta (pana la `vedere` / sfarsitul sesiunii)");
        String::from("TXT CONTROL OK: tastatura si mouse-ul sunt ale tale (`vedere` le da inapoi)")
    }
}

/// Size of the password's window (contents).
const CODE_WIN: (usize, usize) = (420, 120);

/// Step 4b: a small window of the kernel (owner 0) with the one-time password, for when the desktop covers the console.
/// P6-451: an overlay of the window server: always on top, never takes the keys or the clicks of the program in front,
/// no close button, not in screenshots; it closes when the password is no longer alive.
fn code_window(code: &[u8; 8]) -> Option<crate::ui::server::WindowId> {
    let id = crate::ui::create_overlay(0, "Telecomanda: parola unica", CODE_WIN.0, CODE_WIN.1).ok()?;
    draw_code(id, code, CODE_MS / 1000);
    Some(id)
}

/// Draws the password and the seconds it is still good for into its window.
fn draw_code(id: crate::ui::server::WindowId, code: &[u8; 8], left_s: u64) {
    use crate::gfx::canvas::{Canvas, Rect};
    let (w, h) = CODE_WIN;
    let mut c = Canvas::new(w, h, 0x0020_2830);
    let text = core::str::from_utf8(code).unwrap_or("");
    let shown = format!("{} {}", &text[..4], &text[4..]);
    c.text(16, 12, "Cineva cere tastatura si mouse-ul de la distanta.", 0x00FF_D060, 1);
    c.text((w - shown.len() * 18) / 2, 40, &shown, 0x00FF_FFFF, 3);
    let note = format!("mai e valabila {} s; daca nu esti tu: `telecomanda opreste`", left_s);
    c.text(16, 92, &note, 0x00C0_CCD8, 1);
    let _ = crate::ui::present(0, id, c.pixels(), w, Rect::new(0, 0, w, h));
}

/// The key named in a `tasta` message.
fn key_named(name: &str) -> Option<crate::drivers::keyboard::Key> {
    use crate::drivers::keyboard::Key;
    Some(match name {
        "Enter" => Key::Enter,
        "Backspace" => Key::Backspace,
        "Tab" => Key::Tab,
        "Esc" => Key::Escape,
        "Stanga" => Key::Left,
        "Dreapta" => Key::Right,
        "Sus" => Key::Up,
        "Jos" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "Delete" => Key::Delete,
        "F1" => Key::F1,
        "Spatiu" => Key::Char(' '),
        n => {
            let mut c = n.chars();
            match (c.next(), c.next(), c.next(), c.next(), c.next(), c.next()) {
                (Some(ch), None, ..) if !ch.is_control() => Key::Char(ch),
                (Some('C'), Some('t'), Some('r'), Some('l'), Some('-'), Some(l)) if l.is_ascii_lowercase() && c.next().is_none() => {
                    Key::Ctrl(l)
                }
                _ => return None,
            }
        }
    })
}

/// Waits (at most 1 s) until the key queue has room for `n` more keys.
pub(super) fn room_for_keys(n: usize) -> bool {
    let start = now_ms();
    while crate::drivers::keyboard::pending() + n > 60 {
        if now_ms() - start > 1_000 {
            return false;
        }
        sched::sleep_ms(10);
    }
    true
}

/// P6-460: a received file's name: letters, digits, `.`, `_`, `-`, at most 64, not starting with a dot, no secret word.
fn safe_name(name: &str) -> Result<String, String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && !name.ends_with(".part")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if !ok {
        return Err(String::from("numele: litere, cifre, `.`, `_`, `-`, cel mult 64, fara `/` si fara punct la inceput"));
    }
    if is_secret(name) {
        return Err(String::from("numele arata a cheie (cheie, token, permite, parola): nu se primeste prin telecomanda"));
    }
    Ok(String::from(name))
}

pub(super) fn is_secret(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    SECRET_WORDS.iter().any(|w| low.contains(w))
}

/// P6-460: a file that may go out: under one of [`FILES_OUT`], no `..`, no secret word in it, a file, at most
/// [`FILE_MAX`]. `Ok(size)`.
fn check_out(path: &str) -> Result<u64, String> {
    if !FILES_OUT.iter().any(|r| path.starts_with(r)) || path.split('/').any(|p| p == ".." || p == ".") {
        return Err(format!("se trimit doar fisiere din {}", FILES_OUT.join(", ")));
    }
    if is_secret(path) {
        return Err(String::from("fisierul arata a cheie (cheie, token, permite, parola): nu pleaca prin telecomanda"));
    }
    match crate::fs::kind(path) {
        Ok(crate::fs::Kind::File) => {}
        Ok(_) => return Err(format!("{}: nu e un fisier", path)),
        Err(e) => return Err(format!("{}: {}", path, e.message())),
    }
    let size = crate::fs::size(path).map_err(|e| format!("{}: {}", path, e.message()))?;
    if size > FILE_MAX {
        return Err(format!("{}: {} MiB, peste {} MiB", path, size >> 20, FILE_MAX >> 20));
    }
    Ok(size)
}

/// P6-460: a file to the client: `FIS ` + u64 size + SHA-256 (32) + the path, then `FIB ` + u64 offset + bytes, then
/// `TXT TRIMIS`. `Err(None)` = the client is gone; `Err(Some(why))` = refused (nothing sent).
fn send_file(pipe: &mut dyn Pipe, ch: &mut Channel, path: &str) -> Result<usize, Option<String>> {
    use cyber_crypto::{Digest, sha2::Sha256};
    let size = check_out(path).map_err(Some)?;
    let data = crate::fs::read_all(path).map_err(|e| Some(format!("{}: {}", path, e.message())))?;
    if data.len() as u64 != size {
        return Err(Some(format!("{}: s-a schimbat cat il citeam", path)));
    }
    let mut sum = [0u8; 32];
    let mut h = Sha256::new();
    h.update(&data);
    h.finish_into(&mut sum);
    let mut head = Vec::from(&b"FIS "[..]);
    head.extend_from_slice(&size.to_le_bytes());
    head.extend_from_slice(&sum);
    head.extend_from_slice(path.as_bytes());
    let mut sent = send_msg(pipe, ch, &head).ok_or(None)?;
    for (i, piece) in data.chunks(FILE_PIECE).enumerate() {
        let mut body = Vec::with_capacity(12 + piece.len());
        body.extend_from_slice(b"FIB ");
        body.extend_from_slice(&((i * FILE_PIECE) as u64).to_le_bytes());
        body.extend_from_slice(piece);
        sent += send_msg(pipe, ch, &body).ok_or(None)?;
    }
    sent += send_msg(pipe, ch, format!("TXT TRIMIS: {} ({} octeti)", path, size).as_bytes()).ok_or(None)?;
    crate::info!("telecomanda: fisier trimis: {} ({} octeti)", path, size);
    Ok(sent)
}

fn unhex32(s: &str) -> Option<[u8; 32]> {
    let b = s.as_bytes();
    if b.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = (b[2 * i] as char).to_digit(16)?;
        let lo = (b[2 * i + 1] as char).to_digit(16)?;
        out[i] = (hi * 16 + lo) as u8;
    }
    Some(out)
}

/// P6-462: `copiaza` -> `CLP ` + the copy memory's text (UTF-8, as it is); `lipeste <base64>` -> the text into it
/// (at most what fits in one line: ~12 KiB). Control is already checked.
fn clip_line(cmd: &str, args: &[&str]) -> String {
    match (cmd, args) {
        ("copiaza", []) => {
            let text = crate::ui::clip::get();
            if text.is_empty() {
                return String::from("TXT COPIAT: memoria de copiere e goala (Ctrl+C intr-o aplicatie o umple)");
            }
            crate::info!("telecomanda: memoria de copiere trimisa clientului ({} octeti)", text.len());
            format!("CLP {}", String::from_utf8_lossy(&text))
        }
        ("lipeste", [b64]) => match base64_decode(b64) {
            Some(bytes) => match crate::ui::clip::set(&bytes) {
                Ok(()) => {
                    crate::info!("telecomanda: memoria de copiere umpluta de client ({} octeti)", bytes.len());
                    format!("TXT LIPIT: {} octeti in memoria de copiere (Ctrl+V in aplicatii)", bytes.len())
                }
                Err(why) => format!("TXT REFUZAT: {}", why),
            },
            None => String::from("TXT REFUZAT: `lipeste` vrea textul in base64 (RFC 4648)"),
        },
        _ => String::from("TXT REFUZAT: forma: `copiaza` sau `lipeste <base64>`"),
    }
}

/// Standard base64 (RFC 4648, `+/`, `=` padding) to bytes; None for anything else. Our own small decoder.
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.len() % 4 != 0 {
        return None;
    }
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for (q, quad) in b.chunks(4).enumerate() {
        let last = q + 1 == b.len() / 4;
        let pad = quad.iter().rev().take_while(|c| **c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for (i, c) in quad.iter().enumerate() {
            let v = if i >= 4 - pad { 0 } else { val(*c)? };
            n = (n << 6) | v;
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

/// A control message into the kernel's queues (only while control is on).
fn input(cmd: &str, args: &[&str], rest: &str) -> Result<(), String> {
    use crate::drivers::keyboard::{Key, push_key};
    use crate::input::{MouseEvent, push_mouse};
    match (cmd, args) {
        ("tasta", [name]) => {
            let k = key_named(name).ok_or_else(|| format!("tasta necunoscuta: {}", name))?;
            if !room_for_keys(1) {
                return Err(String::from("coada tastaturii e plina"));
            }
            push_key(k);
            Ok(())
        }
        ("text", _) if !rest.is_empty() => {
            if rest.chars().count() > TEXT_MAX {
                return Err(format!("text prea lung (cel mult {} caractere pe mesaj)", TEXT_MAX));
            }
            if rest.chars().any(|c| c.is_control()) {
                return Err(String::from("textul are caractere de control (Enter / Tab merg cu `tasta`)"));
            }
            for (i, c) in rest.chars().enumerate() {
                if i % 16 == 0 && !room_for_keys(16) {
                    return Err(String::from("coada tastaturii e plina"));
                }
                push_key(Key::Char(c));
            }
            Ok(())
        }
        ("mouse", [dx, dy, b]) => {
            let (Ok(dx), Ok(dy), Ok(b)) = (dx.parse::<i16>(), dy.parse::<i16>(), b.parse::<u8>()) else {
                return Err(String::from("folosire: mouse <dx> <dy> <butoane 0-7>"));
            };
            if b > 7 || !(-2000..=2000).contains(&dx) || !(-2000..=2000).contains(&dy) {
                return Err(String::from("mouse: dx, dy intre -2000 si 2000, butoane 0-7"));
            }
            push_mouse(MouseEvent { dx, dy, buttons: b });
            Ok(())
        }
        ("clic" | "atingere", [x, y, rest @ ..]) => {
            let (Ok(x), Ok(y)) = (x.parse::<usize>(), y.parse::<usize>()) else {
                return Err(String::from("folosire: clic <x> <y> [stanga|dreapta]"));
            };
            let button = match (cmd, rest) {
                ("atingere", []) | ("clic", [] | ["stanga"]) => 1u8,
                ("clic", ["dreapta"]) => 2,
                _ => return Err(String::from("folosire: clic <x> <y> [stanga|dreapta] / atingere <x> <y>")),
            };
            let Some(at) = crate::ui::cursor().filter(|_| crate::ui::running()) else {
                return Err(String::from("desktopul nu ruleaza: clicul are nevoie de cursor (merg `tasta` / `text` / `mouse`)"));
            };
            let (w, h) = crate::ui::screen_size().unwrap_or((usize::MAX, usize::MAX));
            let (x, y) = (x.min(w.saturating_sub(1)), y.min(h.saturating_sub(1)));
            let (mut dx, mut dy) = (x as i64 - at.0 as i64, y as i64 - at.1 as i64);
            while dx != 0 || dy != 0 {
                let (sx, sy) = (dx.clamp(-1000, 1000), dy.clamp(-1000, 1000));
                push_mouse(MouseEvent { dx: sx as i16, dy: sy as i16, buttons: 0 });
                dx -= sx;
                dy -= sy;
            }
            push_mouse(MouseEvent { dx: 0, dy: 0, buttons: button });
            push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
            Ok(())
        }
        _ => Err(format!("folosire gresita: {}", cmd)),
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
    use crate::drivers::keyboard::Key;
    assert_eq!(key_named("Enter"), Some(Key::Enter));
    assert_eq!(key_named("a"), Some(Key::Char('a')));
    assert_eq!(key_named("ș"), Some(Key::Char('ș')));
    assert_eq!(key_named("Ctrl-c"), Some(Key::Ctrl('c')));
    assert_eq!(key_named("Ctrl-cc"), None);
    assert_eq!(key_named("Altceva"), None);
    // P6-460 (PLAN-OS 2.7): the files' helpers.
    assert_eq!(base64_decode("TWFu").as_deref(), Some(&b"Man"[..]));
    assert_eq!(base64_decode("TWE=").as_deref(), Some(&b"Ma"[..]));
    assert_eq!(base64_decode("TQ==").as_deref(), Some(&b"M"[..]));
    assert_eq!(base64_decode("").as_deref(), Some(&b""[..]));
    assert!(base64_decode("TQ=").is_none() && base64_decode("T===").is_none() && base64_decode("TQ==TWFu").is_none() && base64_decode("TW!u").is_none(), "telecomanda: base64 stricat");
    assert!(safe_name("raport-1.txt").is_ok() && safe_name("../x").is_err() && safe_name(".ascuns").is_err() && safe_name("a/b").is_err(), "telecomanda: numele");
    assert!(safe_name("telecomanda.cheie").is_err() && safe_name("github.token").is_err() && safe_name("x.part").is_err(), "telecomanda: cheile nu se primesc");
    assert!(check_out("/etc/parola").is_err() && check_out(&format!("{}../telecomanda.cheie", FILES_OUT[0])).is_err() && check_out(&format!("{}permite-test-placa", FILES_OUT[0])).is_err(), "telecomanda: ce nu pleaca");
    assert!(FRAME_MS <= 100 && FRAME_MS >= 66 && FRAME_MS_PACED == 100, "telecomanda: 10-15 cadre pe secunda");
    let mut c = Control::default();
    assert!(c.line("tasta Enter").unwrap().starts_with("TXT CONTROL REFUZAT"), "telecomanda: fara control nu ajung tastele");
    // P6-458: `opreste-antrenarea` only while a board command runs; taken once, cleared when the command ends.
    assert!(c.line("opreste-antrenarea").unwrap().starts_with("TXT REFUZAT: nu ruleaza"), "telecomanda: oprire fara comanda pe placa");
    assert!(!take_training_stop());
    {
        let _b = board_busy();
        assert!(c.line("opreste-antrenarea").unwrap().starts_with("TXT OPRESC"), "telecomanda: oprirea antrenarii refuzata");
        assert!(take_training_stop() && !take_training_stop(), "telecomanda: oprirea se ia o singura data");
        assert!(c.line("opreste-antrenarea").unwrap().starts_with("TXT OPRESC"));
        assert!(c.line("tasta Enter").unwrap().starts_with("TXT CONTROL REFUZAT"), "telecomanda: oprirea nu da controlul");
    }
    assert!(!take_training_stop(), "telecomanda: oprirea ramasa dupa comanda");
    // P6-496: the state for everybody, the restart only with control and a free board.
    let free = c.line("stare").unwrap();
    assert!(free.starts_with("TXT STARE: pornit de ") && free.contains("versiunea ") && !free.contains("comanda pe placa"), "telecomanda: stare: {}", free);
    assert!(c.line("reporneste").unwrap().starts_with("TXT CONTROL REFUZAT") && !c.restart, "telecomanda: repornire fara control");
    {
        let _b = board_busy();
        assert!(c.line("stare").unwrap().contains("ocupat: ruleaza o comanda pe placa video"), "telecomanda: stare cu placa ocupata");
        CONTROL.store(true, Ordering::Release);
        assert!(c.line("reporneste").unwrap().starts_with("TXT REFUZAT: ruleaza") && !c.restart, "telecomanda: repornire cu placa ocupata");
        CONTROL.store(false, Ordering::Release);
    }
    crate::info!("test: telecomanda: stare si reporneste (refuzat fara control sau cu placa ocupata) OK");
    let mut nc = NullCoder::new().expect("telecomanda: codorul fara client");
    let (t1, b1) = nc.frame(&px, w as usize, h as usize);
    let (t2, _) = nc.frame(&px, w as usize, h as usize);
    assert!(t1 > 0 && b1 > 0 && t2 == 0, "telecomanda: codorul fara client ({} placi, {} octeti, apoi {})", t1, b1, t2);
    crate::info!("test: telecomanda: oprirea antrenarii de la distanta si codorul fara client OK");
    assert!(c.line("parola 12345678").unwrap().contains("intai `control`"));
    assert!(!controlling());
    // Step 4b: a live password hides the screen; a dead one does not.
    c.code = Some(([b'1'; 8], now_ms() + 60_000));
    assert!(c.hidden(), "telecomanda: parola vie = ecran ascuns");
    c.code = Some(([b'1'; 8], now_ms().saturating_sub(1)));
    c.tidy();
    assert!(!c.hidden() && c.code.is_none(), "telecomanda: parola expirata = ecranul se vede");
    // The password's window (as with the desktop running): opened by the kernel, closed by `tidy` once the password died.
    let id = code_window(b"12345678").expect("telecomanda: fereastra parolei");
    assert!(crate::ui::has_window(0), "telecomanda: fereastra parolei pe ecran");
    c.window = Some(id);
    c.tidy();
    assert!(c.window.is_none() && !crate::ui::has_window(0), "telecomanda: fereastra parolei inchisa");
    let mut waited = 0;
    while crate::ui::running() && waited < 200 {
        crate::sched::sleep_ms(10);
        waited += 1;
    }
    crate::info!("test: telecomanda: parola ascunde ecranul, fereastra parolei OK");
    crate::info!("test: telecomanda: placile si cheile separate OK");
}

/// P6-451 (C-198 2.5): the one-time password's window with the desktop running, without the network (the network path
/// is the `telecomanda` scenario). Two "programs" (fake owners) have windows; `control` puts the password above them, the
/// focus stays below (a key and a click reach the programs), a window opened or raised later stays under the password,
/// a screenshot leaves it out, the seconds left go down, and the right password closes it.
#[cfg(feature = "test-telecomanda-fereastra")]
pub fn window_self_test() {
    use crate::drivers::keyboard::{Key, push_key};
    use crate::input::{MouseEvent, push_mouse};
    use crate::ui;
    use crate::ui::server::Event;
    const A: u64 = 77;
    const B: u64 = 78;
    let wa = ui::create_window(A, "Aplicatia A", 600, 400).expect("test: fereastra A");
    let wb = ui::create_window(B, "Aplicatia B", 200, 150).expect("test: fereastra B");
    assert!(ui::running(), "test: serverul de ferestre trebuia sa porneasca");
    let mut c = Control::default();
    let answer = c.line("control").unwrap();
    assert!(answer.contains("parola unica e pe ecranul"), "test: `control`: {}", answer);
    assert!(c.window.is_some(), "test: fereastra parolei nu s-a deschis");
    assert_eq!(ui::stack().last(), Some(&(0, true)), "test: parola trebuie sa fie deasupra: {:?}", ui::stack());
    assert_eq!(ui::top_window().map(|t| t.0), Some(B), "test: focusul trebuia sa ramana la B");
    crate::info!("test: telecomanda-fereastra: parola deasupra, focusul ramas la aplicatie");
    // A key typed at the workstation goes to the program in front, not to the password's window.
    push_key(Key::Char('x'));
    match ui::wait_event(B, wb, 3000) {
        Ok(Some(Event::Key(Key::Char('x')))) => {}
        other => panic!("test: tasta trebuia sa ajunga la B: {:?}", other),
    }
    crate::info!("test: telecomanda-fereastra: tasta a ajuns la aplicatie");
    // A click on A raises A, still under the password; A gets the click.
    let (ox, oy) = ui::window_of(A).expect("test: unde e A");
    let (tx, ty) = (ox + 590, oy + 390);
    let (cx, cy) = ui::cursor().expect("test: cursorul");
    let (mut dx, mut dy) = (tx as i64 - cx as i64, ty as i64 - cy as i64);
    while dx != 0 || dy != 0 {
        let (sx, sy) = (dx.clamp(-100, 100), dy.clamp(-100, 100));
        push_mouse(MouseEvent { dx: sx as i16, dy: sy as i16, buttons: 0 });
        dx -= sx;
        dy -= sy;
    }
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 1 });
    push_mouse(MouseEvent { dx: 0, dy: 0, buttons: 0 });
    match ui::wait_event(A, wa, 3000) {
        Ok(Some(Event::Click { x: 590, y: 390, .. })) => {}
        other => panic!("test: clicul trebuia sa ajunga la A: {:?}", other),
    }
    assert_eq!(ui::top_window().map(|t| t.0), Some(A), "test: A trebuia ridicata");
    assert_eq!(ui::stack().last(), Some(&(0, true)), "test: parola trebuie sa ramana deasupra: {:?}", ui::stack());
    // A window opened now also goes under the password.
    let wc = ui::create_window(B, "Aplicatia B, a doua", 160, 100).expect("test: fereastra C");
    assert_eq!(ui::stack().last(), Some(&(0, true)), "test: o fereastra noua trebuie sa intre sub parola: {:?}", ui::stack());
    assert_eq!(ui::top_window().map(|t| t.0), Some(B), "test: fereastra noua ia focusul");
    crate::info!("test: telecomanda-fereastra: clicul si fereastra noua raman sub parola");
    // A screenshot never has the password: the topmost window it finds is the program's (160 x 100 + frame).
    let (w, h, _) = ui::capture(u64::MAX, true).expect("test: captura");
    assert!(w < CODE_WIN.0 && h < CODE_WIN.1 + crate::ui::server::TITLE_H, "test: captura a luat fereastra parolei ({}x{})", w, h);
    crate::info!("test: telecomanda-fereastra: captura nu are parola ({}x{})", w, h);
    // The seconds left go down.
    let first = c.shown_s;
    crate::sched::sleep_ms(2100);
    c.tidy();
    assert!(c.shown_s < first && c.shown_s + 30 > first, "test: numaratoarea: {} apoi {}", first, c.shown_s);
    crate::info!("test: telecomanda-fereastra: numaratoarea {} s -> {} s", first, c.shown_s);
    crate::info!("TELECOMANDA FEREASTRA: captura");
    crate::sched::sleep_ms(1500);
    // The right password: control on, the window closes, the program in front keeps the focus.
    let code = c.code.expect("test: parola vie").0;
    let typed = format!("parola {}", core::str::from_utf8(&code).unwrap());
    assert!(c.line(&typed).unwrap().contains("CONTROL OK"), "test: parola buna refuzata");
    c.tidy();
    assert!(c.window.is_none() && !ui::has_window(0), "test: fereastra parolei trebuia inchisa");
    assert_eq!(ui::top_window().map(|t| t.0), Some(B), "test: focusul dupa parola");
    // P6-462 (PLAN-OS 2.7 b): the copy memory both ways, only with control.
    let before = crate::ui::clip::get();
    let a = c.line("lipeste QnVuYSB6aXVhLCDEg8OuyJnImw==").unwrap();
    assert!(a.starts_with("TXT LIPIT: 19 octeti"), "test: lipeste: {}", a);
    assert_eq!(crate::ui::clip::get(), "Buna ziua, ăîșț".as_bytes(), "test: lipeste: memoria de copiere");
    assert_eq!(c.line("copiaza").unwrap(), "CLP Buna ziua, ăîșț", "test: copiaza");
    assert!(c.line("lipeste nu-e-base64!").unwrap().starts_with("TXT REFUZAT"), "test: lipeste fara base64");
    assert!(c.line("lipeste //79").unwrap().contains("UTF-8"), "test: lipeste non-UTF-8");
    assert!(c.line("vedere").unwrap().contains("VEDERE"));
    assert!(!controlling());
    assert!(c.line("copiaza").unwrap().starts_with("TXT CONTROL REFUZAT") && c.line("lipeste YQ==").unwrap().starts_with("TXT CONTROL REFUZAT"), "test: memoria de copiere fara control");
    assert_eq!(crate::ui::clip::get(), "Buna ziua, ăîșț".as_bytes(), "test: lipeste fara control a schimbat memoria");
    crate::ui::clip::set(&before).expect("test: memoria de copiere la loc");
    crate::info!("test: telecomanda-fereastra: memoria de copiere (copiaza / lipeste) doar cu control OK");
    crate::info!("test: telecomanda-fereastra: parola buna inchide fereastra");
    for (o, id) in [(B, wc), (B, wb), (A, wa)] {
        ui::close_window(o, id).expect("test: inchid fereastra");
    }
    crate::info!("test: telecomanda-fereastra OK");
}
