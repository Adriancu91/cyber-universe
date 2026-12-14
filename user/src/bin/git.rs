//! `git` (P6-TUF-62 steps 1–3, coada #60 of the TUF lab): a Git client in the OS, local part — `status`, `diff`,
//! `adauga`, `commit`, `log`, `show`, `ramuri`, `init` on ordinary repositories (the `.git` folder), so the same
//! repository on the stick works with Git on TUF or Windows. PLAN-OS 4.1 (P6-468, steps 4–5): `clone`, `fetch`, `pull`
//! (fast-forward only) and `push` (one allowed branch, `--da`, never `main`, never force) over our HTTPS (TLS checked
//! against /etc/certs); the token is `/usb/git.token` from the vault (a fine token only for Git, the centre's answer 2),
//! the allowed branches and repositories in `/usb/config/git.conf` (answer 1).
//! `git [-C <folder>] <command>`; without `-C`, the only repository in `/usb/proiecte/` (the centre's answer 3).
//! The author of commits is `git_autor = "Name <email>"` in the settings (answer 4), written there by Adrian.
//! The work is in `git.rs` (shared with the native test on TUF); this file only connects it to the OS's files.
//! Inspiration: Git's documented formats and its command names; our own code.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../arhiva.rs"]
#[allow(dead_code)]
mod arhiva;
#[path = "../diff.rs"]
#[allow(dead_code)]
mod diff;
#[path = "../git.rs"]
mod git;
#[path = "../http_client.rs"]
#[allow(dead_code)]
mod http_client;
#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../sha1.rs"]
mod sha1;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::{close, create, error_text, open, println, read, write};

cyber_user::entry!(main);
cyber_user::heap_mare!(8 * 1024 * 1024);

/// Where the repositories live in the OS (the centre's answer 3).
const PROJECTS: &str = "/usb/proiecte";

struct OsFs;

impl git::Fs for OsFs {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let size = cyber_user::stat(path);
        if size < 0 || size as usize > git::MAX_OBJECT {
            return None;
        }
        let fd = open(path);
        if fd < 0 {
            return None;
        }
        let mut data = alloc::vec![0u8; size as usize];
        let mut at = 0;
        while at < data.len() {
            let n = read(fd, &mut data[at..]);
            if n <= 0 {
                break;
            }
            at += n as usize;
        }
        close(fd);
        (at == data.len()).then_some(data)
    }

    /// The new bytes go to `<path>.nou` first; the old file is replaced only once they are all written.
    fn write(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        let fresh = format!("{}.nou", path);
        let _ = cyber_user::remove(&fresh);
        let r = create(&fresh, false);
        if r < 0 {
            return Err(format!("{}: {}", path, error_text(r)));
        }
        let fd = open(&fresh);
        if fd < 0 {
            return Err(format!("{}: {}", path, error_text(fd)));
        }
        let mut done = 0;
        while done < data.len() {
            let n = write(fd as u64, &data[done..data.len().min(done + 64 * 1024)]);
            if n <= 0 {
                break;
            }
            done += n as usize;
        }
        close(fd);
        if done != data.len() {
            let _ = cyber_user::remove(&fresh);
            return Err(format!("{}: scriere incompleta ({} din {} octeti)", path, done, data.len()));
        }
        if cyber_user::stat(path) >= 0 {
            let r = cyber_user::remove(path);
            if r < 0 {
                let _ = cyber_user::remove(&fresh);
                return Err(format!("{}: {}", path, error_text(r)));
            }
        }
        let r = cyber_user::rename(&fresh, path);
        if r < 0 {
            return Err(format!("{}: {}", path, error_text(r)));
        }
        Ok(())
    }

    fn list(&self, dir: &str) -> Option<Vec<(String, bool)>> {
        let mut buf = alloc::vec![0u8; 256 * 1024];
        let n = cyber_user::list(dir, &mut buf);
        if n < 0 {
            return None;
        }
        let text = core::str::from_utf8(&buf[..n as usize]).ok()?;
        Some(
            text.lines()
                .filter(|l| !l.is_empty())
                .map(|l| match l.strip_suffix('/') {
                    Some(d) => (d.to_string(), true),
                    None => (l.to_string(), false),
                })
                .collect(),
        )
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        let r = cyber_user::remove(path);
        if r < 0 {
            return Err(format!("{}: {}", path, error_text(r)));
        }
        Ok(())
    }

    fn mkdir(&mut self, path: &str) -> Result<(), String> {
        if self.list(path).is_some() {
            return Ok(());
        }
        let r = create(path, true);
        if r < 0 && self.list(path).is_none() {
            return Err(format!("{}: {}", path, error_text(r)));
        }
        Ok(())
    }
}

