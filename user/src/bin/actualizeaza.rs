//! actualizeaza [--forteaza]: updates the OS on the stick it started from (P6-08). Asks GitHub for the latest
//! release (`os-<number>`, P6-07), downloads its files over HTTPS (following GitHub's redirect to its file storage),
//! checks each one against SHA256SUMS and only when every file is good puts them in place: first each is written as
//! `<name>.nou` and read back, then the old file becomes `<name>.vechi`, the new one takes its name and the old one
//! is deleted. If anything fails before that, the old files are untouched and the stick still starts.
//!
//! The repository is private, so the request needs a GitHub token (one line in /usb/github.token, read access is
//! enough); without the file the request is made without one (works if the repository is public). The token is never
//! printed. The stick must be marked for writing (an empty file `cyber.rw` in its root, see kernel/src/fs/fat32.rs).
//! /etc/update.conf (optional, `name = value`) can change: repo, host, port, address (connect there for every host
//! instead of resolving it — tests only), token (the token file), dir (where the stick is mounted).
//! P6-50 (C-68 F3): before the swap, the running version is copied to `boot/vechi/` (kernel, initrd.tar, VERSIUNE); after
//! it, `boot/incercare.txt` = "de-incercat" + the tag: the next boot is a trial, and the kernel (kernel/src/revenire.rs)
//! puts the old version back if the new one never confirms.
//! P6-75 (C-105): `actualizeaza --versiune os-<N>` asks for exactly that release (`/releases/tags/os-<N>`) instead of the
//! latest one; everything else is the same.
//! P6-TUF-25 step 1 (coada #23): a release may carry `SHA256SUMS.sig` (ECDSA P-256 over SHA256SUMS, DER, as `openssl
//! dgst -sha256 -sign` writes it) and `ACTUALIZARE.toml` (versiune, fel = securitate|mica|mare, minim, note; listed in
//! SHA256SUMS, so the signature covers it). When the OS has the project's public key (`/etc/cheie-actualizari.pub`,
//! 65 bytes 04||x||y in hex; `cheie` in update.conf), only releases signed with it are taken. Without the key (until
//! the centre gives it) only the sums are checked, with a warning. A release older than the stick's (the versiune of
//! its ACTUALIZARE.toml) is refused unless asked for by name (`--versiune`); one whose `minim` is above the stick's
//! version too. The manifest is copied to the stick with the other files.
//! P6-TUF-25 step 2: `--automat` is the background check the kernel runs (never while the board is busy: the kernel
//! checks that). It installs by itself only a release that is signed with the project's key and whose manifest says
//! `fel = "securitate"`, when the policy allows it (`actualizari_securitate = automat`, the default, in the settings);
//! any other new release is only announced in `<stick>/actualizare-disponibila.txt` (versiune, fel, note) for Adrian
//! to install with a click (`actualizari_mari = oprit` = not even announced). Without the key nothing is installed
//! by itself.
//! P6-550 (C-203 point 3): the files go to the stick piece by piece (the kernel of the test stick has ~48 MiB); the kernel
//! put in place is of the same kind as the one on the stick (`kernel-gpu-scrie`, which may write to the graphics card, or
//! `kernel`); `--semnat` = only with the project's key in the OS and a signed release that has its manifest (the queue's
//! `actualizare` row); a version on the stick that never started is replaced without losing the good one in
//! `boot/vechi/`; one that failed its trial (`boot/picata.txt`, revenire.rs) is taken again only when asked for by name.
//! P6-553 (C-203 point 4): on the own disk the first program is ours (`pornitor/`) and Limine is `EFI/cyber/limine.efi`: an
//! update replaces Limine there, never the starter, and `boot/vechi/` also keeps the Limine and the configuration that
//! start the old version. Before the first file is touched the marker says "se-pune": an update cut half-way goes back.
//! Exit code 0 = updated or already up to date, 1 = nothing changed because of an error.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::format;
use core::sync::atomic::{AtomicBool, Ordering};
use cyber_crypto::Digest;
use cyber_crypto::sha2::Sha256;
use cyber_json::Value;
use cyber_user::println;

cyber_user::entry!(main);
cyber_user::heap!(28 * 1024 * 1024);

#[path = "../http_client.rs"]
mod http_client;
use http_client::{read_file, split_url};

