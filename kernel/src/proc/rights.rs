//! Per-program permissions (task P6-23, command C-22): "promises" and "visible paths".
//!
//! - **Promises:** a program may declare the groups of system calls it uses (`promise(mask)`); from then on a call
//!   outside those groups fails with `E_DENIED`. The mask can only shrink.
//! - **Visible paths:** after the first `unveil(path, rights)` a program sees only the listed paths (and what is
//!   under them), each with read / write / create rights; `unveil` with an empty path closes the list for good.
//! - **Secret files** (`claude.key`, `github.token` in `/usb`, `/disk`, `/etc`) are invisible to every program that did not ask for
//!   that exact file with `secret(1, path)`; `secret(0)` gives up every secret for the rest of the program's life.
//!   The Claude programs and `gh-trimite` / `actualizeaza` ask for theirs; nothing else sees them (not even in `list`).
//!
//! A program started by another inherits its promises and visible paths (it cannot escape by spawning), but no
//! secret: it must ask itself.
//!
//! Ideas from the public documentation of OpenBSD pledge(2)/unveil(2), SerenityOS (man2 pledge, unveil) and Fuchsia
//! handle rights ("rights only go down"); the code is ours.

use alloc::{string::String, vec::Vec};

/// Groups of system calls (bits of the promise mask).
pub const P_STDIO: u64 = 1 << 0; // exit, write/read/close on open descriptors, yield, sleep, time, random, memory, threads, sysinfo
pub const P_RPATH: u64 = 1 << 1; // open, stat, list
pub const P_WPATH: u64 = 1 << 2; // create, remove, rename, sync, writing to files
pub const P_INET: u64 = 1 << 3; // resolve, tcp, udp, net_info, ping
pub const P_PROC: u64 = 1 << 4; // spawn, wait, kill
pub const P_UI: u64 = 1 << 5; // windows, events, terminals, screen size
pub const P_MODULE: u64 = 1 << 6; // the module manager
pub const P_AUDIO: u64 = 1 << 7; // P6-TUF-27: the sound card (was in P_UI)
pub const P_ALL: u64 = (1 << 8) - 1;

/// Rights on a visible path.
pub const R_READ: u8 = 1;
pub const R_WRITE: u8 = 2;
pub const R_CREATE: u8 = 4;

/// Files only programs that ask for them may see: these names in these folders (compared without regard to case:
/// FAT). The real ones live on the stick; /disk and /etc are covered too (a copy there, and the QEMU tests), and /usb2
/// (P6-551: the stick, with its keys, when the OS started from the own disk).
/// P6-TUF-60: `agenda.cheie`, the agenda's key, lives only in the vault (never as a plain file).
/// P6-491: `telecomanda.releu` is no key, but it is the relay's public address, which must not leave the stick.
/// P6-513 (OS check of P6-TUF-97): `email.parola`, the mail account's password (only `email` asks for it).
pub const SECRET_NAMES: &[&str] = &["claude.key", "github.token", "remote.cheie", "claude.cheie", "agenda.cheie", "telecomanda.cheie", "telecomanda.releu", "email.parola"];
/// P6-528 (OS check of P6-TUF-105): also the password of every other mail account, `email-<nume>.parola`.
pub fn is_secret_name(name: &str) -> bool {
    SECRET_NAMES.contains(&name) || (name.starts_with("email-") && name.ends_with(".parola"))
}
pub const SECRET_DIRS: &[&str] = &["/usb", "/usb2", "/disk", "/etc"];
/// P6-113 (C-159 note of 21 Nov 13:00): the live channel's keys. Secret anywhere below the hub folders (at any depth),
/// and kernel-only: no program may ask for them (the kernel's gate is the only reader).
/// P6-223: and the journal of the agent's signed board commands (`shell::agentplaca`), so no program can reset it.
/// P6-TUF-03 (OS check of the merge): the panel's command key and its journal of numbers, for the same reasons.
/// P6-358 (OS check of P6-TUF-35): the sync key (it opens every file sent between the stick and TUF).
/// P6-360 (OS check of P6-TUF-41): the copies' key (it opens every backup, the vault inside them too).
pub const KERNEL_ONLY_NAMES: &[&str] = &[
    "live.cheie",
    "permite-live-placa",
    "agent-placa.txt",
    "urgenta.txt", // P6-463 (C-200): the emergency stop's journal of numbers taken
    "panou.cheie",
    "panou-comenzi.cheie",
    "panou-jurnal.txt",
    "sinc.cheie",
    "copii.cheie",
    "punte.cheie", // P6-560 (C-202): the Claude bridge's key, shared only with the relay
];
pub const HUB_DIRS: &[&str] = &["/usb/hub", "/usb2/hub", "/disk/hub", "/etc/hub"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Denied {
    /// The call is outside the program's promises.
    Promise,
    /// The path is outside the visible paths, or a secret not asked for: the program sees "no such file".
    Hidden,
    /// The path is visible, but without the right needed.
    NoRight,
}

#[derive(Clone, Debug)]
pub struct Rights {
    promises: u64,
    /// `None` = every path visible (no `unveil` yet).
    unveiled: Option<Vec<(String, u8)>>,
    unveil_closed: bool,
    secrets: Vec<String>,
    secrets_closed: bool,
    /// P6-TUF-27: the installed module these rights were given to (kept by the programs it starts), for the refusals.
    module: Option<String>,
}

impl Default for Rights {
    fn default() -> Self {
        Rights { promises: P_ALL, unveiled: None, unveil_closed: false, secrets: Vec::new(), secrets_closed: false, module: None }
    }
}

/// One refusal of an installed app (P6-TUF-27 step 5): the module, what it tried, the uptime in seconds.
pub struct Refusal {
    pub module: String,
    pub what: String,
    pub at_s: u64,
}

const MAX_REFUSALS: usize = 32;
static REFUSALS: crate::sched::Mutex<Vec<Refusal>> = crate::sched::Mutex::new(Vec::new());
static REFUSAL_COUNT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// What a refused promise group is, in words (the desktop notice and Setari show it).
pub fn group_words(group: u64) -> &'static str {
    match group {
        P_INET => "internetul",
        P_PROC => "pornirea altor programe",
        P_UI => "ferestrele",
        P_AUDIO => "sunetul",
        P_MODULE => "modulele",
        P_WPATH => "scrierea fisierelor",
        P_RPATH => "citirea fisierelor",
        _ => "un apel al sistemului",
    }
}

