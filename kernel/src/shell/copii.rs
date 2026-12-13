//! P6-TUF-41 (coada #39 of the TUF lab): backups. Step 1: whole copies on the stick, encrypted, checked after writing,
//! kept 7 + one a week for 4 weeks, put back whole or one file (what is replaced goes to the trash first).
//!
//!   copii                      the list of copies on the stick
//!   copii acum                 one copy now
//!   copii verifica <copie>     reads a copy back and checks every file against its table of contents
//!   copii pune-la-loc <copie> [fisier]   puts back all files, or one (the old one goes to /usb/.cos/copii/<ora>/)
//!   copii cheie                makes the copies' key (`hub/copii.cheie`) when there is none
//!
//! A copy (`/usb/copii/copie-AAAALLZZ-HHMMSS.cc`, docs/plans/P6-TUF-41.md) is a ustar archive encrypted with
//! ChaCha20-Poly1305 in pieces of 256 KiB: a header of 32 bytes ("CYBCOPI1", version, piece size, 16 random bytes),
//! then the pieces, each followed by its 16-byte tag. The key of a copy is HMAC-SHA-256(copii.cheie, "cyber-copii-1
//! cheie" | the 16 random bytes); the nonce of piece n is 4 zero bytes and n (u64, big end); the associated data is the
//! header and one byte, 1 for the last piece (so a cut copy is refused). Inside: `CUPRINS.txt` first (SHA-256, size,
//! name of every file, then the sum of those lines), the files, `GATA.txt` last. `tools/copii-deschide.py` opens one
//! on any computer that has the key.
//!
//! The key: from the vault while it is open (`/usb/hub/copii.cheie` as a secret), else the file `/usb/hub/copii.cheie`.
//! Never copied (centre, 5 Dec 15:13): the folder `firmware/`, `claude.cheie*`, `github.token`, `cyber.rw`, `*.cheie`.
//! Inspiration (ideas only): the rotation and the "verify after writing" of common backup tools; ustar from POSIX.

use crate::fs::{self, tar};
use alloc::{format, string::{String, ToString}, vec, vec::Vec};
use core::cell::{Cell, RefCell};
use cyber_crypto::{sha2::Sha256, Digest};

/// The stick (the FAT32 test disk in QEMU).
pub fn root() -> &'static str {
    #[cfg(feature = "test-copii")]
    return "/disk";
    #[cfg(not(feature = "test-copii"))]
    return "/usb";
}

const MAGIC: &[u8; 8] = b"CYBCOPI1";
const VERSION: u32 = 1;
const HEADER: usize = 32;
/// The size of a piece (plain text).
pub const PIECE: usize = 256 * 1024;
const TAG: usize = 16;
/// Free space kept on the stick after a copy (1 MiB on the 40 MiB QEMU test disk).
#[cfg(not(feature = "test-copii"))]
pub const RESERVE: u64 = 64 * 1024 * 1024;
#[cfg(feature = "test-copii")]
pub const RESERVE: u64 = 1024 * 1024;
const KEY_NAME: &str = "copii.cheie";
const MIN_KEY: usize = 32;
const EXT: &str = ".cc";

fn copies_dir() -> String {
    format!("{}/copii", root())
}
fn key_path() -> String {
    format!("{}/hub/{}", root(), KEY_NAME)
}

/// The settings (`/usb/config/copii.toml`): which folders of the stick, the vault too, how many to keep, how often.
#[derive(Debug, PartialEq)]
pub struct Conf {
    pub dirs: Vec<String>,
    pub vault: bool,
    pub keep: usize,
    pub weeks: usize,
    /// Hours between two scheduled copies.
    pub hours: u64,
    /// Whether each copy goes to TUF too (step 3; needs `hub/panou.conf`).
    pub tuf: bool,
}

impl Default for Conf {
    fn default() -> Self {
        // P6-TUF-60 (centre, 5 Dec 18:34): the agenda too (its file is already encrypted; its key stays in the vault).
        Conf { dirs: vec![String::from("documente"), String::from("config"), String::from("sincron"), String::from("agenda")], vault: true, keep: 7, weeks: 4, hours: 24, tuf: true }
    }
}

/// Reads `dosare = "documente, config"`, `seif = "da"|"nu"`, `pastreaza = 7`, `saptamani = 4`; other lines ignored.
pub fn parse_conf(text: &str) -> Conf {
    let mut c = Conf::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().trim_matches('"').trim();
        match k.trim() {
            "dosare" => {
                c.dirs = v
                    .split(',')
                    .map(|d| d.trim().trim_matches('/').to_string())
                    .filter(|d| !d.is_empty() && safe_rel(d))
                    .collect()
            }
            "seif" => c.vault = v != "nu",
            "pastreaza" => c.keep = v.parse().unwrap_or(c.keep).clamp(1, 100),
            "saptamani" => c.weeks = v.parse().unwrap_or(c.weeks).min(52),
            "tuf" => c.tuf = v != "nu",
            "ore" => c.hours = v.parse().unwrap_or(c.hours).clamp(1, 24 * 30),
            _ => {}
        }
    }
    c
}

/// P6-TUF-64: the hours between two scheduled copies, for the list of scheduled tasks.
pub fn hours() -> u64 {
    conf().hours
}

