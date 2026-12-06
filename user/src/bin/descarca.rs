//! `descarca` (P6-TUF-85, coada #84 of the TUF lab): the download accelerator.
//!
//! `descarca <url> [destinatie] [--bucati N] [--sha256 <hex | url>]`
//! The file is cut into 4–8 pieces (fewer for small files) fetched in parallel with HTTP `Range` requests, one connection
//! per piece, never more than 8 connections to the server (one piece = one connection at a time). A server that does not
//! answer `Range` with 206 gets one plain connection. Answers 429 / 503 are respected (`Retry-After`, at most 2 min);
//! nothing tries to get around a server's limits. No splitting over several network links (Adrian, 5 Dec 20:45).
//!
//! Resuming: every piece writes what it receives into a segment file named after its first byte
//! (`<destinatie>.descarc/s<start in hex>.bin`), so a cut (power, network, Esc) loses nothing: the same command later
//! finds the segments (by size, nothing is read again) and asks only for what is missing. `stare.txt` there keeps the
//! address, the size and the server's `ETag` / `Last-Modified`; if the file changed on the server, the old segments are
//! dropped and it starts over. At the end the pieces are joined in order into the destination, with its SHA-256
//! computed on the way: printed always, compared with `--sha256` when given (a mismatch deletes the result).
//!
//! The destination by default: `<acasa>/descarcari/<name from the address>`. Test only: `--test-oprire-dupa N` stops the
//! run after N bytes (a cut on purpose, for the resume test).
//! Ideas (public behaviour only): the segmented downloaders and `curl --range` / `wget -c`; the code is ours.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use cyber_crypto::Digest;
use cyber_crypto::sha2::Sha256;
use cyber_user::https::Tcp;
use cyber_user::net::{TcpStream, parse_ip, resolve};
use cyber_user::{error_text, println, rights, thread};

cyber_user::entry!(main);
cyber_user::heap!(6 * 1024 * 1024);

const MAX_PIECES: usize = 8;
const ATTEMPTS: u32 = 6;
const CHUNK: usize = 64 * 1024;
const THREAD_STACK: usize = 1024 * 1024;

// ---- one HTTP(S) GET, read as a stream ----

struct Url {
    tls: bool,
    host: String,
    port: u16,
    path: String,
}

fn parse_url(u: &str) -> Option<Url> {
    let (tls, rest) = if let Some(r) = u.strip_prefix("https://") {
        (true, r)
    } else {
        (false, u.strip_prefix("http://")?)
    };
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match auth.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (auth, if tls { 443 } else { 80 }),
    };
    // P6-374 (safety): CR / LF or other control characters would add lines to the HTTP request.
    if host.is_empty() || path.contains(' ') || u.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(Url { tls, host: host.to_string(), port, path: path.to_string() })
}

enum Conn<'b> {
    Plain(TcpStream),
    Tls(Tcp, cyber_tls::Tls<'b>),
}

impl Conn<'_> {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        match self {
            Conn::Plain(s) => s.write_all(data).map_err(|e| format!("trimitere: {}", error_text(e))),
            Conn::Tls(io, t) => t.send(io, data).map_err(|e| format!("trimitere: {:?}", e)),
        }
    }
    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        match self {
            Conn::Plain(s) => s.read(buf).map_err(|e| format!("primire: {}", error_text(e))),
            Conn::Tls(io, t) => match t.recv(io, buf) {
                Ok(n) => Ok(n),
                Err(cyber_tls::Error::Io) => Ok(0),
                Err(e) => Err(format!("primire: {:?}", e)),
            },
        }
    }
}

#[derive(Default)]
struct Head {
    status: u16,
    length: Option<u64>,
    /// Content-Range: (first, last, total)
    range: Option<(u64, u64, Option<u64>)>,
    etag: Option<String>,
    modified: Option<String>,
    location: Option<String>,
    retry_after: Option<u64>,
    chunked: bool,
}

