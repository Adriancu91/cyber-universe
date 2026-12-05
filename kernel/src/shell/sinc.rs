//! P6-TUF-35 (coada #33 of the TUF lab): the file sync between the OS's folder `/usb/sincron/` and `~/CyberSync/` on
//! TUF. The OS always starts; nothing connects into the OS.
//!
//!   sinc acum         one round now (on a system thread; the result comes on the screen and the serial port)
//!   sinc <minute>     a round every N minutes (1..1440)
//!   sinc opreste      stop the rounds
//!   sinc stare        the last round
//!
//! The panel's server on TUF (`tools/panou/sinc.py`) does the three-way compare (OS, TUF, the base of the last round)
//! and says what to send, what to take and what to delete here (a deletion only after a click in the panel). Every
//! request and answer is sealed with ChaCha20-Poly1305 under its own key (`<hub>/sinc.cheie`, at least 32 bytes, not
//! the panel's keys): body = nonce || ciphertext || tag, plaintext = one JSON header line, "\n", the file bytes;
//! aad = "cyber-sinc-1 <path>" (answers: "cyber-sinc-1 raspuns <path> <hex of the request's nonce>", P6-358: an
//! answer fits only the request it answers, so an old answer sent again by someone on the network is refused); AEAD key = HMAC-SHA-256(file, "cyber-sinc-1
//! cheie"). The address is the panel's (`<hub>/panou.conf`) and must be a home-network one (10/8, 172.16/12,
//! 192.168/16, 100.64/10, 127/8). No round while the board may be busy (`panou::busy`).
//! A file taken from TUF is written as `<name>.sinc-nou`, checked with SHA-256, and only then takes the real name;
//! the version it replaces, and a file deleted here, go to `<stick>/.cos/sinc/` (nothing is lost).
//!
//! Idea: three-way sync against a base as in the public docs of Unison and Syncthing; our own code.

use super::auto;
use crate::fs::{self, Kind};
use alloc::{format, string::{String, ToString}, vec, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use cyber_crypto::{aead, sha2::Sha256, Digest};
use cyber_json::Value;
use crate::sched::Mutex;

pub const FORM: &str = "cyber-sinc-1";
pub const KEY_FILE: &str = "sinc.cheie";
const MIN_KEY: usize = 32;
const MAX_FILES: usize = 2000;
/// The same limit as TUF's side: a bigger file is not taken (P6-358: the plan's limit, now checked here too).
const MAX_FILE: i64 = 64 << 20;
/// The ending of a file being taken (`<name>.sinc-nou`); a leftover of a cut round is removed by the next one.
const TMP_END: &str = ".sinc-nou";
const MAX_ANSWER: usize = 256 * 1024 + 4096;
const CONNECT_MS: u64 = 3_000;
const IO_MS: u64 = 10_000;
const READ_PIECE: usize = 64 * 1024;

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static EVERY_MIN: AtomicU64 = AtomicU64::new(0);
static LAST: Mutex<Option<String>> = Mutex::new(None);

/// The synced folder, the trash, the hub folder (keys, address) and the stick (for `busy`).
#[cfg(feature = "test-sinc")]
mod place {
    pub const ROOT: &str = "/disk/sincron";
    pub const TRASH: &str = "/disk/.cos/sinc";
    pub const HUB: &str = "/etc/hub";
    pub const STICK: &str = "/etc";
}
#[cfg(not(feature = "test-sinc"))]
mod place {
    pub const ROOT: &str = "/usb/sincron";
    pub const TRASH: &str = "/usb/.cos/sinc";
    pub const HUB: &str = "/usb/hub";
    pub const STICK: &str = "/usb";
}
pub use place::ROOT;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

/// The AEAD key made from the bytes of `sinc.cheie`.
pub fn aead_key(raw: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 32];
    cyber_crypto::hmac::hmac::<Sha256>(raw, format!("{} cheie", FORM).as_bytes(), &mut k);
    k
}