fn conf() -> Conf {
    fs::read_all(&format!("{}/config/copii.toml", root())).map(|t| parse_conf(&String::from_utf8_lossy(&t))).unwrap_or_default()
}

/// A path inside the stick: relative, no `..`, no empty parts, no control characters.
pub fn safe_rel(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..") && !p.chars().any(|c| c.is_control())
}

/// The black list (centre, 5 Dec 15:13): never in a copy, whatever the settings say. P6-360 (OS check): also every
/// secret the kernel hides from programs (`claude.key` too) and the whole hub folder: it holds the keys, the switches
/// and the journals of numbers of the signed commands; putting an old journal back would let old commands be sent again.
pub fn excluded(rel: &str) -> bool {
    use crate::proc::rights::{KERNEL_ONLY_NAMES, SECRET_NAMES};
    let lower = rel.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or("");
    let first = lower.split('/').next();
    lower.split('/').any(|c| c == "firmware")
        || name.starts_with("claude.cheie")
        || name == "github.token"
        || name == "cyber.rw"
        || name.ends_with(".cheie")
        || SECRET_NAMES.contains(&name)
        || KERNEL_ONLY_NAMES.contains(&name)
        || first == Some("copii")
        || first == Some(".cos")
        || first == Some("hub")
}

/// The copies' key, or why there is none.
fn key() -> Result<Vec<u8>, String> {
    let path = key_path();
    let k = crate::seif::get(&path).or_else(|| fs::read_all(&path).ok()).ok_or_else(|| format!("lipseste cheia copiilor ({}; o face `copii cheie`)", path))?;
    if k.len() < MIN_KEY {
        return Err(format!("cheia copiilor e prea scurta ({} octeti, cel putin {})", k.len(), MIN_KEY));
    }
    Ok(k)
}

fn copy_key(master: &[u8], salt: &[u8]) -> [u8; 32] {
    let mut text = Vec::from(&b"cyber-copii-1 cheie"[..]);
    text.extend_from_slice(salt);
    let mut out = [0u8; 32];
    cyber_crypto::hmac::hmac::<Sha256>(master, &text, &mut out);
    out
}