fn parse_head(text: &str) -> Option<Head> {
    let mut lines = text.split("\r\n");
    let mut h = Head { status: lines.next()?.split(' ').nth(1)?.parse().ok()?, ..Head::default() };
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "content-length" => h.length = v.parse().ok(),
            "content-range" => {
                // "bytes 100-199/1000" or "bytes 100-199/*"
                let r = v.strip_prefix("bytes ").unwrap_or("");
                let (span, total) = r.split_once('/').unwrap_or((r, "*"));
                if let Some((a, b)) = span.split_once('-')
                    && let (Ok(a), Ok(b)) = (a.parse(), b.parse())
                {
                    h.range = Some((a, b, total.parse().ok()));
                }
            }
            "etag" => h.etag = Some(v.to_string()),
            "last-modified" => h.modified = Some(v.to_string()),
            "location" => h.location = Some(v.to_string()),
            "retry-after" => h.retry_after = v.parse().ok(),
            "transfer-encoding" => h.chunked = v.to_ascii_lowercase().contains("chunked"),
            _ => {}
        }
    }
    Some(h)
}

/// Opens `url` and sends a GET (with `Range: bytes=a-b` when asked); returns the connection, the head and the first
/// bytes of the body already read.
fn get<'b>(url: &Url, range: Option<(u64, u64)>, if_range: Option<&str>, tls_buf: &'b mut [u8]) -> Result<(Conn<'b>, Head, Vec<u8>), String> {
    let mut conn = if url.tls {
        let (io, t) = cyber_user::https::open("descarca", &url.host, url.port, None, tls_buf).ok_or_else(|| format!("nu m-am putut conecta la {}", url.host))?;
        Conn::Tls(io, t)
    } else {
        let ip = match parse_ip(&url.host) {
            Some(ip) => ip,
            None => resolve(&url.host).map_err(|e| format!("{}: {}", url.host, error_text(e)))?,
        };
        Conn::Plain(TcpStream::connect(ip, url.port, 8000).map_err(|e| format!("{}:{}: {}", url.host, url.port, error_text(e)))?)
    };
    let mut extra = String::new();
    if let Some((a, b)) = range {
        extra += &format!("Range: bytes={}-{}\r\n", a, b);
    }
    if let Some(tag) = if_range {
        extra += &format!("If-Range: {}\r\n", tag);
    }
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: CyberUniverse-descarca\r\nAccept-Encoding: identity\r\n{}Connection: close\r\n\r\n",
        url.path, url.host, extra
    );
    conn.send(req.as_bytes())?;
    let mut raw = Vec::new();
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = conn.recv(&mut buf)?;
        if n == 0 {
            return Err(String::from("serverul a inchis inainte de raspuns"));
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = parse_head(&String::from_utf8_lossy(&raw[..end])).ok_or("raspuns HTTP de neinteles")?;
            raw.drain(..end + 4);
            return Ok((conn, head, raw));
        }
        if raw.len() > 64 * 1024 {
            return Err(String::from("antet HTTP prea lung"));
        }
    }
}

fn join_url(base: &Url, loc: &str) -> String {
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return loc.to_string();
    }
    let scheme = if base.tls { "https" } else { "http" };
    let port = if (base.tls && base.port == 443) || (!base.tls && base.port == 80) { String::new() } else { format!(":{}", base.port) };
    if loc.starts_with('/') {
        format!("{}://{}{}{}", scheme, base.host, port, loc)
    } else {
        let dir = base.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        format!("{}://{}{}{}/{}", scheme, base.host, port, dir, loc)
    }
}

// ---- what the server says about the file ----

struct Probe {
    url: String,
    size: Option<u64>,
    ranges: bool,
    etag: Option<String>,
    modified: Option<String>,
}