/// Seals one header (+ payload) for `aad`.
pub fn seal(key: &[u8; 32], aad: &str, header: &Value, payload: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; 12];
    crate::random::fill(&mut nonce);
    let mut data = header.to_string().into_bytes();
    data.push(b'\n');
    data.extend_from_slice(payload);
    let tag = aead::seal(key, &nonce, aad.as_bytes(), &mut data);
    let mut out = Vec::with_capacity(12 + data.len() + aead::TAG_LEN);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&data);
    out.extend_from_slice(&tag);
    out
}

/// The aad of the answer to `request` (its first 12 bytes are the request's nonce, fresh each time).
pub fn answer_aad(path: &str, request: &[u8]) -> String {
    format!("{} raspuns {} {}", FORM, path, hex(&request[..12.min(request.len())]))
}

/// Opens a sealed answer: the header and the payload.
pub fn unseal(key: &[u8; 32], aad: &str, body: &[u8]) -> Result<(Value, Vec<u8>), String> {
    if body.len() < 12 + aead::TAG_LEN {
        return Err(String::from("raspuns prea scurt"));
    }
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&body[..12]);
    let (mut data, tag) = (body[12..body.len() - aead::TAG_LEN].to_vec(), &body[body.len() - aead::TAG_LEN..]);
    if !aead::open(key, &nonce, aad.as_bytes(), &mut data, tag) {
        return Err(String::from("raspunsul nu are pecetea buna"));
    }
    let nl = data.iter().position(|&b| b == b'\n').ok_or_else(|| String::from("raspuns fara antet"))?;
    let head = core::str::from_utf8(&data[..nl]).map_err(|_| String::from("antet gresit"))?;
    let v = cyber_json::parse(head).map_err(|_| String::from("antet gresit"))?;
    Ok((v, data[nl + 1..].to_vec()))
}

/// A relative path the server may name: no absolute path, no `..`, no `\`, no `.sinc*` or `.cos` part, no part ending
/// in `.sinc-nou` (P6-358: that is the name of a file being taken).
pub fn safe_rel(rel: &str) -> bool {
    !rel.is_empty()
        && rel.len() <= 255
        && !rel.starts_with('/')
        && !rel.contains('\\')
        && !rel.contains('\0')
        && rel.split('/').all(|p| !p.is_empty() && p != "." && p != ".." && !p.starts_with(".sinc") && p != ".cos" && !p.ends_with(TMP_END))
}

/// Only the home network (or QEMU's): 10/8, 172.16/12, 192.168/16, 100.64/10 (Tailscale), 127/8.
pub fn private(ip: crate::net::Ipv4) -> bool {
    ip[0] == 10 || (ip[0] == 172 && (16..32).contains(&ip[1])) || (ip[0] == 192 && ip[1] == 168) || (ip[0] == 100 && (64..128).contains(&ip[1])) || ip[0] == 127
}

/// One `POST <path>` with a binary body (HTTP/1.0: the server closes after the answer).
fn post(ip: crate::net::Ipv4, port: u16, path: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    use crate::net::tcp;
    let c = tcp::connect(ip, port, CONNECT_MS).map_err(|e| String::from(e.message()))?;
    let head = format!(
        "POST {} HTTP/1.0\r\nHost: panou\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
        path,
        body.len()
    );
    let mut sent = tcp::send(c, head.as_bytes(), IO_MS);
    if sent.is_ok() {
        sent = tcp::send(c, body, IO_MS);
    }
    let mut got = Vec::new();
    if sent.is_ok() {
        while got.len() < MAX_ANSWER + 1024 {
            match tcp::recv(c, 16 * 1024, IO_MS) {
                Ok(d) if !d.is_empty() => got.extend_from_slice(&d),
                _ => break,
            }
        }
    }
    tcp::close(c, 1_000);
    sent.map_err(|e| String::from(e.message()))?;
    let end = got.iter().position(|&b| b == b'\n').unwrap_or(got.len());
    let code = String::from_utf8_lossy(&got[..end])
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| String::from("raspuns HTTP fara cod"))?;
    let body = match got.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(i) => got[i + 4..].to_vec(),
        None => Vec::new(),
    };
    Ok((code, body))
}