fn nonce(n: u64) -> [u8; 12] {
    let mut v = [0u8; 12];
    v[4..].copy_from_slice(&n.to_be_bytes());
    v
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

/// Writes a copy piece by piece (never the whole archive in memory).
pub struct Sealer {
    path: String,
    key: [u8; 32],
    header: [u8; HEADER],
    buf: Vec<u8>,
    n: u64,
    at: u64,
}

impl Sealer {
    pub fn new(path: &str, master: &[u8]) -> Result<Sealer, String> {
        let mut header = [0u8; HEADER];
        header[..8].copy_from_slice(MAGIC);
        header[8..12].copy_from_slice(&VERSION.to_be_bytes());
        header[12..16].copy_from_slice(&(PIECE as u32).to_be_bytes());
        crate::random::fill(&mut header[16..32]);
        let _ = fs::remove(path);
        fs::create(path, fs::Kind::File).map_err(|e| format!("{}: {}", path, e.message()))?;
        let mut s = Sealer { path: String::from(path), key: copy_key(master, &header[16..32]), header, buf: Vec::with_capacity(PIECE + TAG), n: 0, at: 0 };
        s.write(&header)?;
        Ok(s)
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        let n = fs::write(&self.path, self.at, data).map_err(|e| format!("{}: {}", self.path, e.message()))?;
        if n != data.len() {
            return Err(format!("{}: scriere scurta ({} din {} octeti; disc plin?)", self.path, n, data.len()));
        }
        self.at += n as u64;
        Ok(())
    }

    fn seal(&mut self, last: bool) -> Result<(), String> {
        let mut aad = [0u8; HEADER + 1];
        aad[..HEADER].copy_from_slice(&self.header);
        aad[HEADER] = last as u8;
        let mut piece = core::mem::take(&mut self.buf);
        let tag = cyber_crypto::aead::seal(&self.key, &nonce(self.n), &aad, &mut piece);
        piece.extend_from_slice(&tag);
        let r = self.write(&piece);
        piece.clear();
        self.buf = piece;
        self.n += 1;
        r
    }

    pub fn push(&mut self, mut data: &[u8]) -> Result<(), String> {
        while !data.is_empty() {
            if self.buf.len() == PIECE {
                self.seal(false)?;
            }
            let k = (PIECE - self.buf.len()).min(data.len());
            self.buf.extend_from_slice(&data[..k]);
            data = &data[k..];
        }
        Ok(())
    }

    /// The last piece; the size of the file.
    pub fn finish(mut self) -> Result<u64, String> {
        self.seal(true)?;
        let _ = fs::flush(&self.path);
        Ok(self.at)
    }
}

/// Decrypts the copy at `path` piece by piece, giving each plain piece to `f`.
pub fn open_pieces(path: &str, master: &[u8], f: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
    let size = fs::size(path).map_err(|e| format!("{}: {}", path, e.message()))?;
    let mut header = [0u8; HEADER];
    if size < (HEADER + TAG) as u64 || fs::read(path, 0, &mut header).ok() != Some(HEADER) || &header[..8] != MAGIC {
        return Err(format!("{}: nu e o copie Cyber (antet gresit)", path));
    }
    if u32::from_be_bytes(header[8..12].try_into().unwrap()) != VERSION || u32::from_be_bytes(header[12..16].try_into().unwrap()) as usize != PIECE {
        return Err(format!("{}: versiune necunoscuta", path));
    }
    let key = copy_key(master, &header[16..32]);
    let mut at = HEADER as u64;
    let mut n = 0u64;
    let mut buf = vec![0u8; PIECE + TAG];
    while at < size {
        let len = ((size - at) as usize).min(PIECE + TAG);
        if len < TAG {
            return Err(format!("{}: bucata {} trunchiata", path, n));
        }
        let got = fs::read(path, at, &mut buf[..len]).map_err(|e| format!("{}: {}", path, e.message()))?;
        if got != len {
            return Err(format!("{}: citire scurta la bucata {}", path, n));
        }
        let last = at + len as u64 == size;
        let mut aad = [0u8; HEADER + 1];
        aad[..HEADER].copy_from_slice(&header);
        aad[HEADER] = last as u8;
        let (data, tag) = buf[..len].split_at_mut(len - TAG);
        if !cyber_crypto::aead::open(&key, &nonce(n), &aad, data, tag) {
            return Err(format!("{}: bucata {} nu se verifica (cheie gresita sau copie stricata)", path, n));
        }
        f(data)?;
        at += len as u64;
        n += 1;
    }
    Ok(())
}

/// The files of a copy: (path inside the stick, size), in the order they go in.
pub fn collect(c: &Conf) -> (Vec<(String, u64)>, Vec<String>) {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    let mut stack: Vec<String> = c.dirs.iter().rev().cloned().collect();
    while let Some(rel) = stack.pop() {
        let full = format!("{}/{}", root(), rel);
        let Ok(mut items) = fs::list(&full) else { continue };
        items.sort_by(|a, b| a.0.cmp(&b.0));
        let mut dirs = Vec::new();
        for (name, kind) in items {
            let r = format!("{}/{}", rel, name);
            if !safe_rel(&r) || excluded(&r) {
                skipped.push(r);
                continue;
            }
            match kind {
                fs::Kind::Dir => dirs.push(r),
                fs::Kind::File => out.push((r.clone(), fs::size(&format!("{}/{}", root(), r)).unwrap_or(0))),
            }
        }
        stack.extend(dirs.into_iter().rev());
    }
    if c.vault && fs::kind(&format!("{}/seif.cus", root())).is_ok() {
        out.push((String::from("seif.cus"), fs::size(&format!("{}/seif.cus", root())).unwrap_or(0)));
    }
    (out, skipped)
}

/// SHA-256 of a file, read 64 KiB at a time.
fn hash_file(path: &str, size: u64, mut also: impl FnMut(&[u8]) -> Result<(), String>) -> Result<[u8; 32], String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut at = 0u64;
    while at < size {
        let want = ((size - at) as usize).min(buf.len());
        let n = fs::read(path, at, &mut buf[..want]).map_err(|e| format!("{}: {}", path, e.message()))?;
        if n == 0 {
            return Err(format!("{}: s-a scurtat in timpul copiei", path));
        }
        h.update(&buf[..n]);
        also(&buf[..n])?;
        at += n as u64;
    }
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok(d)
}

/// The table of contents: one line per file, then the sum of those lines.
fn contents(name: &str, files: &[(String, u64, [u8; 32])]) -> String {
    let mut body = format!("# cyber-copii-1 cuprins\n# copie: {}\n", name);
    for (p, size, sum) in files {
        body.push_str(&format!("{} {} {}\n", hex(sum), size, p));
    }
    let total = hex(&Sha256::digest(body.as_bytes()));
    body.push_str(&format!("# suma: {}\n", total));
    body
}

/// Reads a table of contents back: the lines (sum, size, path), if its own sum is right.
pub fn parse_contents(text: &str) -> Result<Vec<(String, u64, String)>, String> {
    let at = text.rfind("# suma: ").ok_or("CUPRINS.txt fara suma")?;
    let (body, tail) = text.split_at(at);
    if tail.trim_end().trim_start_matches("# suma: ") != hex(&Sha256::digest(body.as_bytes())) {
        return Err(String::from("CUPRINS.txt: suma lui nu se potriveste"));
    }
    let mut out = Vec::new();
    for l in body.lines().filter(|l| !l.starts_with('#')) {
        let mut it = l.splitn(3, ' ');
        let (Some(sum), Some(size), Some(path)) = (it.next(), it.next(), it.next()) else {
            return Err(format!("CUPRINS.txt: rand gresit `{}`", l));
        };
        out.push((String::from(sum), size.parse().map_err(|_| format!("CUPRINS.txt: marime gresita `{}`", l))?, String::from(path)));
    }
    Ok(out)
}

fn stamp() -> (String, u64) {
    match crate::drivers::rtc::now() {
        Some(t) => (
            format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second),
            (days_from_civil(t.year as i64, t.month as i64, t.day as i64) * 86400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64).max(0) as u64,
        ),
        None => (String::from("00000000-000000"), 0),
    }
}