/// Follows up to 5 redirects with `Range: bytes=0-0` and learns the size, whether pieces work and the validators.
fn probe(start: &str) -> Result<Probe, String> {
    let mut url = start.to_string();
    let mut tls_buf = vec![0u8; cyber_tls::MIN_BUFFER];
    for _ in 0..6 {
        let u = parse_url(&url).ok_or_else(|| format!("adresa de neinteles: {}", url))?;
        let (_conn, h, _) = get(&u, Some((0, 0)), None, &mut tls_buf)?;
        match h.status {
            301 | 302 | 303 | 307 | 308 => {
                url = join_url(&u, h.location.as_deref().ok_or("redirectare fara Location")?);
                // P6-374 (safety): never from HTTPS down to plain HTTP (the file would come unprotected).
                if u.tls && url.starts_with("http://") {
                    return Err(format!("redirectare refuzata: din HTTPS spre HTTP simplu ({})", url));
                }
                continue;
            }
            206 => {
                let size = h.range.and_then(|r| r.2);
                return Ok(Probe { url, size, ranges: size.is_some(), etag: h.etag, modified: h.modified });
            }
            200 => return Ok(Probe { url, size: h.length, ranges: false, etag: h.etag, modified: h.modified }),
            s => return Err(format!("serverul a raspuns {}", s)),
        }
    }
    Err(String::from("prea multe redirectari"))
}

// ---- the pieces ----

struct Job {
    url: String,
    dir: String,
    /// [start, end) of every piece
    pieces: Vec<(u64, u64)>,
    validator: Option<String>,
    ranges: bool,
}

static DONE_BYTES: AtomicU64 = AtomicU64::new(0);
static RUN_BYTES: AtomicU64 = AtomicU64::new(0);
static STOP_AFTER: AtomicU64 = AtomicU64::new(u64::MAX);
static STOP: AtomicBool = AtomicBool::new(false);
static CONNS: AtomicU64 = AtomicU64::new(0);
static MAX_CONNS: AtomicU64 = AtomicU64::new(0);
static JOB: AtomicU64 = AtomicU64::new(0);

fn seg(dir: &str, start: u64) -> String {
    format!("{}/s{:016x}.bin", dir, start)
}

/// How far piece [start, end) is already on disk: follows the segment files by their sizes.
fn covered(dir: &str, start: u64, end: u64) -> u64 {
    let mut at = start;
    while at < end {
        let n = cyber_user::stat(&seg(dir, at));
        if n <= 0 {
            if n == 0 {
                let _ = cyber_user::remove(&seg(dir, at));
            }
            break;
        }
        at += n as u64;
    }
    at.min(end)
}

/// Fetches what is missing of piece `i` (several attempts, each into a new segment). 0 = whole, <0 = gave up.
extern "C" fn worker(i: u64) -> i64 {
    // SAFETY: JOB holds a leaked Box<Job> that lives until the program ends; the threads only read it.
    let job = unsafe { &*(JOB.load(Ordering::SeqCst) as *const Job) };
    let (start, end) = job.pieces[i as usize];
    let url = parse_url(&job.url).expect("adresa verificata");
    let mut tls_buf = vec![0u8; cyber_tls::MIN_BUFFER];
    let mut chunk = vec![0u8; CHUNK];
    let mut tries = 0;
    loop {
        let at = covered(&job.dir, start, end);
        if at >= end {
            return 0;
        }
        if STOP.load(Ordering::SeqCst) {
            return -2;
        }
        if tries >= ATTEMPTS {
            println!("descarca: bucata {}: renunt dupa {} incercari (reia cu aceeasi comanda)", i + 1, ATTEMPTS);
            return -1;
        }
        tries += 1;
        if tries > 1 {
            cyber_user::sleep_ms(1000 << (tries - 2).min(4));
        }
        let range = if job.ranges { Some((at, end - 1)) } else { None };
        let now = CONNS.fetch_add(1, Ordering::SeqCst) + 1;
        MAX_CONNS.fetch_max(now, Ordering::SeqCst);
        let r = fetch_into(&url, range, job, at, end, &mut tls_buf, &mut chunk);
        CONNS.fetch_sub(1, Ordering::SeqCst);
        match r {
            Ok(()) => {}
            Err(Wait(s)) => {
                println!("descarca: bucata {}: serverul cere pauza {} s; astept", i + 1, s);
                cyber_user::sleep_ms(s * 1000);
            }
            Err(Fail(e)) => println!("descarca: bucata {}: {} (incercarea {})", i + 1, e, tries),
            Err(Fatal(e)) => {
                println!("descarca: bucata {}: {}", i + 1, e);
                STOP.store(true, Ordering::SeqCst);
                return -3;
            }
        }
    }
}