/// The largest response kept in memory (the lists and the manifest; the files themselves go straight to the stick).
const MAX_BODY: usize = 4 * 1024 * 1024;
/// P6-550: the largest file of a release (`kernel-gpu-scrie` has ~48 MiB on 18 Dec 2026).
const MAX_FILE: usize = 256 * 1024 * 1024;
/// P6-550: the text only a kernel that may write to the graphics card has (checked by tools/release-files.sh both ways).
const BOARD_MARK: &[u8] = b"gardul Bus Master";
/// Its name in a release; on the stick both kinds are `boot/kernel`.
const BOARD_KERNEL: &str = "kernel-gpu-scrie";
/// The trial marker, and the version that failed its trial (written by kernel/src/revenire.rs).
const TRIAL: &str = "boot/incercare.txt";
const FAILED: &str = "boot/picata.txt";
/// e25-revizie-os Z2-1: the release this program last put on the stick, and the SHA-256 of the VERSIUNE it wrote
/// ("<tag>\n<sha>\n"). A queue row asking for that same release, while VERSIUNE still has that sum, runs without
/// asking GitHub (a release taken down, a network outage or the 403 limit no longer fail a row that needs nothing).
const PUT_TAG: &str = "boot/eticheta.txt";
/// Z2-1 (b): network errors and 5xx answers of the API are tried again, with a pause, this many times more.
const RETRIES: u64 = 2;
/// Release file -> place on the stick (docs/USB.md, variant B). VERSIUNE goes last, so it changes only when the
/// rest did.
const FILES: [(&str, &str); 7] = [
    ("BOOTX64.EFI", "EFI/BOOT/BOOTX64.EFI"),
    ("kernel", "boot/kernel"),
    ("initrd.tar", "boot/initrd.tar"),
    ("limine.conf", "boot/limine/limine.conf"),
    ("limine-uefi-cd.bin", "boot/limine/limine-uefi-cd.bin"),
    // P6-TUF-25: optional (older releases have none); kept on the stick for the next update's version checks.
    ("ACTUALIZARE.toml", "ACTUALIZARE.toml"),
    ("VERSIUNE", "VERSIUNE"),
];
/// P6-553: Limine's place when the starter is ours (its being there says so), and what starts `boot/vechi/`.
const OWN_LIMINE: &str = "EFI/cyber/limine.efi";
const KEPT_LIMINE: &str = "boot/vechi/limine.efi";
const CONF: &str = "boot/limine/limine.conf";
const KEPT_CONF: &str = "boot/vechi/limine.conf";
/// The starter's record of its tries.
const STARTS: &str = "boot/pornitor.txt";
/// Files a release may lack.
const OPTIONAL: [&str; 1] = ["ACTUALIZARE.toml"];

/// P6-TUF-25 step 2: what `--automat` may do by itself (from the settings; Adrian's decision of 5 Dec 11:49).
#[derive(Clone, Copy)]
struct Policy {
    security_by_itself: bool,
    announce_others: bool,
}

fn policy() -> Policy {
    let mut buf = [0u8; 4096];
    let text = cyber_user::settings::read(&mut buf);
    let get = |k: &str| cyber_user::settings::value(text, k).unwrap_or("");
    Policy { security_by_itself: get("actualizari_securitate") != "intreaba", announce_others: get("actualizari_mari") != "oprit" }
}

/// Where a release waiting for Adrian's click is announced (read by the desktop and by Setari).
const ANNOUNCED: &str = "actualizare-disponibila.txt";

/// P6-TUF-25: what `ACTUALIZARE.toml` says about a release.
struct Manifest {
    version: u32,
    kind: String,
    minimum: u32,
    notes: String,
    /// P6-550: what changed since the release before (one line; empty in older manifests).
    changes: String,
}

fn manifest(text: &str) -> Option<Manifest> {
    let mut m = Manifest { version: 0, kind: String::from("mare"), minimum: 0, notes: String::new(), changes: String::new() };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().trim_matches('"');
        match k.trim() {
            "versiune" => m.version = v.parse().ok()?,
            "fel" if matches!(v, "securitate" | "mica" | "mare") => m.kind = v.to_string(),
            "minim" => m.minimum = v.parse().unwrap_or(0),
            "note" => m.notes = v.to_string(),
            "schimbari" => m.changes = v.to_string(),
            _ => {}
        }
    }
    (m.version > 0).then_some(m)
}

/// The project's public key from `path` (hex of 04||x||y, spaces and line ends ignored); None when there is none.
fn public_key(path: &str) -> Option<Result<cyber_crypto::p256::PublicKey, String>> {
    let text = read_file(path, 1024)?;
    let hex: Vec<u8> = text.iter().copied().filter(|b| b.is_ascii_hexdigit()).collect();
    let bytes: Option<Vec<u8>> =
        hex.chunks(2).map(|c| core::str::from_utf8(c).ok().and_then(|s| u8::from_str_radix(s, 16).ok())).collect();
    Some(
        bytes
            .filter(|b| b.len() == 65)
            .and_then(|b| cyber_crypto::p256::PublicKey::new(&b))
            .ok_or_else(|| format!("cheia de semnare din {} e stricata", path)),
    )
}

/// The files copied to boot/vechi/ before an update (P6-50): (place on the stick, its copy).
const KEPT: [(&str, &str); 3] =
    [("boot/kernel", "boot/vechi/kernel"), ("boot/initrd.tar", "boot/vechi/initrd.tar"), ("VERSIUNE", "boot/vechi/VERSIUNE")];

/// Set once files start being put in place: an error after that no longer means "nothing changed".
static SWAPPING: AtomicBool = AtomicBool::new(false);

struct Config {
    repo: String,
    host: String,
    port: u16,
    address: Option<String>,
    token: String,
    dir: String,
    /// P6-TUF-25: the project's public key for release signatures.
    key: String,
}

fn config() -> Config {
    let mut c = Config {
        repo: "Adriancu91/cyber-universe".to_string(),
        host: "api.github.com".to_string(),
        port: 443,
        address: None,
        token: "/usb/github.token".to_string(),
        dir: "/usb".to_string(),
        key: "/etc/cheie-actualizari.pub".to_string(),
    };
    let Some(text) = read_file("/etc/update.conf", 4096) else { return c };
    for line in core::str::from_utf8(&text).unwrap_or("").lines() {
        let line = line.trim();
        let Some((name, value)) = line.split_once('=') else { continue };
        let (name, value) = (name.trim(), value.trim().to_string());
        if line.starts_with('#') || value.is_empty() {
            continue;
        }
        match name {
            "repo" => c.repo = value,
            "host" => c.host = value,
            "port" => c.port = value.parse().unwrap_or(c.port),
            "address" => c.address = Some(value),
            "token" => c.token = value,
            "dir" => c.dir = value,
            "cheie" => c.key = value,
            _ => println!("actualizeaza: /etc/update.conf: nume necunoscut: {}", name),
        }
    }
    c
}