/// Notes a refusal when the current program belongs to an installed module (the newest is kept first).
pub fn record_refusal(what: &str) {
    let Some(module) = crate::proc::with_rights(|r| r.module.clone()).flatten() else { return };
    let at_s = crate::arch::x86_64::apic::ticks() / crate::arch::x86_64::apic::HZ;
    let mut list = REFUSALS.lock();
    list.insert(0, Refusal { module, what: what.into(), at_s });
    list.truncate(MAX_REFUSALS);
    REFUSAL_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// The refusals since boot as text: the count on the first line, then `module<TAB>what<TAB>seconds since boot`,
/// newest first (at most `MAX_REFUSALS`).
pub fn refusals_text() -> String {
    let mut out = alloc::format!("{}\n", REFUSAL_COUNT.load(core::sync::atomic::Ordering::Relaxed));
    for r in REFUSALS.lock().iter() {
        out.push_str(&alloc::format!("{}\t{}\t{}\n", r.module, r.what, r.at_s));
    }
    out
}

/// `path` made absolute and canonical for the checks: lower case, no empty or `.` parts, `..` applied.
/// `None` for a relative path (the file system refuses those anyway).
pub fn canonical(path: &str) -> Option<String> {
    if !path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p.to_ascii_lowercase()),
        }
    }
    let mut s = String::new();
    for p in &parts {
        s.push('/');
        s.push_str(p);
    }
    if s.is_empty() {
        s.push('/');
    }
    Some(s)
}

/// Whether `path` (canonical) is `dir` (canonical) or below it.
fn under(path: &str, dir: &str) -> bool {
    dir == "/" || path == dir || (path.starts_with(dir) && path.as_bytes().get(dir.len()) == Some(&b'/'))
}

/// P6-555: `github.token.nou` (a key being copied on the disk, or left by a power cut) is the secret it will be.
fn unfinished(canon: &str) -> &str {
    canon.strip_suffix(".nou").unwrap_or(canon)
}

pub fn is_secret(canon: &str) -> bool {
    let canon = unfinished(canon);
    canon.rsplit_once('/').is_some_and(|(dir, name)| {
        (SECRET_DIRS.contains(&dir) && is_secret_name(name))
            || ((SECRET_DIRS.contains(&dir) || HUB_DIRS.iter().any(|h| under(dir, h))) && (KERNEL_ONLY_NAMES.contains(&name) || is_secret_name(name)))
    })
}

/// P6-560 (C-202): a secret's name in any folder at all, for what leaves the computer through the Claude bridge: a key copied by
/// mistake into a report folder stays at home too. `lower` = an absolute lower-case path.
pub fn is_secret_anywhere(lower: &str) -> bool {
    let name = unfinished(lower).rsplit('/').next().unwrap_or("");
    is_secret(lower) || is_secret_name(name) || KERNEL_ONLY_NAMES.contains(&name) || name.ends_with(".cheie") || name.ends_with(".parola") || name.ends_with(".token")
}