enum Problem {
    Wait(u64),
    Fail(String),
    Fatal(String),
}
use Problem::{Fail, Fatal, Wait};

/// One connection: asks for [at, end) and writes what comes into the segment that starts at `at`.
fn fetch_into(url: &Url, range: Option<(u64, u64)>, job: &Job, at: u64, end: u64, tls_buf: &mut [u8], chunk: &mut [u8]) -> Result<(), Problem> {
    let (mut conn, h, first) = get(url, range, job.validator.as_deref(), tls_buf).map_err(Fail)?;
    match h.status {
        206 if range.is_some() => {
            if h.range.map(|r| r.0) != Some(at) {
                return Err(Fatal(String::from("serverul a trimis alta bucata decat cea ceruta")));
            }
        }
        200 if range.is_none() => {}
        200 => return Err(Fatal(String::from("fisierul s-a schimbat pe server (raspuns 200 la If-Range); porneste din nou"))),
        429 | 503 => return Err(Wait(h.retry_after.unwrap_or(30).clamp(1, 120))),
        s => return Err(Fail(format!("raspuns {}", s))),
    }
    if h.chunked {
        return Err(Fatal(String::from("raspuns chunked la o bucata: nesuportat")));
    }
    let path = seg(&job.dir, at);
    let _ = cyber_user::remove(&path);
    if cyber_user::create(&path, false) < 0 {
        return Err(Fatal(format!("nu pot crea {}", path)));
    }
    let fd = cyber_user::open(&path);
    if fd < 0 {
        return Err(Fatal(format!("nu pot deschide {}", path)));
    }
    let want = end - at;
    let mut got = 0u64;
    let mut pending = first;
    let result = loop {
        if !pending.is_empty() {
            let take = (want - got).min(pending.len() as u64) as usize;
            if take > 0 {
                let n = cyber_user::write(fd as u64, &pending[..take]);
                if n != take as i64 {
                    break Err(Fatal(String::from("scriere pe disc esuata (plin?)")));
                }
                got += take as u64;
                DONE_BYTES.fetch_add(take as u64, Ordering::Relaxed);
                let run = RUN_BYTES.fetch_add(take as u64, Ordering::Relaxed) + take as u64;
                if run >= STOP_AFTER.load(Ordering::Relaxed) {
                    STOP.store(true, Ordering::SeqCst);
                }
            }
            pending.clear();
        }
        if got >= want {
            break Ok(());
        }
        if STOP.load(Ordering::SeqCst) {
            break Err(Fail(String::from("oprit")));
        }
        match conn.recv(chunk) {
            Ok(0) => break Err(Fail(format!("conexiune inchisa dupa {} din {} octeti", got, want))),
            Ok(n) => pending.extend_from_slice(&chunk[..n]),
            Err(e) => break Err(Fail(e)),
        }
    };
    cyber_user::close(fd);
    result
}

// ---- the state file ----

fn state_text(p: &Probe, pieces: &[(u64, u64)]) -> String {
    let list: Vec<String> = pieces.iter().map(|(a, b)| format!("{}-{}", a, b)).collect();
    format!(
        "# descarca: starea unei descarcari (P6-TUF-85); se sterge la final\nadresa = {}\nmarime = {}\netag = {}\nmodificat = {}\nbucati = {}\n",
        p.url,
        p.size.map(|s| s.to_string()).unwrap_or_default(),
        p.etag.as_deref().unwrap_or(""),
        p.modified.as_deref().unwrap_or(""),
        list.join(",")
    )
}

fn read_text(path: &str, max: usize) -> Option<String> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = vec![0u8; 4096];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 || out.len() > max {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    String::from_utf8(out).ok()
}