/// GET of an API address (with the token), following up to 5 redirects; the token is sent only to the API host,
/// never to the file storage the API redirects to (its address is already signed). With `sink` the answer goes there,
/// piece by piece (P6-550), and the returned body is empty.
fn get(c: &Config, token: Option<&str>, path: &str, accept: &str, sink: Option<&mut dyn FnMut(&[u8]) -> Result<(), String>>) -> Result<Vec<u8>, String> {
    // A download into a sink is not tried again here: its first bytes are already written (the caller checks the sum).
    if sink.is_some() {
        return get_once(c, token, path, accept, sink).map_err(|(e, _)| e);
    }
    let mut k = 0;
    loop {
        match get_once(c, token, path, accept, None) {
            Err((e, true)) if k < RETRIES => {
                k += 1;
                println!("actualizeaza: {} - incerc din nou peste {} s ({} din {})", e, 5 * k, k, RETRIES);
                cyber_user::sleep_ms(5000 * k);
            }
            r => return r.map_err(|(e, _)| e),
        }
    }
}

/// One GET (with its redirects). The error says whether it is worth another try: no answer, or a 5xx of the server.
fn get_once(c: &Config, token: Option<&str>, path: &str, accept: &str, mut sink: Option<&mut dyn FnMut(&[u8]) -> Result<(), String>>) -> Result<Vec<u8>, (String, bool)> {
    let auth = token.map(|t| format!("Authorization: Bearer {}\r\n", t)).unwrap_or_default();
    let mut target = (c.host.clone(), c.port, path.to_string());
    for _ in 0..6 {
        let headers = if target.0 == c.host && target.1 == c.port {
            format!("Accept: {}\r\nX-GitHub-Api-Version: 2022-11-28\r\n{}", accept, auth)
        } else {
            format!("Accept: {}\r\n", accept)
        };
        let r = match sink.as_mut() {
            Some(s) => http_client::download("actualizeaza", c.address.as_deref(), &target.0, target.1, &target.2, &headers, MAX_FILE, &mut **s)
                .map_err(|e| (e, false))?,
            None => http_client::request("actualizeaza", c.address.as_deref(), &target.0, target.1, "GET", &target.2, &headers, &[], MAX_BODY)
                .map_err(|e| (e, true))?,
        };
        match r.status {
            200 => return Ok(r.body),
            301 | 302 | 303 | 307 | 308 => {
                let loc = r.location.ok_or(("redirectionare fara adresa".to_string(), false))?;
                target = split_url(&loc).ok_or_else(|| (format!("redirectionare catre o adresa necunoscuta: {}", loc), false))?;
            }
            401 => return Err(("tokenul GitHub e gresit sau a expirat (401)".to_string(), false)),
            403 => return Err(("GitHub a refuzat cererea (403: limita de cereri sau token fara drept de citire)".to_string(), false)),
            404 if token.is_none() => {
                return Err((format!("nu gasesc versiunea (404): depozitul e privat, pune tokenul GitHub in {}", c.token), false));
            }
            404 if target.2.contains("/releases/tags/") => {
                return Err((format!("versiunea ceruta nu exista pe GitHub (404 la {})", target.2), false));
            }
            s => return Err((format!("eroare {} la {}", s, target.2), (500..600).contains(&s))),
        }
    }
    Err(("prea multe redirectionari".to_string(), false))
}

/// Z2-1: the release last put on the stick by this program, if VERSIUNE is still the one it wrote.
fn put_tag(c: &Config) -> Option<String> {
    let lines = lines_of(&path_of(c, PUT_TAG));
    let (tag, sum) = (lines.first()?, lines.get(1)?);
    let version = read_file(&path_of(c, "VERSIUNE"), 4096)?;
    (hex(&Sha256::digest(&version)) == *sum && exists(&path_of(c, "boot/kernel"))).then(|| tag.clone())
}

fn remember_tag(c: &Config, tag: &str, version: &[u8]) {
    if let Err(e) = write_checked(&path_of(c, PUT_TAG), format!("{}\n{}\n", tag, hex(&Sha256::digest(version))).as_bytes()) {
        println!("actualizeaza: atentie: {} nu s-a scris ({})", PUT_TAG, e);
    }
}

