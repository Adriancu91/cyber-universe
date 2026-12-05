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
//! Exit code 0 = updated or already up to date, 1 = nothing changed because of an error.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::format;
use core::sync::atomic::{AtomicBool, Ordering};
use cyber_crypto::sha2::Sha256;
use cyber_json::Value;
use cyber_user::println;

cyber_user::entry!(main);
cyber_user::heap!(28 * 1024 * 1024);

#[path = "../http_client.rs"]
mod http_client;
use http_client::{read_file, split_url};

/// The largest response we keep in memory (the biggest file of a release, the kernel, is ~4 MiB).
const MAX_BODY: usize = 12 * 1024 * 1024;
/// Release file -> place on the stick (docs/USB.md, variant B). VERSIUNE goes last, so it changes only when the
/// rest did.
const FILES: [(&str, &str); 6] = [
    ("BOOTX64.EFI", "EFI/BOOT/BOOTX64.EFI"),
    ("kernel", "boot/kernel"),
    ("initrd.tar", "boot/initrd.tar"),
    ("limine.conf", "boot/limine/limine.conf"),
    ("limine-uefi-cd.bin", "boot/limine/limine-uefi-cd.bin"),
    ("VERSIUNE", "VERSIUNE"),
];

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
}

fn config() -> Config {
    let mut c = Config {
        repo: "Adriancu91/cyber-universe".to_string(),
        host: "api.github.com".to_string(),
        port: 443,
        address: None,
        token: "/usb/github.token".to_string(),
        dir: "/usb".to_string(),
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
            _ => println!("actualizeaza: /etc/update.conf: nume necunoscut: {}", name),
        }
    }
    c
}