/// Days since 1970-01-01 of a date of the Gregorian calendar (the usual era / year-of-era arithmetic).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The time (seconds since 1970) of a copy's name `copie-AAAALLZZ-HHMMSS…`.
pub fn time_of(name: &str) -> Option<u64> {
    let d = name.strip_prefix("copie-")?;
    let t = d.get(9..15)?;
    let day = day_of(name)?;
    let (h, m, sec): (i64, i64, i64) = (t[..2].parse().ok()?, t[2..4].parse().ok()?, t[4..6].parse().ok()?);
    u64::try_from(day * 86400 + h * 3600 + m * 60 + sec).ok()
}

/// Whether a scheduled copy is due: none yet, or the newest is `hours` old (a missed one is made at the first chance).
pub fn due(names: &[String], now: u64, hours: u64) -> bool {
    names.iter().filter_map(|n| time_of(n)).max().is_none_or(|t| now >= t + hours * 3600)
}

/// P6-TUF-41 step 2: the scheduled copies. A system thread looks every 10 minutes (the first time 5 minutes after
/// start): with the copies' key, when a copy is due and the board is not busy, it makes one. Each new kind of failure
/// is written once in the log (not every 10 minutes).
pub fn start_schedule() {
    use core::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    crate::sched::spawn_system(|| {
        crate::sched::sleep_ms(5 * 60 * 1000);
        let mut last_error = String::new();
        loop {
            let c = conf();
            let (_, now) = stamp();
            if key().is_ok() && now > 0 && due(&names(), now, c.hours) {
                match make() {
                    Ok(_) => last_error.clear(),
                    Err(e) if e != last_error => {
                        crate::warn!("copii: copia programata nu s-a facut: {}", e);
                        last_error = e;
                    }
                    Err(_) => {}
                }
            }
            crate::sched::sleep_ms(10 * 60 * 1000);
        }
    });
    crate::info!("copii: copiile programate pornite (cel mult o data la {} ore, cand exista cheia)", conf().hours);
}

/// The day (since 1970) of a copy's name `copie-AAAALLZZ-HHMMSS[-n].cc`.
fn day_of(name: &str) -> Option<i64> {
    let d = name.strip_prefix("copie-")?.get(..8)?;
    let (y, m, dd) = (d[..4].parse().ok()?, d[4..6].parse().ok()?, d[6..8].parse().ok()?);
    Some(days_from_civil(y, m, dd))
}

/// Which copies leave (to the trash): all but the newest `keep`, and, for each of the `weeks` weeks before, the newest
/// copy of a week that has no copy kept yet. `names` sorted from the oldest (the names sort by time); `today` in days.
pub fn to_drop(names: &[String], keep: usize, weeks: usize, today: i64) -> Vec<String> {
    let mut kept: Vec<&String> = names.iter().rev().take(keep).collect();
    // Monday-based weeks: 1970-01-01 was a Thursday.
    let week = |d: i64| (d + 3).div_euclid(7);
    let this = week(today);
    for w in (this - weeks as i64)..this {
        if kept.iter().any(|n| day_of(n).map(week) == Some(w)) {
            continue;
        }
        if let Some(n) = names.iter().rev().find(|n| day_of(n).map(week) == Some(w)) {
            kept.push(n);
        }
    }
    names.iter().filter(|n| !kept.contains(n)).cloned().collect()
}

/// The copies on the stick, oldest first.
pub fn names() -> Vec<String> {
    let mut v: Vec<String> = fs::list(&copies_dir())
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, k)| *k == fs::Kind::File && n.starts_with("copie-") && n.ends_with(EXT))
        .map(|(n, _)| n)
        .collect();
    v.sort_by(|a, b| age_key(a).cmp(&age_key(b)));
    v
}

/// Sort key for a copy name: its stamp, then its number in that second (no suffix = 1, `-2` = 2, ...). A plain name
/// sort puts `copie-X-2.cc` before `copie-X.cc` (`-` < `.`), so the oldest copy of a second would not be first.
pub fn age_key(name: &str) -> (&str, u32) {
    let body = name.strip_prefix("copie-").unwrap_or(name);
    let body = body.strip_suffix(EXT).unwrap_or(body);
    match body.get(..15) {
        Some(st) => match body[15..].strip_prefix('-').map(|k| k.parse::<u32>()) {
            Some(Ok(k)) => (st, k),
            _ if body.len() == 15 => (st, 1),
            _ => (body, 0),
        },
        None => (body, 0),
    }
}

/// Moves `path` (inside the stick) to the trash `/usb/.cos/copii/<stamp>/<rel>`.
fn to_trash(rel: &str, at: &str) -> Result<String, String> {
    let dest = format!("{}/.cos/copii/{}/{}", root(), at, rel);
    let mut d = String::new();
    for part in dest.trim_start_matches('/').split('/').collect::<Vec<_>>().split_last().map(|(_, p)| p.to_vec()).unwrap_or_default() {
        d.push('/');
        d.push_str(part);
        if fs::kind(&d).is_err() {
            fs::create(&d, fs::Kind::Dir).map_err(|e| format!("{}: {}", d, e.message()))?;
        }
    }
    // Two runs in the same second: the second one's old file gets a number, nothing in the trash is replaced.
    let mut dest = dest;
    let mut k = 2;
    while fs::kind(&dest).is_ok() {
        dest = format!("{}/.cos/copii/{}/{}.{}", root(), at, rel, k);
        k += 1;
    }
    fs::rename(&format!("{}/{}", root(), rel), &dest).map_err(|e| format!("{} -> cos: {}", rel, e.message()))?;
    Ok(dest)
}