/// A secret only the kernel reads (`secret(1, …)` refuses it).
pub fn is_kernel_only(canon: &str) -> bool {
    is_secret(canon) && unfinished(canon).rsplit_once('/').is_some_and(|(_, name)| KERNEL_ONLY_NAMES.contains(&name))
}

/// P6-TUF-27 (coada #25): what an installed module may do, from its `drepturi` list (module.toml, approved by Adrian):
/// `ferestre`, `sunet`, `retea`, `procese`, `module`, `fisiere:<cale>:citire` or `:citire+scriere`, `secret:<cale>`,
/// `fisiere-proprii` (always given: its own folder to read, its `date/` folder to read and write) and `toate` (the
/// rights modules had before P6-TUF-27, given once to the modules already installed). An unknown word gives nothing.
pub fn module_rights(name: &str, grants: &[String]) -> Rights {
    if grants.iter().any(|g| g == "toate") {
        return Rights { module: Some(name.into()), ..Rights::default() };
    }
    let base = alloc::format!("/disk/modules/{}", name);
    let mut r = Rights { promises: P_STDIO | P_RPATH, unveiled: Some(Vec::new()), unveil_closed: false, secrets: Vec::new(), secrets_closed: false, module: Some(name.into()) };
    let _ = r.unveil(&base, R_READ);
    let _ = r.unveil(&alloc::format!("{}/date", base), R_READ | R_WRITE | R_CREATE);
    let mut writes = true; // its own data folder
    for g in grants {
        match g.as_str() {
            "ferestre" => r.promises |= P_UI,
            "sunet" => r.promises |= P_AUDIO,
            "retea" => r.promises |= P_INET,
            "procese" => r.promises |= P_PROC,
            "module" => r.promises |= P_MODULE,
            g => {
                if let Some(rest) = g.strip_prefix("fisiere:") {
                    let (path, how) = rest.rsplit_once(':').unwrap_or((rest, "citire"));
                    let bits = match how {
                        "citire+scriere" => R_READ | R_WRITE | R_CREATE,
                        _ => R_READ,
                    };
                    // Never a secret or the other modules' rights through a folder right.
                    if canonical(path).is_some_and(|c| c != "/" && !is_secret(&c)) {
                        let _ = r.unveil(path, bits);
                        writes |= bits & R_WRITE != 0;
                    }
                } else if let Some(path) = g.strip_prefix("secret:") {
                    let _ = r.ask_secret(path);
                }
            }
        }
    }
    if writes {
        r.promises |= P_WPATH;
    }
    // The files with the approved rights of every module stay hidden from every module.
    r.unveil_closed = true;
    r
}

/// A module's rights inside the limits of the program that starts it: the promises both have; each visible path only
/// with the rights the starter itself has there.
pub fn within(module: Rights, starter: &Rights) -> Rights {
    let mut r = module;
    r.promises &= starter.promises;
    if let (Some(list), Some(_)) = (r.unveiled.as_mut(), starter.unveiled.as_ref()) {
        for e in list.iter_mut() {
            let keep = [R_READ, R_WRITE, R_CREATE].iter().filter(|&&b| starter.check_path(&e.0, b).is_ok()).fold(0, |a, b| a | b);
            e.1 &= keep;
        }
    } else if r.unveiled.is_none() {
        r.unveiled = starter.unveiled.clone();
        r.unveil_closed = starter.unveil_closed;
    }
    r.secrets.retain(|s| starter.check_path(s, R_READ).is_ok() || !is_secret(s));
    r
}

impl Rights {
    /// P6-TUF-55: rights given to an installed app (a module), not to one of the system's own programs.
    pub fn is_installed_app(&self) -> bool {
        self.module.is_some()
    }

    /// What a program started by this one gets: the same limits, no secrets.
    pub fn inherit(&self) -> Rights {
        Rights { secrets: Vec::new(), secrets_closed: false, ..self.clone() }
    }

    pub fn promises(&self) -> u64 {
        self.promises
    }

    /// No limits at all (the system's own programs): the vault's calls are only for these (P6-TUF-28).
    pub fn unrestricted(&self) -> bool {
        self.promises == P_ALL && self.unveiled.is_none()
    }

    /// `promise(mask)`: keeps only the groups in `mask`; returns the new mask.
    pub fn promise(&mut self, mask: u64) -> u64 {
        self.promises &= mask & P_ALL;
        self.promises
    }