fn get_api(c: &Config, token: Option<&str>, path: &str, accept: &str) -> Result<Vec<u8>, String> {
    get(c, token, path, accept, None)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn path_of(c: &Config, rel: &str) -> String {
    format!("{}/{}", c.dir.trim_end_matches('/'), rel)
}

fn exists(path: &str) -> bool {
    cyber_user::stat(path) >= 0
}

/// Creates the folders above `path` that are missing.
fn make_parents(path: &str) -> Result<(), String> {
    let mut at = 0;
    while let Some(i) = path[at + 1..].find('/') {
        let dir = &path[..at + 1 + i];
        let mut probe = [0u8; 1];
        if cyber_user::list(dir, &mut probe) < 0 && cyber_user::create(dir, true) < 0 {
            return Err(format!("nu pot crea dosarul {}", dir));
        }
        at += 1 + i;
    }
    Ok(())
}

/// P6-550: a new file written piece by piece, with its SHA-256 counted on the way (an old one with that name is deleted
/// first). `finish` closes it and reads it back.
struct Writer {
    path: String,
    fd: i64,
    sum: Sha256,
    size: usize,
}

impl Writer {
    fn create(path: &str) -> Result<Writer, String> {
        let _ = cyber_user::remove(path);
        make_parents(path)?;
        let r = cyber_user::create(path, false);
        if r < 0 {
            return Err(format!("{}: {}", path, cyber_user::error_text(r)));
        }
        let fd = cyber_user::open(path);
        if fd < 0 {
            return Err(format!("{}: {}", path, cyber_user::error_text(fd)));
        }
        Ok(Writer { path: path.to_string(), fd, sum: Sha256::new(), size: 0 })
    }

    fn put(&mut self, data: &[u8]) -> Result<(), String> {
        for part in data.chunks(64 * 1024) {
            let n = cyber_user::write(self.fd as u64, part);
            if n != part.len() as i64 {
                return Err(format!("{}: scriere: {}", self.path, if n < 0 { cyber_user::error_text(n) } else { "incompleta" }));
            }
        }
        self.sum.update(data);
        self.size += data.len();
        Ok(())
    }

    /// The sum of what was written, once the file read back has the same one.
    fn finish(mut self) -> Result<([u8; 32], usize), String> {
        cyber_user::close(self.fd);
        self.fd = -1;
        let sum: [u8; 32] = core::mem::replace(&mut self.sum, Sha256::new()).finish();
        match sum_of_file(&self.path) {
            Some((back, size)) if back == sum && size == self.size => Ok((sum, size)),
            _ => Err(format!("{}: ce am citit inapoi nu e ce am scris", self.path)),
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if self.fd >= 0 {
            cyber_user::close(self.fd);
        }
    }
}

/// Every piece of a file, in order, to `each`; false = the file cannot be read (to its end).
fn each_piece(path: &str, each: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<bool, String> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Ok(false);
    }
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let out = loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 {
            break Ok(n == 0);
        }
        if let Err(e) = each(&buf[..n as usize]) {
            break Err(e);
        }
    };
    cyber_user::close(fd);
    out
}

fn sum_of_file(path: &str) -> Option<([u8; 32], usize)> {
    let (mut sum, mut size) = (Sha256::new(), 0);
    let whole = each_piece(path, &mut |p| {
        sum.update(p);
        size += p.len();
        Ok(())
    });
    (whole == Ok(true)).then(|| (sum.finish(), size))
}

/// P6-550: whether the kernel on the stick is the one that may write to the graphics card.
fn board_kernel(path: &str) -> bool {
    let (mut tail, mut found): (Vec<u8>, bool) = (Vec::new(), false);
    let _ = each_piece(path, &mut |p| {
        // The text may lie across two pieces: the end of the one before stays in front of this one's beginning.
        tail.extend_from_slice(&p[..p.len().min(BOARD_MARK.len())]);
        found |= has_mark(&tail) || has_mark(p);
        tail = p[p.len().saturating_sub(BOARD_MARK.len())..].to_vec();
        Ok(())
    });
    found
}

fn has_mark(data: &[u8]) -> bool {
    data.windows(BOARD_MARK.len()).any(|w| w[0] == BOARD_MARK[0] && w == BOARD_MARK)
}

/// Writes `data` as a new file `path` (an old one with that name is deleted first) and reads it back.
fn write_checked(path: &str, data: &[u8]) -> Result<(), String> {
    let mut w = Writer::create(path)?;
    w.put(data)?;
    w.finish().map(|_| ())
}

/// P6-550: a copy of `from` at `to`, written next to it and swapped in only when whole (a full stick leaves the old copy).
/// Ok(false) = there is no `from`.
fn copy_checked(from: &str, to: &str) -> Result<bool, String> {
    if !exists(from) {
        return Ok(false);
    }
    let new = format!("{}.nou", to);
    let mut w = Writer::create(&new)?;
    if !each_piece(from, &mut |p| w.put(p))? {
        return Err(format!("{} nu se poate citi pana la capat", from));
    }
    w.finish()?;
    let _ = cyber_user::remove(to);
    let r = cyber_user::rename(&new, to);
    if r < 0 { Err(format!("{}: redenumire: {}", to, cyber_user::error_text(r))) } else { Ok(true) }
}

/// The lines of a small file on the stick (the trial marker, the failed version).
fn lines_of(path: &str) -> Vec<String> {
    read_file(path, 4096).map(|t| String::from_utf8_lossy(&t).lines().map(|l| l.trim().to_string()).collect()).unwrap_or_default()
}

/// If an earlier update stopped in the middle of putting files in place, the old file waits as `<name>.vechi`:
/// it gets its name back, so the stick starts as before.
fn repair(c: &Config) {
    for rel in FILES.iter().map(|(_, rel)| *rel).chain([OWN_LIMINE]) {
        let (dest, old) = (path_of(c, rel), format!("{}.vechi", path_of(c, rel)));
        if exists(&old) {
            if exists(&dest) {
                let _ = cyber_user::remove(&old);
            } else if cyber_user::rename(&old, &dest) == 0 {
                println!("actualizeaza: {} refacut din copia veche", rel);
            }
        }
    }
}