/// Why the board's lab says no copy now, if so.
fn busy() -> Option<String> {
    if let Ok(v) = fs::read_all(&format!("{}/laborator-ocupat.txt", root())) {
        let first = String::from_utf8_lossy(&v).lines().next().unwrap_or("").trim().to_ascii_uppercase();
        if !first.starts_with("LIBER") {
            return Some(String::from("placa e ocupata (laborator-ocupat.txt nu spune LIBER)"));
        }
    }
    super::lucrare::running_job().map(|n| format!("lucrarea {} e in curs", n))
}

/// Whether a copy of `need` bytes fits on a volume with `free` bytes free (keeping `RESERVE`).
pub fn fits(need: u64, free: u64) -> bool {
    need.saturating_add(RESERVE) <= free
}

/// The size of a ustar archive with these files plus the table of contents and the end mark.
fn archive_size(files: &[(String, u64)], contents_len: u64) -> u64 {
    let entry = |s: u64| 512 + s + tar::padding(s) as u64;
    files.iter().map(|(_, s)| entry(*s)).sum::<u64>() + entry(contents_len) + entry(64) + 1024
}

/// One copy now: the line to show.
pub fn make() -> Result<String, String> {
    if let Some(why) = busy() {
        return Err(format!("nu fac copia acum: {}", why));
    }
    let master = key()?;
    let c = conf();
    let (files, skipped) = collect(&c);
    // The sums first: the table of contents goes first in the archive.
    let mut sums = Vec::with_capacity(files.len());
    for (rel, size) in &files {
        sums.push((rel.clone(), *size, hash_file(&format!("{}/{}", root(), rel), *size, |_| Ok(()))?));
    }
    let (st, secs) = stamp();
    let dir = copies_dir();
    if fs::kind(&dir).is_err() {
        fs::create(&dir, fs::Kind::Dir).map_err(|e| format!("{}: {}", dir, e.message()))?;
    }
    let mut name = format!("copie-{}{}", st, EXT);
    let mut k = 2;
    while fs::kind(&format!("{}/{}", dir, name)).is_ok() {
        name = format!("copie-{}-{}{}", st, k, EXT);
        k += 1;
    }
    let toc = contents(&name, &sums);
    let plain = archive_size(&files, toc.len() as u64);
    let need = plain + (plain / PIECE as u64 + 1) * TAG as u64 + HEADER as u64;
    if let Ok(Some((_, free))) = fs::space(&dir) {
        if !fits(need, free) {
            return Err(format!("nu e loc: copia ar avea {} MiB, liber {} MiB (pastrez {} MiB rezerva)", need >> 20, free >> 20, RESERVE >> 20));
        }
    }
    let tmp = format!("{}/{}.nou", dir, name);
    let size = write_archive(&tmp, &toc, &sums, &master, secs)?;
    fs::rename(&tmp, &format!("{}/{}", dir, name)).map_err(|e| format!("{}: {}", name, e.message()))?;
    let _ = fs::flush(&dir);
    let gone = rotate(&c);
    let mut line = format!("copii: {} ({} fisiere, {} KiB criptat), verificata", name, sums.len(), size.div_ceil(1024));
    if !gone.is_empty() {
        line.push_str(&format!("; mutate in cos: {}", gone.join(", ")));
    }
    if !skipped.is_empty() {
        line.push_str(&format!("; sarite (lista neagra): {}", skipped.len()));
    }
    // Step 3: the copy on TUF too, never with the vault in it (centre, 5 Dec 15:13). A failure there does not undo the
    // stick's copy: it is said in the line and in the log, and the next copy tries again.
    if c.tuf && fs::kind(&format!("{}/hub/panou.conf", root())).is_ok() {
        let tuf_sums: Vec<_> = sums.iter().filter(|x| x.0 != "seif.cus").cloned().collect();
        let sent = if tuf_sums.len() == sums.len() {
            send_to_tuf(&format!("{}/{}", dir, name), &name, &master)
        } else {
            let tmp = format!("{}/.tuf-{}", dir, name);
            let r = write_archive(&tmp, &contents(&name, &tuf_sums), &tuf_sums, &master, secs).and_then(|_| send_to_tuf(&tmp, &name, &master));
            let _ = fs::remove(&tmp);
            r
        };
        match sent {
            Ok(t) => line.push_str(&format!("; {}", t)),
            Err(e) => {
                crate::warn!("copii: copia nu a ajuns pe TUF: {}", e);
                line.push_str(&format!("; pe TUF: NU ({})", e));
            }
        }
    }
    crate::info!("{}", line);
    Ok(line)
}