    pub fn check_call(&self, group: u64) -> Result<(), Denied> {
        if self.promises & group == group { Ok(()) } else { Err(Denied::Promise) }
    }

    /// `unveil(path, rights)`; an empty path closes the list. Refused once closed.
    pub fn unveil(&mut self, path: &str, rights: u8) -> Result<(), Denied> {
        if self.unveil_closed {
            return Err(Denied::NoRight);
        }
        if path.is_empty() {
            self.unveil_closed = true;
            self.unveiled.get_or_insert_with(Vec::new);
            return Ok(());
        }
        let canon = canonical(path).ok_or(Denied::Hidden)?;
        let list = self.unveiled.get_or_insert_with(Vec::new);
        match list.iter_mut().find(|(p, _)| *p == canon) {
            Some(e) => e.1 = rights & (R_READ | R_WRITE | R_CREATE),
            None => list.push((canon, rights & (R_READ | R_WRITE | R_CREATE))),
        }
        Ok(())
    }

    /// `secret(1, path)`: asks for one secret file. Refused after `secret(0)` or for a path that is not a secret.
    pub fn ask_secret(&mut self, path: &str) -> Result<(), Denied> {
        let canon = canonical(path).ok_or(Denied::Hidden)?;
        if self.secrets_closed || !is_secret(&canon) || is_kernel_only(&canon) {
            return Err(Denied::NoRight);
        }
        if !self.secrets.contains(&canon) {
            self.secrets.push(canon);
        }
        Ok(())
    }

    /// `secret(0)`: drops every secret, for good.
    pub fn drop_secrets(&mut self) {
        self.secrets.clear();
        self.secrets_closed = true;
    }

    /// May the program reach `path` with `need` (R_* bits)?
    pub fn check_path(&self, path: &str, need: u8) -> Result<(), Denied> {
        let Some(canon) = canonical(path) else { return Ok(()) }; // relative: the file system refuses it
        if is_secret(&canon) && !self.secrets.contains(&canon) {
            return Err(Denied::Hidden);
        }
        let Some(list) = &self.unveiled else { return Ok(()) };
        // The most specific listed path that contains this one decides.
        let best = list.iter().filter(|(p, _)| under(&canon, p)).max_by_key(|(p, _)| p.len());
        match best {
            None => Err(Denied::Hidden),
            Some((_, r)) if r & need == need => Ok(()),
            Some(_) => Err(Denied::NoRight),
        }
    }

    /// P6-TUF-30 (the Privacy app, display only): `<promises>\t<visible paths>\t<secrets>`. Promises as a number;
    /// visible paths `-` (every path) or `path:rwc,...` (`-` for a right not held), `!` after the list when it is closed;
    /// secrets `-` or their paths separated by commas, `!` when given up for good.
    pub fn describe(&self) -> String {
        let unveiled = match &self.unveiled {
            None => String::from("-"),
            Some(list) => {
                let mut s = String::new();
                for (i, (p, r)) in list.iter().enumerate() {
                    if i > 0 {
                        s.push(',');
                    }
                    s.push_str(p);
                    s.push(':');
                    s.push(if r & R_READ != 0 { 'r' } else { '-' });
                    s.push(if r & R_WRITE != 0 { 'w' } else { '-' });
                    s.push(if r & R_CREATE != 0 { 'c' } else { '-' });
                }
                if self.unveil_closed {
                    s.push('!');
                }
                s
            }
        };
        let mut secrets = if self.secrets.is_empty() { String::from("-") } else { self.secrets.join(",") };
        if self.secrets_closed {
            secrets.push('!');
        }
        alloc::format!("{}\t{}\t{}", self.promises, unveiled, secrets)
    }

    /// Whether the entry `name` of directory `dir` shows in `list` (hidden secrets and hidden paths do not).
    pub fn visible_entry(&self, dir: &str, name: &str) -> bool {
        let full = if dir.ends_with('/') { alloc::format!("{}{}", dir, name) } else { alloc::format!("{}/{}", dir, name) };
        let Some(canon) = canonical(&full) else { return true };
        if is_secret(&canon) && !self.secrets.contains(&canon) {
            return false;
        }
        match &self.unveiled {
            None => true,
            // Listed below (so a path to it must stay visible), or inside a listed path.
            Some(list) => list.iter().any(|(p, _)| under(&canon, p) || under(p, &canon)),
        }
    }
}

