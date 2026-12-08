//! `git` (P6-TUF-62 steps 1–3, coada #60 of the TUF lab): a Git client in the OS, local part — `status`, `diff`,
//! `adauga`, `commit`, `log`, `show`, `ramuri`, `init` on ordinary repositories (the `.git` folder), so the same
//! repository on the stick works with Git on TUF or Windows. No network yet (clone / pull / push are steps 4–5).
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
        None => match default_repo() {
            Ok(d) => d,
            Err(e) => {
                println!("git: {}", e);
                return 2;
            }
        },
    };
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