/// Writes the archive (table of contents, the files read again and compared with their sums, GATA.txt) to `tmp`,
/// encrypted, and reads it back. The file's size, or why not (then `tmp` is gone).
fn write_archive(tmp: &str, toc: &str, sums: &[(String, u64, [u8; 32])], master: &[u8], secs: u64) -> Result<u64, String> {
    let written = (|| -> Result<u64, String> {
        let mut s = Sealer::new(tmp, master)?;
        let entry = |s: &mut Sealer, n: &str, data: &[u8]| -> Result<(), String> {
            s.push(&tar::header(n, data.len() as u64, secs)?)?;
            s.push(data)?;
            s.push(&[0u8; 512][..tar::padding(data.len() as u64)])
        };
        entry(&mut s, "CUPRINS.txt", toc.as_bytes())?;
        for (rel, size, sum) in sums {
            s.push(&tar::header(rel, *size, secs)?)?;
            let again = hash_file(&format!("{}/{}", root(), rel), *size, |piece| s.push(piece))?;
            if &again != sum {
                return Err(format!("{} s-a schimbat in timpul copiei; incerc la runda urmatoare", rel));
            }
            s.push(&[0u8; 512][..tar::padding(*size)])?;
        }
        let done = format!("gata {} fisiere {} octeti\n", sums.len(), sums.iter().map(|x| x.1).sum::<u64>());
        entry(&mut s, "GATA.txt", done.as_bytes())?;
        s.push(&tar::END)?;
        s.finish()
    })();
    let size = match written {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove(tmp);
            return Err(e);
        }
    };
    // Read back from the disk before it is used.
    if let Err(e) = check(tmp, master) {
        let _ = fs::remove(tmp);
        return Err(format!("verificarea dupa scriere a picat: {}", e));
    }
    Ok(size)
}

/// The size of one piece sent to TUF.
const UPLOAD: usize = 1024 * 1024;

fn mac(key: &[u8], parts: &[&[u8]]) -> String {
    let mut text = Vec::new();
    for p in parts {
        text.extend_from_slice(p);
    }
    let mut out = [0u8; 32];
    cyber_crypto::hmac::hmac::<Sha256>(key, &text, &mut out);
    hex(&out)
}