/// `/usb/config/git.conf` (written by Adrian): `ramuri = os/* wip/*`, `depozite = https://github.com/Adriancu91/`,
/// `token = /usb/git.token`; `adresa = <ip>` only for the tests (connect there instead of asking DNS).
const CONF: &str = "/usb/config/git.conf";

struct Conf {
    policy: git::PushPolicy,
    token: String,
    address: Option<String>,
}

fn conf() -> Conf {
    let mut c = Conf {
        policy: git::PushPolicy { branches: alloc::vec!["os/*".to_string()], repos: alloc::vec!["https://github.com/Adriancu91/".to_string()] },
        token: "/usb/git.token".to_string(),
        address: None,
    };
    // Without a stick (the QEMU tests): /etc/git.conf.
    let Some(text) = http_client::read_file(CONF, 16 * 1024).or_else(|| http_client::read_file("/etc/git.conf", 16 * 1024)) else { return c };
    for line in String::from_utf8_lossy(&text).lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        let words = || v.split_whitespace().map(|w| w.to_string()).collect::<Vec<_>>();
        match k.trim() {
            "ramuri" => c.policy.branches = words(),
            "depozite" => c.policy.repos = words(),
            "token" => c.token = v.to_string(),
            "adresa" => c.address = Some(v.to_string()),
            other => println!("git: {}: nume necunoscut: {}", CONF, other),
        }
    }
    c
}

/// HTTPS to the Git server: `info/refs` and the two services, with the token when there is one.
struct Https {
    host: String,
    port: u16,
    path: String,
    address: Option<String>,
    auth: String,
}

impl Https {
    fn call(&self, method: &str, path: &str, headers: &str, body: &[u8]) -> Result<Vec<u8>, String> {
        let h = format!("{}{}", self.auth, headers);
        let r = http_client::request("git", self.address.as_deref(), &self.host, self.port, method, path, &h, body, git::MAX_OBJECT + 1024 * 1024)?;
        match r.status {
            200 => Ok(r.body),
            401 | 403 if self.auth.is_empty() => Err(format!("{} cere un token (pune /usb/git.token in seif)", self.host)),
            401 | 403 => Err(format!("{}: acces refuzat ({}): tokenul e gresit, a expirat sau nu are dreptul", self.host, r.status)),
            404 => Err(format!("{}{}: nu exista (sau tokenul nu il vede)", self.host, self.path)),
            s => Err(format!("{}: raspuns HTTP {}", self.host, s)),
        }
    }
}

impl git::Transport for Https {
    fn info_refs(&mut self, service: &str) -> Result<Vec<u8>, String> {
        self.call("GET", &format!("{}/info/refs?service={}", self.path, service), "", b"")
    }
    fn rpc(&mut self, service: &str, body: &[u8]) -> Result<Vec<u8>, String> {
        let h = format!("Content-Type: application/x-{}-request\r\nAccept: application/x-{}-result\r\n", service, service);
        self.call("POST", &format!("{}/{}", self.path, service), &h, body)
    }
}

/// The token for Basic authentication (GitHub: user `x-access-token`), if the vault gives it.
fn auth_header(token_path: &str) -> String {
    let _ = cyber_user::rights::ask_secret(token_path);
    let Some(t) = http_client::read_file(token_path, 4096) else { return String::new() };
    let t = String::from_utf8_lossy(&t).trim().to_string();
    if t.is_empty() || t.contains('\n') {
        return String::new();
    }
    format!("Authorization: Basic {}\r\n", cyber_json::base64::encode(format!("x-access-token:{}", t).as_bytes()))
}