/// GET of an API address (with the token), following up to 5 redirects; the token is sent only to the API host,
/// never to the file storage the API redirects to (its address is already signed).
fn get_api(c: &Config, token: Option<&str>, path: &str, accept: &str) -> Result<Vec<u8>, String> {
    let auth = token.map(|t| format!("Authorization: Bearer {}\r\n", t)).unwrap_or_default();
    let mut target = (c.host.clone(), c.port, path.to_string());
    for _ in 0..6 {
        let headers = if target.0 == c.host && target.1 == c.port {
            format!("Accept: {}\r\nX-GitHub-Api-Version: 2022-11-28\r\n{}", accept, auth)
        } else {
            format!("Accept: {}\r\n", accept)
        };
        let r = http_client::request("actualizeaza", c.address.as_deref(), &target.0, target.1, "GET", &target.2, &headers, &[], MAX_BODY)?;
        match r.status {
            200 => return Ok(r.body),
            301 | 302 | 303 | 307 | 308 => {
                let loc = r.location.ok_or("redirectionare fara adresa")?;
                target = split_url(&loc).ok_or_else(|| format!("redirectionare catre o adresa necunoscuta: {}", loc))?;
            }
            401 => return Err("tokenul GitHub e gresit sau a expirat (401)".to_string()),
            403 => return Err("GitHub a refuzat cererea (403: limita de cereri sau token fara drept de citire)".to_string()),
            404 if token.is_none() => {
                return Err(format!("nu gasesc versiunea (404): depozitul e privat, pune tokenul GitHub in {}", c.token));
            }
            404 if target.2.contains("/releases/tags/") => {
                return Err(format!("versiunea ceruta nu exista pe GitHub (404 la {})", target.2));
            }
            s => return Err(format!("eroare {} la {}", s, target.2)),
        }
    }
    Err("prea multe redirectionari".to_string())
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

/// Writes `data` as a new file `path` (an old one with that name is deleted first) and reads it back.
fn write_checked(path: &str, data: &[u8], sum: &[u8; 32]) -> Result<(), String> {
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
    for part in data.chunks(64 * 1024) {
        let n = cyber_user::write(fd as u64, part);
        if n != part.len() as i64 {
            cyber_user::close(fd);
            return Err(format!("{}: scriere: {}", path, if n < 0 { cyber_user::error_text(n) } else { "incompleta" }));
        }
    }
    cyber_user::close(fd);
    match read_file(path, data.len()) {
        Some(back) if back.len() == data.len() && Sha256::digest(&back) == *sum => Ok(()),
        _ => Err(format!("{}: ce am citit inapoi nu e ce am scris", path)),
    }
}

/// If an earlier update stopped in the middle of putting files in place, the old file waits as `<name>.vechi`:
/// it gets its name back, so the stick starts as before.
fn repair(c: &Config) {
    for (_, rel) in FILES {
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

fn cleanup(c: &Config) {
    for (_, rel) in FILES {
        let _ = cyber_user::remove(&format!("{}.nou", path_of(c, rel)));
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
            "--forteaza" => {}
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
                println!("actualizeaza: optiune necunoscuta: {} (folosire: actualizeaza [--forteaza] [--versiune os-<numar>])", other);
                return 1;
            }
        }
        i += 1;
    }
    let c = config();
    match run(&c, force, wanted.as_deref()) {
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

fn run(c: &Config, force: bool, wanted: Option<&str>) -> Result<(), String> {
    if !exists(&path_of(c, "cyber.rw")) {
        return Err(format!(
            "stick-ul ({}) nu e marcat pentru scriere: pune pe el, in radacina, un fisier gol numit cyber.rw",
            c.dir
        ));
    }
    repair(c);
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
    let version = download("VERSIUNE")?;
    if Sha256::digest(&version) != sum_of("VERSIUNE")? {
        return Err("VERSIUNE nu se potriveste cu SHA256SUMS".to_string());
    }
    let commit = |v: &[u8]| String::from_utf8_lossy(v).lines().next().unwrap_or("").to_string();
    let current = read_file(&path_of(c, "VERSIUNE"), 4096);
    println!("actualizeaza: {}: {} ({})", if wanted.is_some() { "versiunea ceruta" } else { "ultima versiune" }, tag, commit(&version));
    if !force && current.as_deref() == Some(&version[..]) {
        println!("actualizeaza: stick-ul are deja aceasta versiune, nimic de facut");
        return Ok(());
    }

    // 1. Every file downloaded, checked and written next to the old one as <name>.nou.
    for (name, rel) in FILES {
        let sum = sum_of(name)?;
        let data = if name == "VERSIUNE" { version.clone() } else { download(name)? };
        let got = Sha256::digest(&data);
        if got != sum {
            return Err(format!("{}: suma SHA-256 nu se potriveste ({}…, asteptat {}…)", name, &hex(&got)[..12], &hex(&sum)[..12]));
        }
        write_checked(&format!("{}.nou", path_of(c, rel)), &data, &sum)?;
        println!("actualizeaza: {} ({} KiB) descarcat, verificat, scris", rel, data.len().div_ceil(1024));
    }
    // P6-50: a copy of the running version, for the automatic return.
    for (rel, kept) in KEPT {
        let Some(old) = read_file(&path_of(c, rel), MAX_BODY) else { continue };
        let sum: [u8; 32] = Sha256::digest(&old).into();
        write_checked(&path_of(c, kept), &old, &sum)?;
    }
    println!("actualizeaza: versiunea de acum pastrata in boot/vechi/ (pentru revenire)");
    if cyber_user::sync(&c.dir) < 0 {
        println!("actualizeaza: atentie: stick-ul nu a confirmat golirea memoriei");
    }
    // 2. Into place: old -> .vechi, .nou -> name, .vechi deleted. Each step leaves a startable stick or one that
    //    `repair` fixes at the next run.
    SWAPPING.store(true, Ordering::Relaxed);
    for (_, rel) in FILES {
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
    let marker = format!("de-incercat\n{}\n", tag);
    let sum: [u8; 32] = Sha256::digest(marker.as_bytes()).into();
    if let Err(e) = write_checked(&path_of(c, "boot/incercare.txt"), marker.as_bytes(), &sum) {
        println!("actualizeaza: atentie: marcajul de incercare nu s-a scris ({}); versiunea noua porneste fara revenire automata", e);
    }
    if cyber_user::sync(&c.dir) < 0 {
        println!("actualizeaza: atentie: stick-ul nu a confirmat golirea memoriei; asteapta 10 secunde inainte sa-l scoti");
    }
    println!("actualizeaza: gata - stick-ul are acum {}. Reporneste calculatorul (prima pornire e o incercare: daca nu merge, revine singur la versiunea veche).", tag);
    Ok(())
}