/// P6-TUF-41 step 3: sends the copy at `path` to the panel on TUF (`POST /os/copii/bucata` in pieces of 1 MiB, then
/// `POST /os/copii/gata`), signed with the transport key HMAC(copii.cheie, "cyber-copii-1 transport"). The panel opens
/// and checks it and answers with its SHA-256, compared here. The address is the panel's (`hub/panou.conf`).
pub fn send_to_tuf(path: &str, name: &str, master: &[u8]) -> Result<String, String> {
    let conf = fs::read_all(&format!("{}/hub/panou.conf", root())).map_err(|_| String::from("lipseste hub/panou.conf"))?;
    let (ip, port) = super::panou::parse_conf(&String::from_utf8_lossy(&conf))?;
    let mut tk = [0u8; 32];
    cyber_crypto::hmac::hmac::<Sha256>(master, b"cyber-copii-1 transport", &mut tk);
    let total = fs::size(path).map_err(|e| format!("{}: {}", path, e.message()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; UPLOAD];
    let mut pos = 0u64;
    while pos < total {
        let want = ((total - pos) as usize).min(UPLOAD);
        let n = fs::read(path, pos, &mut buf[..want]).map_err(|e| format!("{}: {}", path, e.message()))?;
        if n != want {
            return Err(format!("{}: citire scurta", path));
        }
        h.update(&buf[..n]);
        let sig = mac(&tk, &[format!("cyber-copii-1 bucata {} {} {}\n", name, pos, total).as_bytes(), &buf[..n]]);
        let extra = format!("X-Cyber-Copie: {}\r\nX-Cyber-Pozitie: {}\r\nX-Cyber-Total: {}\r\n", name, pos, total);
        let (code, _) = super::panou::exchange_raw(ip, port, "/os/copii/bucata", "application/octet-stream", &extra, &buf[..n], &sig, 0)?;
        if code != 200 {
            return Err(format!("panoul a raspuns {} la bucata de la {}", code, pos));
        }
        pos += n as u64;
    }
    let mut sum = [0u8; 32];
    h.finish_into(&mut sum);
    let sum = hex(&sum);
    let body = format!("{{\"nume\":\"{}\",\"total\":{},\"sha256\":\"{}\"}}", name, total, sum);
    let sig = mac(&tk, &[b"cyber-copii-1 gata\n", body.as_bytes()]);
    let (code, answer) = super::panou::exchange_raw(ip, port, "/os/copii/gata", "application/json", "", body.as_bytes(), &sig, 512)?;
    let answer = String::from_utf8_lossy(&answer).trim().to_string();
    if code != 200 {
        return Err(format!("panoul a refuzat copia ({}: {})", code, answer));
    }
    if !answer.starts_with(&sum) {
        return Err(String::from("panoul a primit altceva decat am trimis (suma difera)"));
    }
    Ok(format!("pe TUF: trimisa si verificata ({} KiB)", total.div_ceil(1024)))
}

/// The old copies the rotation sends to the trash (their names).
fn rotate(c: &Conf) -> Vec<String> {
    let today = crate::drivers::rtc::now().map(|t| days_from_civil(t.year as i64, t.month as i64, t.day as i64)).unwrap_or(0);
    let (st, _) = stamp();
    let mut gone = Vec::new();
    for n in to_drop(&names(), c.keep, c.weeks, today) {
        if to_trash(&format!("copii/{}", n), &st).is_ok() {
            gone.push(n);
        }
    }
    gone
}

/// What a check found.
#[derive(Debug, Default)]
pub struct Summary {
    pub files: usize,
    pub bytes: u64,
}

/// Reads a copy back: every file against `CUPRINS.txt`, `GATA.txt` at the end.
pub fn check(path: &str, master: &[u8]) -> Result<Summary, String> {
    walk(path, master, &mut |_, _| Ok(()), &mut |_, _| Ok(()))
}

/// Goes through a copy, checking it; `start(name, size)` and `data(name, piece)` see every file (not the two of the
/// copy itself). The last file seen is checked only at its end, so `data`'s writes must wait for a good end.
fn walk(
    path: &str,
    master: &[u8],
    start: &mut dyn FnMut(&str, u64) -> Result<(), String>,
    data: &mut dyn FnMut(&str, Option<&[u8]>) -> Result<(), String>,
) -> Result<Summary, String> {
    let mut scan = tar::Scan::default();
    let mut toc: Option<Vec<(String, u64, String)>> = None;
    let mut toc_text = Vec::new();
    let mut cur: Option<(String, u64, Sha256)> = None;
    let mut index = 0usize;
    let mut done = false;
    let mut sum = Summary::default();
    open_pieces(path, master, &mut |piece| {
        scan.feed(piece, &mut |item| {
            match item {
                tar::Item::File { name, size } => {
                    if done {
                        return Err(String::from("fisiere dupa GATA.txt"));
                    }
                    if toc.is_none() && name != "CUPRINS.txt" {
                        return Err(String::from("primul fisier nu e CUPRINS.txt"));
                    }
                    if toc.is_some() && name != "GATA.txt" {
                        let t = toc.as_ref().unwrap();
                        let want = t.get(index).ok_or_else(|| format!("{} nu e in cuprins", name))?;
                        if want.2 != name || want.1 != size {
                            return Err(format!("{} nu se potriveste cu cuprinsul (astept {})", name, want.2));
                        }
                        start(&name, size)?;
                    }
                    cur = Some((name, size, Sha256::new()));
                }
                tar::Item::Data(d) => {
                    let Some((name, _, h)) = cur.as_mut() else { return Err(String::from("date fara fisier")) };
                    h.update(d);
                    if toc.is_none() {
                        toc_text.extend_from_slice(d);
                        if toc_text.len() > 16 * 1024 * 1024 {
                            return Err(String::from("CUPRINS.txt prea mare"));
                        }
                    } else if name != "GATA.txt" {
                        data(name, Some(d))?;
                    }
                }
                tar::Item::FileEnd => {
                    let (name, size, h) = cur.take().ok_or("sfarsit fara fisier")?;
                    if toc.is_none() {
                        toc = Some(parse_contents(&String::from_utf8_lossy(&toc_text))?);
                    } else if name == "GATA.txt" {
                        if index != toc.as_ref().unwrap().len() {
                            return Err(format!("GATA.txt dupa {} fisiere din {}", index, toc.as_ref().unwrap().len()));
                        }
                        done = true;
                    } else {
                        let mut d = [0u8; 32];
                        h.finish_into(&mut d);
                        let got = hex(&d);
                        if got != toc.as_ref().unwrap()[index].0 {
                            return Err(format!("{}: suma SHA-256 nu se potriveste", name));
                        }
                        data(&name, None)?;
                        index += 1;
                        sum.files += 1;
                        sum.bytes += size;
                    }
                }
                tar::Item::End => {}
            }
            Ok(())
        })
    })?;
    if !done {
        return Err(String::from("copie neterminata (fara GATA.txt)"));
    }
    if !scan.ended() {
        return Err(String::from("arhiva fara sfarsit"));
    }
    Ok(sum)
}

/// Puts back every file of the copy, or only `only`. Each file is written to `<file>.nou` first and takes its place
/// only when its sum is right; the file it replaces goes to the trash. Only paths of the copy's own folders.
pub fn restore(archive: &str, only: Option<&str>) -> Result<String, String> {
    let master = key()?;
    let path = if archive.contains('/') { String::from(archive) } else { format!("{}/{}", copies_dir(), archive) };
    // First a whole check: a damaged or cut copy changes nothing.
    check(&path, &master)?;
    let (st, _) = stamp();
    let mut put = Vec::new();
    let mut moved = 0usize;
    // Shared by the two callbacks below.
    let target: RefCell<Option<String>> = RefCell::new(None);
    let at = Cell::new(0u64);
    let wanted = |name: &str| only.is_none_or(|o| o.trim_matches('/') == name);
    let mut start = |name: &str, _size: u64| -> Result<(), String> {
        if !safe_rel(name) || excluded(name) {
            return Err(format!("cale refuzata in copie: {}", name));
        }
        if !wanted(name) {
            *target.borrow_mut() = None;
            return Ok(());
        }
        let full = format!("{}/{}", root(), name);
        let mut d = String::new();
        let parts: Vec<&str> = full.trim_start_matches('/').split('/').collect();
        for part in &parts[..parts.len() - 1] {
            d.push('/');
            d.push_str(part);
            if fs::kind(&d).is_err() {
                fs::create(&d, fs::Kind::Dir).map_err(|e| format!("{}: {}", d, e.message()))?;
            }
        }
        let tmp = format!("{}.nou", full);
        let _ = fs::remove(&tmp);
        fs::create(&tmp, fs::Kind::File).map_err(|e| format!("{}: {}", tmp, e.message()))?;
        *target.borrow_mut() = Some(String::from(name));
        at.set(0);
        Ok(())
    };
    let mut data = |name: &str, piece: Option<&[u8]>| -> Result<(), String> {
        if target.borrow().as_deref() != Some(name) {
            return Ok(());
        }
        let tmp = format!("{}/{}.nou", root(), name);
        match piece {
            Some(p) => {
                let n = fs::write(&tmp, at.get(), p).map_err(|e| format!("{}: {}", tmp, e.message()))?;
                if n != p.len() {
                    return Err(format!("{}: scriere scurta (disc plin?)", tmp));
                }
                at.set(at.get() + n as u64);
            }
            None => {
                // The sum was right: the old file to the trash, the new one in its place.
                if fs::kind(&format!("{}/{}", root(), name)).is_ok() {
                    to_trash(name, &st)?;
                    moved += 1;
                }
                fs::rename(&tmp, &format!("{}/{}", root(), name)).map_err(|e| format!("{}: {}", name, e.message()))?;
                put.push(String::from(name));
                *target.borrow_mut() = None;
            }
        }
        Ok(())
    };
    let r = walk(&path, &master, &mut start, &mut data);
    if let Err(e) = r {
        return Err(format!("punerea la loc s-a oprit: {} ({} fisiere puse deja)", e, put.len()));
    }
    let _ = fs::flush(root());
    if put.is_empty() {
        return Err(match only {
            Some(o) => format!("{} nu e in copie", o),
            None => String::from("copia nu are fisiere"),
        });
    }
    Ok(format!("copii: {} fisiere puse la loc din {}; {} vechi mutate in {}/.cos/copii/{}/", put.len(), archive, moved, root(), st))
}

/// `copii cheie`: a new random key, only when there is none (a new key would lock out the old copies).
fn make_key() -> String {
    let path = key_path();
    if crate::seif::get(&path).is_some() || fs::kind(&path).is_ok() {
        return format!("copii: cheia exista deja ({}); nu o schimb (copiile vechi nu s-ar mai deschide)\n", path);
    }
    let mut k = [0u8; 32];
    crate::random::fill(&mut k);
    let dir = format!("{}/hub", root());
    if fs::kind(&dir).is_err() {
        let _ = fs::create(&dir, fs::Kind::Dir);
    }
    let r = fs::create(&path, fs::Kind::File).and_then(|_| fs::write(&path, 0, &k));
    k.fill(0);
    match r {
        Ok(32) => {
            let _ = fs::flush(&path);
            format!("copii: cheie noua in {} (pastreaz-o si in seif: fara ea, copiile nu se deschid)\n", path)
        }
        _ => format!("copii: nu pot scrie {}\n", path),
    }
}

/// The shell command.
pub fn command(args: &[&str]) -> String {
    let fail = |e: String| {
        super::LAST_EXIT.store(1, core::sync::atomic::Ordering::Relaxed);
        format!("copii: {}\n", e)
    };
    match args {
        [] | ["lista"] => {
            let n = names();
            if n.is_empty() {
                return format!("copii: nicio copie in {}\n", copies_dir());
            }
            let mut out = String::new();
            for name in n {
                let size = fs::size(&format!("{}/{}", copies_dir(), name)).unwrap_or(0);
                out.push_str(&format!("  {}  {} KiB\n", name, size.div_ceil(1024)));
            }
            out
        }
        ["acum"] => make().map(|l| format!("{}\n", l)).unwrap_or_else(fail),
        ["verifica", a] => {
            let path = if a.contains('/') { a.to_string() } else { format!("{}/{}", copies_dir(), a) };
            match key().and_then(|k| check(&path, &k)) {
                Ok(s) => format!("copii: {} e buna: {} fisiere, {} octeti, toate sumele se potrivesc\n", a, s.files, s.bytes),
                Err(e) => fail(e),
            }
        }
        ["pune-la-loc", a] => restore(a, None).map(|l| format!("{}\n", l)).unwrap_or_else(fail),
        ["pune-la-loc", a, f] => restore(a, Some(f)).map(|l| format!("{}\n", l)).unwrap_or_else(fail),
        ["cheie"] => make_key(),
        ["trimite", a] => {
            // step 3: one copy of the stick sent to TUF by hand (only one without the vault in it)
            let path = format!("{}/{}", copies_dir(), a);
            match key().and_then(|k| check(&path, &k).map(|_| k)).and_then(|k| send_to_tuf(&path, a, &k)) {
                Ok(l) => format!("copii: {}: {}\n", a, l),
                Err(e) => fail(e),
            }
        }
        _ => String::from("folosire: copii [lista] | acum | verifica <copie> | pune-la-loc <copie> [fisier] | trimite <copie> | cheie\n"),
    }
}