/// The key and the address, checked.
fn setup() -> Result<([u8; 32], crate::net::Ipv4, u16), String> {
    let d = place::HUB;
    let raw = fs::read_all(&format!("{}/{}", d, KEY_FILE)).map_err(|_| format!("cheia {}/{} lipseste (cel putin {} octeti)", d, KEY_FILE, MIN_KEY))?;
    if raw.len() < MIN_KEY {
        return Err(format!("cheia {}/{} e prea scurta ({} octeti, cel putin {})", d, KEY_FILE, raw.len(), MIN_KEY));
    }
    let conf = fs::read_all(&format!("{}/{}", d, super::panou::CONF_FILE))
        .map_err(|_| format!("{}/{} lipseste (randul `adresa = A.B.C.D:PORT`)", d, super::panou::CONF_FILE))?;
    let (ip, port) = super::panou::parse_conf(&String::from_utf8_lossy(&conf))?;
    if !private(ip) {
        return Err(String::from("adresa panoului nu e din reteaua de acasa: sincronizarea refuza"));
    }
    Ok((aead_key(&raw), ip, port))
}

/// The SHA-256 of a file, read in pieces.
fn sha_file(path: &str, size: u64) -> Result<String, String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; READ_PIECE];
    let mut at = 0u64;
    while at < size {
        let n = fs::read(path, at, &mut buf).map_err(|e| format!("{}: {:?}", path, e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        at += n as u64;
    }
    Ok(hex(&h.finish()))
}

/// Every file under `ROOT` (relative path, size), without `.sinc*` names; a `<name>.sinc-nou` left by a cut round
/// (power, network) is removed here, as the plan says (the real file was never touched).
fn walk(dir: &str, rel: &str, out: &mut Vec<(String, u64)>) {
    let Ok(items) = fs::list(dir) else { return };
    for (name, kind) in items {
        if name.starts_with(".sinc") || name == ".cos" || out.len() > MAX_FILES {
            continue;
        }
        if name.ends_with(TMP_END) && kind != Kind::Dir {
            let _ = fs::remove(&format!("{}/{}", dir, name));
            continue;
        }
        let r = if rel.is_empty() { name.clone() } else { format!("{}/{}", rel, name) };
        let full = format!("{}/{}", dir, name);
        match kind {
            Kind::Dir => walk(&full, &r, out),
            _ => {
                if let Ok(size) = fs::size(&full) {
                    out.push((r, size));
                }
            }
        }
    }
}

/// Makes the folders of `path` (inside `ROOT` or the trash).
fn make_parents(path: &str) {
    let mut cur = String::new();
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    for p in &parts[..parts.len().saturating_sub(1)] {
        cur.push('/');
        cur.push_str(p);
        let _ = fs::create(&cur, Kind::Dir);
    }
}

/// Moves `<ROOT>/<rel>` into the trash (`<TRASH>/<nr>/<rel>`).
fn to_trash(rel: &str, nr: u64) -> Result<(), String> {
    let from = format!("{}/{}", ROOT, rel);
    let mut to = format!("{}/{}/{}", place::TRASH, nr, rel);
    let mut n = 1;
    while fs::kind(&to).is_ok() {
        to = format!("{}/{}/{}.{}", place::TRASH, nr, rel, n);
        n += 1;
    }
    make_parents(&to);
    fs::rename(&from, &to).map_err(|e| format!("cos: {:?}", e))
}

/// What one round did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub sent: usize,
    pub taken: usize,
    pub deleted: usize,
    pub conflicts: i64,
    pub waiting: i64,
    pub skipped: i64,
    pub errors: Vec<String>,
    pub server: String,
}

impl Summary {
    pub fn line(&self) -> String {
        format!(
            "sinc: {} trimise, {} luate, {} sterse aici (in cos), {} conflicte, {} asteapta un clic, {} sarite{}",
            self.sent,
            self.taken,
            self.deleted,
            self.conflicts,
            self.waiting,
            self.skipped,
            if self.errors.is_empty() { String::new() } else { format!("; erori: {}", self.errors.join(", ")) }
        )
    }
}

struct Link {
    key: [u8; 32],
    ip: crate::net::Ipv4,
    port: u16,
    nr: i64,
}