/// One line per push in the repository's `.git/push-jurnal.txt` (when, what).
fn journal(dir: &str, text: &str) {
    use git::Fs;
    let mut fs = OsFs;
    let path = format!("{}/.git/push-jurnal.txt", dir.trim_end_matches('/'));
    let mut old = fs.read(&path).unwrap_or_default();
    let when = cyber_user::time().map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute)).unwrap_or_default();
    old.extend_from_slice(format!("{} {}\n", when, text.trim_end()).as_bytes());
    let _ = fs.write(&path, &old);
}

/// The only repository in /usb/proiecte, when there is exactly one.
fn default_repo() -> Result<String, String> {
    use git::Fs;
    let fs = OsFs;
    let names = fs.list(PROJECTS).ok_or_else(|| format!("nu exista {}; spune dosarul cu -C <dosar>", PROJECTS))?;
    let repos: Vec<String> =
        names.into_iter().filter(|(_, d)| *d).map(|(n, _)| format!("{}/{}", PROJECTS, n)).filter(|p| fs.read(&format!("{}/.git/HEAD", p)).is_some()).collect();
    match repos.len() {
        1 => Ok(repos[0].clone()),
        0 => Err(format!("niciun depozit in {}; spune dosarul cu -C <dosar>", PROJECTS)),
        _ => Err(format!("mai multe depozite in {} ({}); alege cu -C <dosar>", PROJECTS, repos.join(", "))),
    }
}

/// Seconds since 1970 (UTC: the computer's clock, minus the time zone when it keeps the local time, C-195) and the
/// time zone from the settings, in minutes.
fn now(settings: &str) -> Option<(i64, i32)> {
    let t = cyber_user::time()?;
    let days = git::days_from_civil(t.year as i64, t.month as u32, t.day as u32);
    let secs = days * 86400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64;
    let secs = secs - cyber_user::settings::utc_shift(settings) as i64 * 3600;
    Some((secs, cyber_user::settings::time_zone(settings) * 60))
}

fn main() -> i64 {
    let all: Vec<&str> = cyber_user::args().skip(1).collect();
    let (dir, args) = match all.as_slice() {
        ["-C", d, rest @ ..] => (Some(d.to_string()), rest.to_vec()),
        rest => (None, rest.to_vec()),
    };
    if args.is_empty() || args[0] == "ajutor" || args[0] == "--help" {
        println!("{}", git::USAGE.trim_end());
        return if args.is_empty() { 2 } else { 0 };
    }
    let dir = match dir {
        Some(d) => d,
        None if args[0] == "init" => args.get(1).map(|s| s.to_string()).unwrap_or_default(),
        None if args[0] == "clone" => String::new(),
        None => match default_repo() {
            Ok(d) => d,
            Err(e) => {
                println!("git: {}", e);
                return 2;
            }
        },
    };
    if matches!(args[0], "clone" | "fetch" | "pull" | "push") {
        // `git clone <url>` alone: into /usb/proiecte/<the repository's name>.
        let mut args = args.clone();
        let named;
        if args[0] == "clone" && args.len() == 2 {
            let base = args[1].trim_end_matches('/').rsplit('/').next().unwrap_or("").trim_end_matches(".git");
            named = format!("{}/{}", PROJECTS, base);
            args.push(&named);
        }
        let c = conf();
        let auth = auth_header(&c.token);
        let address = c.address.clone();
        let mut connect = |url: &str| -> Result<Https, String> {
            let (host, port, path) = http_client::split_url(url).ok_or_else(|| format!("adresa de neinteles: {}", url))?;
            Ok(Https { host, port, path: path.trim_end_matches('/').to_string(), address: address.clone(), auth: auth.clone() })
        };
        let (code, out) = git::net_command(OsFs, &dir, &args, &mut connect, &c.policy);
        for line in out.lines() {
            println!("{}", line);
        }
        if args[0] == "push" && code == 0 && out.starts_with("trimis") {
            journal(&dir, &out);
        }
        return code as i64;
    }
    let mut sbuf = alloc::vec![0u8; 16 * 1024];
    let settings = cyber_user::settings::read(&mut sbuf).to_string();
    let author = cyber_user::settings::value(&settings, "git_autor").map(|s| s.to_string());
    let cx = git::Context { now: now(&settings), author: author.as_deref() };
    let (code, out) = git::command(OsFs, &dir, &args, &cx);
    for line in out.lines() {
        println!("{}", line);
    }
    code as i64
}