/// The files of a release to put on the stick: every one of FILES, without the optional ones it does not have.
fn files_of(has: &dyn Fn(&str) -> bool, own_starter: bool) -> Vec<(&'static str, &'static str)> {
    let place = |(name, rel)| if own_starter && name == "BOOTX64.EFI" { (name, OWN_LIMINE) } else { (name, rel) };
    FILES.iter().copied().filter(|(name, _)| !OPTIONAL.contains(name) || has(name)).map(place).collect()
}

/// P6-553: the configuration that starts the copy in `boot/vechi/`: the first entry of `conf` (the OS), with the kernel and
/// the initrd from there. None = it names neither, so it would start the wrong files.
fn kept_conf(conf: &str) -> Option<String> {
    let (mut out, mut entries, mut changed) = (String::new(), 0, 0);
    for l in conf.lines() {
        entries += l.starts_with('/') as u32;
        if entries > 1 {
            break;
        }
        if entries == 0 && l.trim().starts_with("default_entry:") {
            continue;
        }
        let mut l = l.to_string();
        for f in ["kernel", "initrd.tar"] {
            let from = format!("boot():/boot/{}", f);
            if l.trim_end().ends_with(&from) {
                l = l.replace(&from, &format!("boot():/boot/vechi/{}", f));
                changed += 1;
            }
        }
        out.push_str(&l);
        out.push('\n');
    }
    (changed >= 2).then_some(out)
}

/// P6-553: the Limine and the configuration of the version kept in `boot/vechi/`.
fn keep_loader(c: &Config) -> Result<(), String> {
    let conf = read_file(&path_of(c, CONF), 64 * 1024).ok_or_else(|| format!("{} nu se poate citi", CONF))?;
    let conf = kept_conf(&String::from_utf8_lossy(&conf)).ok_or_else(|| format!("{}: nu recunosc intrarea OS-ului", CONF))?;
    copy_checked(&path_of(c, OWN_LIMINE), &path_of(c, KEPT_LIMINE))?;
    write_checked(&path_of(c, KEPT_CONF), conf.as_bytes())
}

/// The trial marker: its state and the version.
fn mark(c: &Config, state: &str, tag: &str) -> Result<(), String> {
    write_checked(&path_of(c, TRIAL), format!("{}\n{}\n", state, tag).as_bytes())
}

fn cleanup(c: &Config) {
    for rel in FILES.iter().map(|(_, rel)| *rel).chain([OWN_LIMINE, KEPT_LIMINE]) {
        let _ = cyber_user::remove(&format!("{}.nou", path_of(c, rel)));
    }
    for (_, kept) in KEPT {
        let _ = cyber_user::remove(&format!("{}.nou", path_of(c, kept)));
    }
}

fn main() -> i64 {
    let args: Vec<String> = cyber_user::args().skip(1).map(|a| a.to_string()).collect();
    let force = args.iter().any(|a| a == "--forteaza");
    // P6-75 (C-105): `--versiune os-<N>` = that release, not the latest.
    let mut wanted: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--forteaza" | "--automat" | "--semnat" => {}
            "--versiune" => {
                let tag = args.get(i + 1).cloned().unwrap_or_default();
                if !valid_tag(&tag) {
                    println!("actualizeaza: --versiune cere un nume de forma os-<numar> (de exemplu os-281)");
                    return 1;
                }
                wanted = Some(tag);
                i += 1;
            }
            other => {
                println!("actualizeaza: optiune necunoscuta: {} (folosire: actualizeaza [--forteaza] [--semnat] [--versiune os-<numar>])", other);
                return 1;
            }
        }
        i += 1;
    }
    let c = config();
    let auto = args.iter().any(|a| a == "--automat").then(policy);
    if auto.is_some() && (force || wanted.is_some()) {
        println!("actualizeaza: --automat nu merge cu --forteaza sau --versiune");
        return 1;
    }
    let signed = args.iter().any(|a| a == "--semnat");
    match run(&c, force, signed, wanted.as_deref(), auto) {
        Ok(()) => 0,
        Err(e) => {
            cleanup(&c);
            println!("actualizeaza: {}", e);
            if SWAPPING.load(Ordering::Relaxed) {
                println!("actualizeaza: ATENTIE: doar o parte din fisiere au fost inlocuite; ruleaza din nou actualizeaza");
            } else {
                println!("actualizeaza: nimic schimbat pe stick (fisierele vechi au ramas)");
            }
            1
        }
    }
}

/// `os-` followed by 1..6 digits (the tags CI gives the releases), or (P6-351 step 2, C-179) `cand-<N><one letter>`,
/// a TUF candidate prerelease (P6-348) with the same files and SHA256SUMS.
fn valid_tag(tag: &str) -> bool {
    let digits = |n: &str| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit());
    if let Some(n) = tag.strip_prefix("os-") {
        return digits(n);
    }
    tag.strip_prefix("cand-").is_some_and(|rest| {
        let (n, letter) = rest.split_at(rest.len().saturating_sub(1));
        letter.len() == 1 && letter.bytes().all(|b| b.is_ascii_lowercase()) && digits(n)
    })
}