impl Link {
    /// One sealed request -> the sealed answer, opened.
    fn ask(&mut self, op: &str, fields: Vec<(String, Value)>, payload: &[u8]) -> Result<(Value, Vec<u8>), String> {
        let path = format!("/os/sinc/{}", op);
        let mut pairs = vec![(String::from("forma"), Value::str(FORM)), (String::from("op"), Value::str(op))];
        pairs.extend(fields);
        let body = seal(&self.key, &format!("{} {}", FORM, path), &Value::Object(pairs), payload);
        let (code, answer) = post(self.ip, self.port, &path, &body)?;
        if code != 200 {
            return Err(format!("{} {}: {}", op, code, String::from_utf8_lossy(&answer).trim()));
        }
        unseal(&self.key, &answer_aad(&path, &body), &answer)
    }

    fn next(&mut self) -> Value {
        self.nr += 1;
        Value::int(self.nr)
    }
}

fn s(v: &str) -> Value {
    Value::str(v)
}

fn kv(k: &str, v: Value) -> (String, Value) {
    (String::from(k), v)
}

/// One whole round: list, send, take, delete, done. `key_override` only for the test (a wrong key).
pub fn round_with(key_override: Option<[u8; 32]>) -> Result<Summary, String> {
    if let Some(why) = super::panou::busy(place::STICK) {
        return Err(format!("nicio runda acum: {}", why));
    }
    let (key, ip, port) = setup()?;
    let mut link = Link { key: key_override.unwrap_or(key), ip, port, nr: 0 };
    let _ = fs::create(ROOT, Kind::Dir);

    // 1. The list.
    let mut files = Vec::new();
    walk(ROOT, "", &mut files);
    if files.len() > MAX_FILES {
        return Err(format!("peste {} fisiere in {}", MAX_FILES, ROOT));
    }
    let mut listing = Vec::new();
    for (rel, size) in &files {
        let sha = sha_file(&format!("{}/{}", ROOT, rel), *size)?;
        listing.push(Value::Array(vec![s(rel), Value::int(*size as i64), s(&sha)]));
    }
    let (plan, _) = link.ask("lista", vec![kv("fisiere", Value::Array(listing)), kv("ocupat", Value::Null)], &[])?;
    let token = plan.get("runda").and_then(|x| x.as_str()).ok_or("plan fara runda")?.to_string();
    let piece = plan.get("bucata").and_then(|x| x.as_i64()).unwrap_or(256 * 1024).clamp(4096, 256 * 1024) as usize;
    let mut sum = Summary {
        conflicts: plan.get("conflicte").and_then(|x| x.as_i64()).unwrap_or(0),
        waiting: plan.get("asteapta").and_then(|x| x.as_i64()).unwrap_or(0),
        skipped: plan.get("sarite").and_then(|x| x.as_i64()).unwrap_or(0),
        ..Default::default()
    };
    let stamp = crate::time::uptime_ms().unwrap_or(0);
    let strs = |k: &str| -> Vec<String> {
        plan.get(k).and_then(|x| x.as_array()).unwrap_or(&[]).iter().filter_map(|x| x.as_str().map(String::from)).collect()
    };

    // 2. Send.
    for rel in strs("trimite") {
        if !safe_rel(&rel) {
            sum.errors.push(format!("{}: cale gresita", rel));
            continue;
        }
        let path = format!("{}/{}", ROOT, rel);
        let size = fs::size(&path).map_err(|e| format!("{}: {:?}", rel, e))? as usize;
        let mut buf = vec![0u8; piece];
        let mut at = 0usize;
        loop {
            let want = piece.min(size - at);
            let mut got = 0;
            while got < want {
                let n = fs::read(&path, (at + got) as u64, &mut buf[got..want]).map_err(|e| format!("{}: {:?}", rel, e))?;
                if n == 0 {
                    break;
                }
                got += n;
            }
            let nr = link.next();
            let (h, _) = link.ask("trimite", vec![kv("runda", s(&token)), kv("nr", nr), kv("cale", s(&rel)), kv("de_la", Value::int(at as i64))], &buf[..got])?;
            at += got;
            if h.get("gata").and_then(|x| x.as_bool()) == Some(true) {
                sum.sent += 1;
                break;
            }
            if got == 0 || at >= size {
                sum.errors.push(format!("{}: serverul nu a terminat fisierul", rel));
                break;
            }
        }
    }

    // 3. Take.
    let mut took = Vec::new();
    for item in plan.get("ia").and_then(|x| x.as_array()).unwrap_or(&[]) {
        let (Some(rel), Some(size), Some(want)) = (item.at(0).and_then(|x| x.as_str()), item.at(1).and_then(|x| x.as_i64()), item.at(2).and_then(|x| x.as_str())) else {
            continue;
        };
        if !safe_rel(rel) || size < 0 {
            sum.errors.push(format!("{}: cale gresita", rel));
            continue;
        }
        if size > MAX_FILE {
            sum.errors.push(format!("{}: peste 64 MiB, sarit", rel));
            continue;
        }
        let real = format!("{}/{}", ROOT, rel);
        let tmp = format!("{}{}", real, TMP_END);
        make_parents(&real);
        let _ = fs::remove(&tmp);
        fs::create(&tmp, Kind::File).map_err(|e| format!("{}: {:?}", rel, e))?;
        let mut h = Sha256::new();
        let mut at = 0i64;
        while at < size {
            let nr = link.next();
            let (_, data) = link.ask("ia", vec![kv("runda", s(&token)), kv("nr", nr), kv("cale", s(rel)), kv("de_la", Value::int(at))], &[])?;
            if data.is_empty() {
                break;
            }
            fs::write(&tmp, at as u64, &data).map_err(|e| format!("{}: {:?}", rel, e))?;
            h.update(&data);
            at += data.len() as i64;
        }
        if at != size || hex(&h.finish()) != want {
            let _ = fs::remove(&tmp);
            sum.errors.push(format!("{}: suma SHA-256 gresita", rel));
            continue;
        }
        if fs::kind(&real).is_ok() {
            to_trash(rel, stamp)?;
        }
        fs::rename(&tmp, &real).map_err(|e| format!("{}: {:?}", rel, e))?;
        took.push(Value::Array(vec![s(rel), s(want)]));
        sum.taken += 1;
    }

    // 4. Delete here (clicked in the panel): into the trash.
    let mut gone = Vec::new();
    for rel in strs("sterge") {
        if safe_rel(&rel) && fs::kind(&format!("{}/{}", ROOT, rel)).is_ok() && to_trash(&rel, stamp).is_ok() {
            gone.push(s(&rel));
            sum.deleted += 1;
        }
    }
    let _ = fs::flush(ROOT);

    // 5. Done: the base moves on TUF.
    let errors: Vec<Value> = sum.errors.iter().map(|e| {
        let (a, b) = e.split_once(": ").unwrap_or((e.as_str(), ""));
        Value::Array(vec![s(a), s(b)])
    }).collect();
    let nr = link.next();
    let (h, _) = link.ask("gata", vec![kv("runda", s(&token)), kv("nr", nr), kv("luate", Value::Array(took)), kv("sterse", Value::Array(gone)), kv("erori", Value::Array(errors))], &[])?;
    sum.server = h.get("rezumat").and_then(|x| x.as_str()).unwrap_or("").to_string();
    Ok(sum)
}