fn write_text(path: &str, text: &str) -> bool {
    let _ = cyber_user::remove(path);
    if cyber_user::create(path, false) < 0 {
        return false;
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return false;
    }
    let ok = cyber_user::write(fd as u64, text.as_bytes()) == text.len() as i64;
    cyber_user::close(fd);
    ok
}

fn value<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()).unwrap_or("")
}

/// The pieces for `size` bytes: 1 for small files, 4 up to 256 MiB, 8 above (or `asked`, 1..8).
fn split(size: u64, asked: Option<usize>) -> Vec<(u64, u64)> {
    let n = match asked {
        Some(n) => n.clamp(1, MAX_PIECES) as u64,
        None if size < 2 << 20 => 1,
        None if size < 256 << 20 => 4,
        None => 8,
    }
    .min(size.max(1));
    let per = size.div_ceil(n);
    (0..n).map(|k| (k * per, ((k + 1) * per).min(size))).filter(|(a, b)| a < b).collect()
}

fn uptime() -> u64 {
    cyber_user::mem_info().map(|m| m.uptime_ms).unwrap_or(0)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

fn name_from(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    let clean: String = last.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
    if clean.is_empty() || clean.starts_with('.') {
        return String::from("descarcat.bin");
    }
    // P6-374: at most 100 characters (FAT names), the extension kept.
    if clean.len() > 100 {
        let ext = clean.rsplit_once('.').map(|(_, e)| e).filter(|e| !e.is_empty() && e.len() <= 10).unwrap_or("");
        let keep = 100 - if ext.is_empty() { 0 } else { ext.len() + 1 };
        let mut short = String::from(&clean[..keep]);
        if !ext.is_empty() {
            short.push('.');
            short.push_str(ext);
        }
        return short;
    }
    clean
}

/// The SHA-256 asked for: 64 hex digits, or the first 64-hex word of a small file at an address.
fn expected_sum(arg: &str) -> Result<String, String> {
    let is_hex = |s: &str| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit());
    if is_hex(arg) {
        return Ok(arg.to_ascii_lowercase());
    }
    let u = parse_url(arg).ok_or("--sha256: nici 64 de cifre hex, nici o adresa")?;
    let mut tls_buf = vec![0u8; cyber_tls::MIN_BUFFER];
    let (mut conn, h, mut body) = get(&u, None, None, &mut tls_buf)?;
    if h.status != 200 {
        return Err(format!("--sha256: {} a raspuns {}", arg, h.status));
    }
    let mut buf = vec![0u8; 4096];
    while body.len() < 64 * 1024 {
        match conn.recv(&mut buf)? {
            0 => break,
            n => body.extend_from_slice(&buf[..n]),
        }
    }
    let text = String::from_utf8_lossy(&body);
    text.split_whitespace().find(|w| is_hex(w)).map(|w| w.to_ascii_lowercase()).ok_or_else(|| format!("--sha256: nicio suma in {}", arg))
}

/// Removes the work folder: its segments, the state file, the folder.
fn clean(segments: &[String], state: &str, dir: &str) {
    for s in segments {
        let _ = cyber_user::remove(s);
    }
    let _ = cyber_user::remove(state);
    let _ = cyber_user::remove(dir);
}