fn run(c: &Config, force: bool, signed: bool, wanted: Option<&str>, auto: Option<Policy>) -> Result<(), String> {
    if !exists(&path_of(c, "cyber.rw")) {
        return Err(format!(
            "stick-ul ({}) nu e marcat pentru scriere: pune pe el, in radacina, un fisier gol numit cyber.rw",
            c.dir
        ));
    }
    repair(c);
    let trial = lines_of(&path_of(c, TRIAL));
    if trial.first().is_some_and(|s| s == "in-incercare") {
        return Err(format!("versiunea {} e chiar acum in incercare: asteapta confirmarea ei (un minut)", trial.get(1).map_or("?", |v| v.as_str())));
    }
    // Z2-1 (a): the release asked for is the one this program put here and VERSIUNE did not change since: nothing to
    // take, so GitHub is not asked (it was checked, signature included, when it was put). Not with --forteaza or --semnat.
    if let Some(w) = wanted
        && !force
        && !signed
        && trial.first().is_none_or(|s| s != "se-pune")
        && put_tag(c).as_deref() == Some(w)
    {
        println!("actualizeaza: stick-ul are deja {} (pusa de actualizeaza, VERSIUNE neschimbat): nu intreb GitHub, nimic de facut", w);
        let _ = cyber_user::remove(&path_of(c, ANNOUNCED));
        return Ok(());
    }
    // P6-23: the token file is visible only to a program that asks for it; given up right after reading.
    let _ = cyber_user::rights::ask_secret(&c.token);
    let token = read_file(&c.token, 512).map(|t| String::from_utf8_lossy(&t).trim().to_string()).filter(|t| !t.is_empty());
    let _ = cyber_user::rights::drop_secrets();
    let with = if token.is_some() { ", cu token" } else { "" };
    let api_path = match wanted {
        Some(tag) => {
            println!("actualizeaza: intreb GitHub de versiunea {} ({}{})", tag, c.repo, with);
            format!("/repos/{}/releases/tags/{}", c.repo, tag)
        }
        None => {
            println!("actualizeaza: intreb GitHub de ultima versiune ({}{})", c.repo, with);
            format!("/repos/{}/releases/latest", c.repo)
        }
    };
    let json = get_api(c, token.as_deref(), &api_path, "application/vnd.github+json")?;
    let release = core::str::from_utf8(&json).ok().and_then(|t| cyber_json::parse(t).ok()).ok_or("raspunsul GitHub nu e JSON")?;
    drop(json);
    let tag = release.get("tag_name").and_then(Value::as_str).unwrap_or("?").to_string();
    if let Some(w) = wanted
        && tag != w
    {
        return Err(format!("am cerut {} dar GitHub a dat {}", w, tag));
    }
    let assets = release.get("assets").and_then(Value::as_array).ok_or("versiunea nu are fisiere")?;
    let url_of = |name: &str| -> Result<String, String> {
        let a = assets.iter().find(|a| a.get("name").and_then(Value::as_str) == Some(name));
        let url = a.and_then(|a| a.get("url")).and_then(Value::as_str).ok_or_else(|| format!("lipseste fisierul {} din {}", name, tag))?;
        split_url(url).map(|(_, _, p)| p).ok_or_else(|| format!("adresa ciudata pentru {}: {}", name, url))
    };
    let download = |name: &str| get_api(c, token.as_deref(), &url_of(name)?, "application/octet-stream");

    let sums = download("SHA256SUMS")?;
    let sums = String::from_utf8(sums).map_err(|_| "SHA256SUMS nu e text")?;
    let sum_of = |name: &str| -> Result<[u8; 32], String> {
        let line = sums.lines().find(|l| l.split_whitespace().nth(1).map(|n| n.trim_start_matches('*')) == Some(name));
        let h = line.and_then(|l| l.split_whitespace().next()).filter(|h| h.len() == 64).ok_or_else(|| format!("{} lipseste din SHA256SUMS", name))?;
        let mut out = [0u8; 32];
        for (i, b) in out.iter_mut().enumerate() {
            *b = u8::from_str_radix(&h[2 * i..2 * i + 2], 16).map_err(|_| "SHA256SUMS stricat")?;
        }
        Ok(out)
    };
    // P6-TUF-25: the signature over SHA256SUMS (it lists every file, the manifest too).
    let has = |name: &str| assets.iter().any(|a| a.get("name").and_then(Value::as_str) == Some(name));
    let key = public_key(&c.key);
    if signed && key.is_none() {
        return Err(format!("OS-ul nu are cheia de semnare a proiectului ({}): cu --semnat iau doar versiuni semnate", c.key));
    }
    if signed && !has("ACTUALIZARE.toml") {
        return Err(format!("versiunea {} nu are ACTUALIZARE.toml: cu --semnat nu o iau", tag));
    }
    if auto.is_some() && key.is_none() {
        println!("actualizeaza: automat: OS-ul nu are cheia de semnare ({}): nu instalez si nu anunt nimic singur", c.key);
        return Ok(());
    }
    match key {
        Some(Ok(key)) => {
            if !has("SHA256SUMS.sig") {
                // P6-550: the version asked for by name is already the one on the stick (the centre put a TUF candidate there by
                // hand): nothing is taken, so the queue's rows go on with it.
                let same = || read_file(&path_of(c, "VERSIUNE"), 4096).is_some_and(|v| download("VERSIUNE").is_ok_and(|d| d == v));
                if wanted.is_some() && !force && !signed && same() {
                    println!("actualizeaza: stick-ul are deja {} (nesemnata, pusa de mana), nimic de facut", tag);
                    return Ok(());
                }
                return Err(format!("versiunea {} nu e semnata: OS-ul ia doar versiuni semnate de proiect", tag));
            }
            let sig = download("SHA256SUMS.sig")?;
            if !key.verify::<Sha256>(sums.as_bytes(), &sig) {
                return Err(format!("semnatura versiunii {} nu e buna (alt semnatar sau fisiere schimbate): nu o iau", tag));
            }
            println!("actualizeaza: semnatura verificata (cheia proiectului)");
        }
        Some(Err(e)) => return Err(e),
        None => println!("actualizeaza: atentie: OS-ul nu are inca cheia de semnare ({}); verific doar sumele SHA-256", c.key),
    }
    let tag_number: Option<u32> = tag.strip_prefix("os-").and_then(|n| n.parse().ok());
    let on_stick = read_file(&path_of(c, "ACTUALIZARE.toml"), 4096).and_then(|t| manifest(&String::from_utf8_lossy(&t)));
    let mut release_manifest: Option<Manifest> = None;
    if has("ACTUALIZARE.toml") {
        let data = download("ACTUALIZARE.toml")?;
        if Sha256::digest(&data) != sum_of("ACTUALIZARE.toml")? {
            return Err("ACTUALIZARE.toml nu se potriveste cu SHA256SUMS".to_string());
        }
        let m = manifest(&String::from_utf8_lossy(&data)).ok_or("ACTUALIZARE.toml stricat (lipseste versiunea)")?;
        if tag_number.is_some_and(|n| n != m.version) {
            return Err(format!("ACTUALIZARE.toml spune versiunea {}, dar eticheta e {}", m.version, tag));
        }
        println!("actualizeaza: fel: {} (versiunea {}){}{}", m.kind, m.version, if m.notes.is_empty() { "" } else { " - " }, m.notes);
        if !m.changes.is_empty() {
            println!("actualizeaza: ce s-a schimbat: {}", m.changes);
        }
        if let Some(cur) = &on_stick {
            if m.version < cur.version && wanted.is_none() {
                return Err(format!(
                    "{} e mai veche decat versiunea de pe stick ({}): nu cobor singur; pentru intoarcere: actualizeaza --versiune {} sau Revenire",
                    tag, cur.version, tag
                ));
            }
            if cur.version < m.minimum {
                return Err(format!("de la versiunea de pe stick ({}) nu se poate sari direct la {} (cere cel putin {})", cur.version, tag, m.minimum));
            }
        }
        release_manifest = Some(m);
    }
    let version = download("VERSIUNE")?;
    if Sha256::digest(&version) != sum_of("VERSIUNE")? {
        return Err("VERSIUNE nu se potriveste cu SHA256SUMS".to_string());
    }
    let commit = |v: &[u8]| String::from_utf8_lossy(v).lines().next().unwrap_or("").to_string();
    let current = read_file(&path_of(c, "VERSIUNE"), 4096);
    println!("actualizeaza: {}: {} ({})", if wanted.is_some() { "versiunea ceruta" } else { "ultima versiune" }, tag, commit(&version));
    if !force && current.as_deref() == Some(&version[..]) {
        println!("actualizeaza: stick-ul are deja aceasta versiune, nimic de facut");
        let _ = cyber_user::remove(&path_of(c, ANNOUNCED));
        if wanted.is_some() {
            remember_tag(c, &tag, &version);
        }
        return Ok(());
    }
    // P6-550: a version that failed its trial on this machine is not taken again by itself (with `actualizare-automata` it
    // would come back at every boot).
    if wanted.is_none() && !force && lines_of(&path_of(c, FAILED)).first() == Some(&tag) {
        println!("actualizeaza: {} a picat la prima pornire pe calculatorul asta: n-o mai iau singur (la cerere: actualizeaza --versiune {})", tag, tag);
        return Ok(());
    }
    // P6-TUF-25 step 2: by itself only a security fix (signed: the key was checked above); the rest waits for a click.
    if let Some(p) = auto {
        let skipped = read_file(&path_of(c, "actualizare-sarita.txt"), 64).map(|s| String::from_utf8_lossy(&s).trim().to_string());
        if skipped.as_deref() == Some(tag.as_str()) {
            println!("actualizeaza: automat: {} a fost sarita de Adrian (Setari > Actualizari); nu o mai anunt", tag);
            return Ok(());
        }
        let kind = release_manifest.as_ref().map_or("necunoscut (fara ACTUALIZARE.toml)", |m| m.kind.as_str());
        if !(kind == "securitate" && p.security_by_itself) {
            if !p.announce_others {
                println!("actualizeaza: automat: {} ({}) nu se anunta (actualizari_mari = oprit)", tag, kind);
                return Ok(());
            }
            let notes = release_manifest.as_ref().map_or("", |m| m.notes.as_str());
            let text = format!("{}\n{}\n{}\n", tag, kind, notes);
            let file = path_of(c, ANNOUNCED);
            let _ = cyber_user::remove(&file);
            if cyber_user::create(&file, false) < 0 {
                return Err(format!("nu pot scrie {}", file));
            }
            let fd = cyber_user::open(&file);
            if fd < 0 || cyber_user::write(fd as u64, text.as_bytes()) != text.len() as i64 {
                return Err(format!("nu pot scrie {}", file));
            }
            let _ = cyber_user::close(fd);
            println!("actualizeaza: automat: {} ({}) asteapta acordul lui Adrian: anuntata in {}", tag, kind, ANNOUNCED);
            return Ok(());
        }
        println!("actualizeaza: automat: {} e o reparatie de securitate semnata: o instalez singur", tag);
    }

    let own_starter = exists(&path_of(c, OWN_LIMINE)) || exists(&path_of(c, KEPT_LIMINE));
    let files = files_of(&has, own_starter);
    // P6-550: the kernel of the same kind as the one on the stick, else the machine could no longer train on its card.
    let board = board_kernel(&path_of(c, "boot/kernel"));
    if board && !has(BOARD_KERNEL) {
        return Err(format!("pe stick e nucleul care lucreaza cu placa video, iar {} nu are {}: nu o iau", tag, BOARD_KERNEL));
    }
    let asset = |name: &'static str| if board && name == "kernel" { BOARD_KERNEL } else { name };
    // 1. Every file downloaded, checked and written next to the old one as <name>.nou.
    for &(name, rel) in &files {
        let name = asset(name);
        let sum = sum_of(name)?;
        let mut w = Writer::create(&format!("{}.nou", path_of(c, rel)))?;
        if name == "VERSIUNE" {
            w.put(&version)?;
        } else {
            get(c, token.as_deref(), &url_of(name)?, "application/octet-stream", Some(&mut |p| w.put(p)))?;
        }
        let (got, size) = w.finish()?;
        if got != sum {
            return Err(format!("{}: suma SHA-256 nu se potriveste ({}…, asteptat {}…)", name, &hex(&got)[..12], &hex(&sum)[..12]));
        }
        println!("actualizeaza: {} ({} KiB) descarcat, verificat, scris", rel, size.div_ceil(1024));
    }
    if board {
        println!("actualizeaza: nucleul care lucreaza cu placa video ({}), ca acela de pe stick", BOARD_KERNEL);
    }
    let kept_whole = KEPT.iter().all(|(_, kept)| exists(&path_of(c, kept)));
    let running_whole = [KEPT[0].0, KEPT[1].0, KEPT[2].0, CONF, if own_starter { OWN_LIMINE } else { CONF }].map(|f| exists(&path_of(c, f)));
    // P6-50: a copy of the running version, for the automatic return. P6-550: when the version on the stick never started
    // (`de-incercat`), boot/vechi/ already holds the last good one and stays as it is.
    if trial.first().is_some_and(|s| s == "de-incercat" || s == "se-pune") && kept_whole {
        println!("actualizeaza: {} de pe stick n-a pornit niciodata: in boot/vechi/ ramane ultima versiune buna", trial.get(1).map_or("?", |v| v.as_str()));
    } else if kept_whole && running_whole.contains(&false) {
        // P6-553: this OS runs from boot/vechi/ because the version in boot/ is not whole: its files must not replace the good ones.
        println!("actualizeaza: versiunea din boot/ nu are toate fisierele: in boot/vechi/ ramane cea buna");
    } else {
        for (rel, kept) in KEPT {
            copy_checked(&path_of(c, rel), &path_of(c, kept))?;
        }
        if own_starter {
            keep_loader(c)?;
            println!("actualizeaza: pornitorul discului poate porni si copia din boot/vechi/");
        }
        println!("actualizeaza: versiunea de acum pastrata in boot/vechi/ (pentru revenire)");
    }
    // P6-553: from here until the marker changes, a cut (power, reset) means a return at the next boot.
    let _ = cyber_user::remove(&path_of(c, STARTS));
    if let Err(e) = mark(c, "se-pune", &tag) {
        if trial.is_empty() {
            let _ = cyber_user::remove(&path_of(c, TRIAL));
        }
        return Err(e);
    }
    if cyber_user::sync(&c.dir) < 0 {
        println!("actualizeaza: atentie: stick-ul nu a confirmat golirea memoriei");
    }
    // 2. Into place: old -> .vechi, .nou -> name, .vechi deleted. Each step leaves a startable stick or one that
    //    `repair` fixes at the next run.
    SWAPPING.store(true, Ordering::Relaxed);
    for &(_, rel) in &files {
        let dest = path_of(c, rel);
        let (new, old) = (format!("{}.nou", dest), format!("{}.vechi", dest));
        if exists(&dest) {
            let _ = cyber_user::remove(&old);
            let r = cyber_user::rename(&dest, &old);
            if r < 0 {
                return Err(format!("{}: redenumire: {}", rel, cyber_user::error_text(r)));
            }
        }
        let r = cyber_user::rename(&new, &dest);
        if r < 0 {
            let _ = cyber_user::rename(&old, &dest);
            return Err(format!("{}: redenumire: {}", rel, cyber_user::error_text(r)));
        }
        let _ = cyber_user::remove(&old);
    }
    // P6-50: the next boot is a trial of the new version.
    if let Err(e) = mark(c, "de-incercat", &tag) {
        println!("actualizeaza: atentie: marcajul de incercare nu s-a scris ({}); versiunea noua porneste fara revenire automata", e);
    }
    remember_tag(c, &tag, &version);
    if cyber_user::sync(&c.dir) < 0 {
        println!("actualizeaza: atentie: stick-ul nu a confirmat golirea memoriei; asteapta 10 secunde inainte sa-l scoti");
    }
    let _ = cyber_user::remove(&path_of(c, ANNOUNCED));
    println!("actualizeaza: gata - stick-ul are acum {}. Reporneste calculatorul (prima pornire e o incercare: daca nu merge, revine singur la versiunea veche).", tag);
    Ok(())
}