pub fn round() -> Result<Summary, String> {
    round_with(None)
}

fn run_once() -> String {
    let line = match round() {
        Ok(s) => s.line(),
        Err(why) => format!("sinc: runda oprita: {}", why),
    };
    *LAST.lock() = Some(line.clone());
    line
}

fn thread() {
    loop {
        auto::say(&format!("{}\n", run_once()));
        let every = EVERY_MIN.load(Ordering::Relaxed);
        if every == 0 || STOP.load(Ordering::Acquire) {
            break;
        }
        let until = crate::time::uptime_ms().unwrap_or(0) + every * 60_000;
        while crate::time::uptime_ms().unwrap_or(until) < until {
            if STOP.load(Ordering::Acquire) {
                break;
            }
            crate::sched::sleep_ms(1_000);
        }
        if STOP.load(Ordering::Acquire) {
            break;
        }
    }
    RUNNING.store(false, Ordering::Release);
}

fn start(every_min: u64) -> String {
    if let Err(why) = setup() {
        super::LAST_EXIT.store(1, Ordering::Relaxed);
        return format!("sinc: {}\n", why);
    }
    if RUNNING.swap(true, Ordering::Acquire) {
        return String::from("sinc: o runda ruleaza deja (`sinc opreste`)\n");
    }
    STOP.store(false, Ordering::Release);
    EVERY_MIN.store(every_min, Ordering::Relaxed);
    crate::sched::spawn_system(thread);
    if every_min == 0 {
        format!("sinc: o runda acum ({} <-> ~/CyberSync pe TUF)\n", ROOT)
    } else {
        format!("sinc: o runda la fiecare {} min ({} <-> ~/CyberSync pe TUF; `sinc opreste`)\n", every_min, ROOT)
    }
}