/// Boot-time self test (every test build): the rules above on paths, without any program.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    assert!(is_kernel_only("/usb/punte.cheie") && is_kernel_only("/disk/punte.cheie"), "drepturi: cheia puntii");
    for hidden in ["/disk/raport/github.token", "/disk/raport/a/live.cheie.nou", "/usb/auto/oarecare.cheie", "/disk/claude.key", "/disk/punte/email-x.parola"] {
        assert!(is_secret_anywhere(hidden), "drepturi: puntea ar arata {}", hidden);
    }
    assert!(!is_secret_anywhere("/disk/raport/cheie.txt"), "drepturi: un raport obisnuit e ascuns");
    let mut r = Rights::default();
    assert!(r.check_path("/usb/claude.key", R_READ) == Err(Denied::Hidden), "drepturi: cheia vizibila implicit");
    assert!(r.check_path("/USB//./x/../Claude.KEY", R_READ) == Err(Denied::Hidden), "drepturi: ocolire prin cale");
    assert!(r.check_path("/usb/altceva.txt", R_READ).is_ok() && r.visible_entry("/usb", "readme.txt"));
    assert!(r.check_path("/etc/github.token", R_READ).is_err() && r.check_path("/usb/x/claude.key", R_READ).is_ok());
    assert!(!r.visible_entry("/usb", "CLAUDE.KEY"), "drepturi: cheia apare in lista");
    assert!(r.ask_secret("/usb/claude.key").is_ok() && r.check_path("/usb/claude.key", R_READ).is_ok());
    assert!(r.check_path("/usb/github.token", R_READ).is_err(), "drepturi: alt secret dat odata cu primul");
    assert!(r.inherit().check_path("/usb/claude.key", R_READ).is_err(), "drepturi: secret mostenit");
    r.drop_secrets();
    assert!(r.check_path("/usb/claude.key", R_READ).is_err() && r.ask_secret("/usb/claude.key").is_err());
    assert!(r.unveil("/disk/date", R_READ).is_ok() && r.unveil("/disk/date/scris", R_READ | R_WRITE | R_CREATE).is_ok());
    assert!(r.check_path("/disk/date/a.txt", R_READ).is_ok() && r.check_path("/disk/date/a.txt", R_WRITE) == Err(Denied::NoRight));
    assert!(r.check_path("/disk/date/scris/b", R_CREATE).is_ok() && r.check_path("/disk/datele", R_READ) == Err(Denied::Hidden));
    assert!(r.visible_entry("/", "disk") && !r.visible_entry("/disk", "altul") && r.visible_entry("/disk", "DATE"));
    assert!(r.unveil("", 0).is_ok() && r.unveil("/", R_READ).is_err(), "drepturi: lista redeschisa");
    assert!(r.promise(P_STDIO | P_RPATH) == P_STDIO | P_RPATH && r.promise(P_ALL) == P_STDIO | P_RPATH, "drepturi: promisiuni largite");
    assert!(r.check_call(P_INET) == Err(Denied::Promise) && r.check_call(P_RPATH).is_ok());
    // P6-113: the live channel's keys, anywhere below the hub folders, never given to a program.
    // P6-528: the password of every mail account, not only of the main one; the account itself is no secret.
    let mut r = Rights::default();
    for p in ["/usb/email.parola", "/USB/Email-Birou.PAROLA", "/etc/email-a.parola"] {
        assert!(r.check_path(p, R_READ) == Err(Denied::Hidden), "drepturi: {} vizibil", p);
        assert!(r.ask_secret(p).is_ok() && r.check_path(p, R_READ).is_ok(), "drepturi: {} refuzat celui care il cere", p);
    }
    assert!(!is_secret("/usb/email-birou.conf") && crate::shell::copii::excluded("email-birou.parola") && !crate::shell::copii::excluded("email-birou.conf"));
    let mut r = Rights::default();
    for p in ["/usb/hub/live.cheie", "/USB/Hub/./LIVE.CHEIE", "/etc/hub/live.cheie", "/disk/hub/x/y/live.cheie", "/usb/hub/permite-live-placa", "/usb/live.cheie"] {
        assert!(r.check_path(p, R_READ) == Err(Denied::Hidden), "drepturi: {} vizibil", p);
        assert!(r.ask_secret(p).is_err(), "drepturi: {} dat unui program", p);
    }
    assert!(!r.visible_entry("/usb/hub", "live.cheie") && !r.visible_entry("/usb/hub", "PERMITE-LIVE-PLACA"));
    assert!(r.check_path("/usb/hub/live/s-1/r-0001.json", R_READ).is_ok() && r.check_path("/usb/x/live.cheie", R_READ).is_ok());
    crate::info!("test: drepturi pe program OK (promisiuni, cai vizibile, secrete, cheile canalului viu)");
}