fn main() -> i64 {
    rights::promise(rights::STDIO | rights::RPATH | rights::WPATH | rights::INET);
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let (mut pos, mut asked, mut sum_arg) = (Vec::new(), None, None);
    let mut k = 0;
    while k < args.len() {
        match args[k] {
            "--bucati" => {
                asked = args.get(k + 1).and_then(|v| v.parse::<usize>().ok()).filter(|n| (1..=MAX_PIECES).contains(n));
                if asked.is_none() {
                    println!("descarca: --bucati cere un numar de la 1 la {}", MAX_PIECES);
                    return 1;
                }
                k += 1;
            }
            "--sha256" => {
                sum_arg = args.get(k + 1).copied();
                k += 1;
            }
            "--test-oprire-dupa" => {
                STOP_AFTER.store(args.get(k + 1).and_then(|v| v.parse().ok()).unwrap_or(u64::MAX), Ordering::SeqCst);
                k += 1;
            }
            a => pos.push(a),
        }
        k += 1;
    }
    let Some(&url) = pos.first() else {
        println!("folosire: descarca <adresa> [destinatie] [--bucati 1-8] [--sha256 <hex | adresa>]");
        return 1;
    };
    if parse_url(url).is_none() {
        println!("descarca: doar adrese http:// si https://");
        return 1;
    }
    let dest = match pos.get(1) {
        Some(d) => d.to_string(),
        None => {
            let mut b = [0u8; 64];
            let root = cyber_user::acasa::root(&mut b).to_string();
            let _ = cyber_user::create(&format!("{}/descarcari", root), true);
            format!("{}/descarcari/{}", root, name_from(url))
        }
    };
    if cyber_user::stat(&dest) >= 0 {
        println!("descarca: {} exista deja; alege alta destinatie", dest);
        return 1;
    }
    let want_sum = match sum_arg.map(expected_sum) {
        Some(Err(e)) => {
            println!("descarca: {}", e);
            return 1;
        }
        Some(Ok(s)) => Some(s),
        None => None,
    };
    let p = match probe(url) {
        Ok(p) => p,
        Err(e) => {
            println!("descarca: {}", e);
            return 1;
        }
    };
    let Some(size) = p.size else {
        println!("descarca: serverul nu spune marimea fisierului: refuzat (fara marime nu se pot face bucati si nici relua)");
        return 1;
    };
    let dir = format!("{}.descarc", dest);
    let state_path = format!("{}/stare.txt", dir);
    let mut pieces = split(size, if p.ranges { asked } else { Some(1) });
    // A previous run: the same file on the server (size and validators) = its pieces; otherwise start over.
    if let Some(old) = read_text(&state_path, 64 * 1024) {
        let same = value(&old, "marime") == size.to_string()
            && value(&old, "etag") == p.etag.as_deref().unwrap_or("")
            && value(&old, "modificat") == p.modified.as_deref().unwrap_or("");
        let old_pieces: Vec<(u64, u64)> = value(&old, "bucati")
            .split(',')
            .filter_map(|s| s.split_once('-').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
            .collect();
        if same && !old_pieces.is_empty() && p.ranges {
            pieces = old_pieces;
            let have: u64 = pieces.iter().map(|&(a, b)| covered(&dir, a, b) - a).sum();
            println!("descarca: reiau: am deja {} din {} octeti", have, size);
        } else {
            println!("descarca: fisierul s-a schimbat pe server (sau nu primeste bucati); pornesc de la zero");
            for &(a, b) in &old_pieces {
                let mut at = a;
                while at < b {
                    let n = cyber_user::stat(&seg(&dir, at));
                    let _ = cyber_user::remove(&seg(&dir, at));
                    if n <= 0 {
                        break;
                    }
                    at += n as u64;
                }
            }
        }
    }
    let _ = cyber_user::create(&dir, true);
    if !write_text(&state_path, &state_text(&p, &pieces)) {
        println!("descarca: nu pot scrie in {} (doar citire? mod musafir?)", dir);
        return 1;
    }
    if !p.ranges {
        println!("descarca: serverul nu primeste cereri pe bucati (Range): o singura conexiune");
    }
    println!(
        "descarca: {} ({} octeti) in {} bucati, cel mult {} conexiuni la server -> {}",
        p.url,
        size,
        pieces.len(),
        pieces.len(),
        dest
    );
    let before: u64 = pieces.iter().map(|&(a, b)| covered(&dir, a, b) - a).sum();
    DONE_BYTES.store(before, Ordering::SeqCst);
    let validator = if p.ranges { p.etag.clone().filter(|t| !t.starts_with("W/")).or(p.modified.clone()) } else { None };
    let job = Box::new(Job { url: p.url.clone(), dir: dir.clone(), pieces: pieces.clone(), validator, ranges: p.ranges });
    JOB.store(Box::leak(job) as *const Job as u64, Ordering::SeqCst);
    let t0 = uptime();
    let mut ids = Vec::new();
    for i in 0..pieces.len() {
        let stack = match cyber_user::mem_map(THREAD_STACK) {
            // SAFETY: a fresh region of THREAD_STACK bytes owned by this program, never unmapped while the thread runs.
            Ok(ptr) => unsafe { core::slice::from_raw_parts_mut(ptr, THREAD_STACK) },
            Err(e) => {
                println!("descarca: memorie: {}", error_text(e));
                return 1;
            }
        };
        let id = thread::spawn(worker, i as u64, stack);
        if id < 0 {
            println!("descarca: nu pot porni firul {}: {}", i + 1, error_text(id));
            return 1;
        }
        ids.push(id);
    }
    let results: Vec<i64> = ids.into_iter().map(thread::join).collect();
    let ms = uptime().saturating_sub(t0).max(1);
    let run = RUN_BYTES.load(Ordering::SeqCst);
    println!(
        "descarca: in aceasta rulare {} octeti in {} ms ({} KiB/s); cel mult {} conexiuni deodata",
        run,
        ms,
        run * 1000 / 1024 / ms,
        MAX_CONNS.load(Ordering::SeqCst)
    );
    if results.iter().any(|&r| r != 0) {
        println!("descarca: INTRERUPT: {} din {} octeti pe disc; reia cu aceeasi comanda", DONE_BYTES.load(Ordering::SeqCst), size);
        return 2;
    }
    // Join the pieces in order, with the SHA-256 on the way.
    let tmp = format!("{}.nou", dest);
    let _ = cyber_user::remove(&tmp);
    if cyber_user::create(&tmp, false) < 0 {
        println!("descarca: nu pot crea {}", tmp);
        return 1;
    }
    let out = cyber_user::open(&tmp);
    let mut h = Sha256::new();
    let mut total = 0u64;
    let mut buf = vec![0u8; CHUNK];
    let mut segments = Vec::new();
    for &(a, b) in &pieces {
        let mut at = a;
        while at < b {
            let path = seg(&dir, at);
            let fd = cyber_user::open(&path);
            if fd < 0 {
                break;
            }
            let mut left = b - at;
            let start = at;
            loop {
                let n = cyber_user::read(fd, &mut buf);
                if n <= 0 {
                    break;
                }
                let n = (n as u64).min(left) as usize;
                h.update(&buf[..n]);
                if cyber_user::write(out as u64, &buf[..n]) != n as i64 {
                    println!("descarca: scriere esuata in {} (disc plin?)", tmp);
                    return 1;
                }
                at += n as u64;
                total += n as u64;
                left -= n as u64;
            }
            cyber_user::close(fd);
            segments.push(path);
            if at == start {
                break;
            }
        }
    }
    cyber_user::close(out);
    if total != size {
        println!("descarca: GRESIT: am lipit {} octeti, asteptam {}; segmentele raman, reia comanda", total, size);
        let _ = cyber_user::remove(&tmp);
        return 1;
    }
    let mut digest = [0u8; 32];
    h.finish_into(&mut digest);
    let got = hex(&digest);
    if let Some(w) = &want_sum
        && *w != got
    {
        println!("descarca: GRESIT: SHA-256 {} nu e cel asteptat ({}); fisierul si bucatile sterse", got, w);
        let _ = cyber_user::remove(&tmp);
        clean(&segments, &state_path, &dir);
        return 1;
    }
    if cyber_user::rename(&tmp, &dest) < 0 {
        println!("descarca: nu pot redenumi {} in {}", tmp, dest);
        return 1;
    }
    clean(&segments, &state_path, &dir);
    let _ = cyber_user::sync(&dest);
    println!(
        "descarca: GATA: {} ({} octeti), SHA-256 {}{}",
        dest,
        size,
        got,
        if want_sum.is_some() { " = cel asteptat" } else { " (nicio suma de comparat)" }
    );
    0
}