/// `sinc …` in the shell.
pub fn command(args: &[&str]) -> String {
    match args {
        ["acum"] => start(0),
        ["opreste"] => {
            if RUNNING.load(Ordering::Acquire) {
                STOP.store(true, Ordering::Release);
                String::from("sinc: rundele se opresc\n")
            } else {
                String::from("sinc: nicio runda nu ruleaza\n")
            }
        }
        ["stare"] => format!(
            "sinc: {}; ultima runda: {}\n",
            if RUNNING.load(Ordering::Acquire) { "pornita" } else { "oprita" },
            LAST.lock().clone().unwrap_or_else(|| String::from("niciuna"))
        ),
        [m] if m.parse::<u64>().is_ok_and(|m| (1..=1440).contains(&m)) => start(m.parse().unwrap_or(0)),
        _ => format!(
            "folosire: sinc acum | sinc <minute 1-1440> | sinc opreste | sinc stare   ({} <-> ~/CyberSync pe TUF; cheia {}/{})\n",
            ROOT, place::HUB, KEY_FILE
        ),
    }
}

/// QEMU test (scenario `sinc`): against `panou.py --test-sinc` (tools/before-sinc.sh made TUF's folder and base).
#[cfg(feature = "test-sinc")]
pub fn self_test() {
    use crate::info;
    let put = |path: &str, data: &[u8]| {
        make_parents(path);
        let _ = fs::remove(path);
        fs::create(path, Kind::File).expect("test: fisier");
        fs::write(path, 0, data).expect("test: fisier");
    };
    let read = |rel: &str| fs::read_all(&format!("{}/{}", ROOT, rel)).ok();

    // The pieces that need no server.
    assert!(safe_rel("dosar/a.txt") && !safe_rel("../a") && !safe_rel("/etc/x") && !safe_rel("a/.sinc-nou") && !safe_rel("a\\b") && !safe_rel("a//b"));
    assert!(!safe_rel("a.txt.sinc-nou") && !safe_rel("d/b.sinc-nou"), "test: un fisier in lucru nu e o cale buna");
    let c = crate::proc::rights::canonical(&format!("{}/{}", place::HUB, KEY_FILE)).expect("test: cale");
    assert!(crate::proc::rights::is_kernel_only(&c), "test: sinc.cheie trebuie sa fie doar a nucleului");
    assert!(private([10, 0, 2, 2]) && private([192, 168, 1, 5]) && private([100, 100, 1, 1]) && !private([8, 8, 8, 8]) && !private([172, 32, 0, 1]));
    let k = aead_key(b"cheie-de-test-sincronizare-cyber-universe-0123456789");
    let sealed = seal(&k, "x", &Value::object([("a", Value::int(1))]), b"date");
    let (h, p) = unseal(&k, "x", &sealed).expect("test: pecete");
    assert!(h.get("a").and_then(|x| x.as_i64()) == Some(1) && p == b"date");
    assert!(unseal(&k, "y", &sealed).is_err(), "test: alt aad trebuia refuzat");
    let req = seal(&k, "/os/sinc/ia", &Value::Null, b"");
    assert!(answer_aad("/os/sinc/ia", &req) != answer_aad("/os/sinc/ia", &seal(&k, "/os/sinc/ia", &Value::Null, b"")), "test: raspunsul nu e legat de cerere");
    let r = command(&["acum"]);
    assert!(r.contains("lipseste"), "test: fara cheie: {}", r);
    info!("test: sinc: cai, adrese, pecete, fara cheie OK");

    // The key and the address of the test server (10.0.2.2 = TUF for the guest).
    put(&format!("{}/{}", place::HUB, KEY_FILE), b"cheie-de-test-sincronizare-cyber-universe-0123456789");
    put(&format!("{}/{}", place::HUB, super::panou::CONF_FILE), b"adresa = 10.0.2.2:18461\n");
    // The OS's folder: see tools/before-sinc.sh for TUF's half and the base.
    put(&format!("{}/din-os.txt", ROOT), b"salut de pe OS");
    put(&format!("{}/ambele.txt", ROOT), b"versiunea OS");
    put(&format!("{}/schimbat-tuf.txt", ROOT), b"vechi");
    put(&format!("{}/dosar/adanc.txt", ROOT), b"un fisier intr-un dosar");
    put(&format!("{}/mare.bin", ROOT), &vec![7u8; 70 * 1024]);
    let big: Vec<u8> = (0..300 * 1024u32).map(|i| (i * 31 % 251) as u8).collect();
    put(&format!("{}/schimbat.bin", ROOT), &big[..60 * 1024]);
    // A file being taken when the last round was cut: removed, never sent.
    put(&format!("{}/dosar/rest.txt{}", ROOT, TMP_END), b"jumatate");

    // The board busy: no round.
    put("/etc/laborator-ocupat.txt", b"OCUPAT: test\n");
    assert!(round().is_err_and(|e| e.contains("placa e ocupata")), "test: ocupat");
    let _ = fs::remove("/etc/laborator-ocupat.txt");

    // A wrong key: the server refuses (403) and nothing moves.
    let bad = round_with(Some(aead_key(b"o-alta-cheie-o-alta-cheie-o-alta-cheie-1234")));
    assert!(bad.as_ref().is_err_and(|e| e.contains("lista 403")), "test: cheie gresita: {:?}", bad);
    info!("test: sinc: ocupat si cheie gresita refuzate");

    // Round 1.
    let r = round().expect("test: runda 1");
    info!("{}", r.line());
    assert_eq!((r.sent, r.taken, r.deleted, r.conflicts, r.waiting, r.skipped), (3, 2, 0, 1, 1, 1), "test: runda 1: {:?}", r);
    assert_eq!(read("din-tuf.txt").as_deref(), Some(&b"salut de pe TUF"[..]));
    assert_eq!(read("schimbat-tuf.txt").as_deref(), Some(&b"nou de pe TUF"[..]));
    assert_eq!(read("ambele.txt").as_deref(), Some(&b"versiunea OS"[..]), "test: conflictul nu suprascrie");
    assert!(fs::kind("/disk/.cos/sinc").is_ok(), "test: versiunea veche in cos");
    assert!(fs::kind(&format!("{}/schimbat-tuf.txt.sinc-nou", ROOT)).is_err(), "test: fisierul temporar a ramas");
    assert!(fs::kind(&format!("{}/dosar/rest.txt{}", ROOT, TMP_END)).is_err(), "test: restul rundei taiate a ramas");
    info!("test: sinc: runda 1: 3 trimise, 2 luate, conflictul neatins, stergerea asteapta, cel mare sarit OK");

    // Round 2: nothing moves.
    let r = round().expect("test: runda 2");
    assert_eq!((r.sent, r.taken, r.deleted), (0, 0, 0), "test: runda 2: {:?}", r);
    // A file changed on the OS goes again (the pieces of 256 KiB are tested in tools/panou/test_sinc.py).
    put(&format!("{}/schimbat.bin", ROOT), &big[..63 * 1024]);
    let r = round().expect("test: runda 3");
    assert_eq!((r.sent, r.taken), (1, 0), "test: runda 3: {:?}", r);
    info!("test: sinc: runda 2 nimic de mutat, runda 3 un fisier schimbat OK");
    let r = command(&["stare"]);
    assert!(r.contains("oprita"), "test: stare: {}", r);
    info!("test: sinc: gata");
}
