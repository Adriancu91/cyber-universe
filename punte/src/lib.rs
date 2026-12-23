//! C-202 (P6-523 step "a", P6-559): the tools Claude may use in the OS, and the guards around them.
//!
//! [`mcp`] speaks the protocol (JSON in, JSON out), [`legatura`] the form of the link to the relay. No network here: the caller (the kernel's `net/punte.rs`) has already decided who is asking. This crate
//! decides WHAT may be asked. It reaches the machine only through [`Host`], so the same code runs against a pretend file
//! system in the tests and against the kernel's in the OS. There is no tool that deletes, formats, changes rights or runs a
//! command; a list reaches the card only through `lista-porneste`, with Adrian's own key (the plan's §4, P6-580).
//! P6-578 (C-206 p. 2, Adrian 22 Dec 12:13 "da"): the machine may be restarted (into the OS, or once into Windows) or switched
//! off, never while the card works; the host only prepares it, the kernel does it once the answer has left.
//! P6-580 (C-206 p. 3, Adrian 22 Dec 12:09-12:13 "da"): an automatic list may be started (`lista-porneste`: exactly the text
//! checked with `lista-verifica`, named by its SHA-256, every row accepted again, then the machine's own guards and Adrian's
//! key) and the hub's queue paused or let go on (`coada-opreste` / `coada-porneste`). Stopping a list that runs is p. 6.
//! P6-582 (C-206 p. 6): `opreste-urgent` — the emergency stop of the hub (C-200, levels 1 and 2) asked through the bridge, the
//! only tool besides the reading ones that goes on while the card works: it ends what runs (a training at its checkpoint, a
//! list after the row in progress), then the machine restarts. Nothing starts, nothing is written to the card.
//! P6-583 (C-206 p. 5): `placa` — the video card and the processor's temperature, read only: the card from the RAM copy of the
//! last dashboard reading a running job already made (Cyber-GPU's `gsp::card_view`, `2c9524d`), never a command or a register.
//! Also readable now: `/usb/antrenare` (the training data and packages on the stick) and the stick's emergency journal.
//! P6-584 (C-206 p. 4): `actualizeaza` — the signed official release `os-<N>` put in place on the disk the OS started from
//! (the Kingston SSD, or the stick), then a restart into it; the old version comes back by itself when the new one does not
//! confirm (`boot/vechi/`, the trial boot). Only an official release (a candidate is never signed), never while the card works;
//! the machine checks the rest (its signing key, a restart that comes back into the OS, nothing else at work).
#![no_std]
extern crate alloc;

pub mod cale;
pub mod legatura;
pub mod mcp;

use alloc::{format, string::String, vec, vec::Vec};
use cale::Path;
use cyber_crypto::{Digest, sha2::Sha256};

/// Most bytes one `citeste` gives.
pub const READ_MAX: usize = 64 * 1024;
/// Most bytes one `scrie` takes.
pub const WRITE_MAX: usize = 256 * 1024;
/// Most entries one `listeaza` gives.
pub const LIST_MAX: usize = 500;
/// P6-582: longest reason `opreste-urgent` takes (it goes into the journals).
pub const REASON_MAX: usize = 200;
/// Longest list `lista-verifica` reads.
pub const ROWS_MAX: usize = 200;
/// Requests taken in any 60 seconds.
pub const PER_MINUTE: usize = 30;
/// Free space always left on a volume (a full disk would stop a training run from saving).
pub const SPACE_KEPT: u64 = 1 << 30;
/// P6-578: how long a trip to Windows may last, as the queue's `windows` row (`shell/coada.rs`).
pub const WINDOWS_MIN: u32 = 10;
pub const WINDOWS_MAX: u32 = 960;
/// When `minute` is not given.
pub const WINDOWS_DEFAULT: u32 = 60;

/// P6-578: what `reporneste` and `opreste-calculatorul` ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    /// Restart into Cyber Universe.
    Os,
    /// Restart once into Windows, back after `minutes` through the Windows script.
    Windows { minutes: u32 },
    /// Switch the machine off.
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
}

/// The machine, as the bridge sees it. Errors are one line of text, already safe to show.
pub trait Host {
    /// Seconds since boot (never goes back).
    fn now_s(&self) -> u64;
    /// A test or a training runs on the card, or an automatic list is under way.
    fn busy(&self) -> bool;
    /// The kernel's own rule (`rights::is_secret`), and a secret's name in any other folder too, for a lower-case path.
    fn is_secret(&self, lower: &str) -> bool;
    /// Version, card, list, training, disks: the text of `stare`.
    fn status(&self) -> String;
    /// P6-583: the text of `placa` (the video card, the processor's temperature). Must read only memory and sensors.
    fn card(&self) -> String;
    /// `None`: no such file.
    fn kind(&self, path: &str) -> Option<Kind>;
    fn size(&self, path: &str) -> Result<u64, String>;
    fn list(&self, path: &str) -> Result<Vec<(String, Kind)>, String>;
    /// May give fewer bytes than asked; 0 = the end.
    fn read(&self, path: &str, offset: u64, buf: &mut [u8]) -> Result<usize, String>;
    /// Free bytes on the volume that holds `path`.
    fn free(&self, path: &str) -> Result<u64, String>;
    fn create(&mut self, path: &str) -> Result<(), String>;
    fn append(&mut self, path: &str, offset: u64, data: &[u8]) -> Result<(), String>;
    /// Must fail when `to` exists.
    fn rename(&mut self, from: &str, to: &str) -> Result<(), String>;
    /// Called only for the bridge's own unfinished file.
    fn remove_unfinished(&mut self, path: &str) -> Result<(), String>;
    /// The automatic list's own check of one row of `list` (some rows need another one beside them): `Err(why)` = refused.
    fn check_row(&self, row: &str, list: &str) -> Result<(), String>;
    /// P6-578: checks what only the machine knows and PREPARES the restart or the switch-off; the kernel does it after the
    /// answer has left. `Ok(what will happen)`, `Err(why not)`; nothing is prepared on an error.
    fn power(&mut self, what: Power) -> Result<String, String>;
    /// P6-580: starts the list `text` (SHA-256 `sha`, every row already accepted by [`Host::check_row`]) after what only the
    /// machine knows (Adrian's key, nothing else running, the queue paused). `Ok(what happens now)`, `Err(why not)`.
    fn start_list(&mut self, text: &str, sha: &str) -> Result<String, String>;
    /// P6-580: `false` = the queue starts no new row (the row in progress goes on); `true` = it may again (only the bridge's
    /// own pause goes; Adrian's switch and a `coada: OPRITA` line stay his). `Ok(what the queue does now)`.
    fn queue(&mut self, on: bool) -> Result<String, String>;
    /// P6-582: the emergency stop of the hub (C-200) asked through the bridge: `now` = level 2 (`opreste-acum`, no new
    /// checkpoint), else level 1 (`opreste`, the training ends at its checkpoint). Only checks and starts it; the machine
    /// restarts at its end. `Ok(what happens now)`, `Err(why not)` (e.g. nothing works, a stop already in progress).
    fn emergency(&mut self, now: bool, reason: &str) -> Result<String, String>;
    /// P6-584: checks what only the machine knows and STARTS the signed update to `version` (already of the form `os-<N>`);
    /// the download, the check and the restart come after the answer has left. `Ok(what happens now)`, `Err(why not)`.
    fn update(&mut self, version: &str) -> Result<String, String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    Status,
    /// P6-583: `placa`.
    Card,
    List { path: String, from: usize },
    Read { path: String, offset: u64, len: usize },
    Write { path: String, text: String },
    Copy { from: String, to: String },
    CheckList { text: String },
    /// P6-578.
    Power(Power),
    /// P6-580: `sha256` = what `lista-verifica` gave for this very text.
    StartList { text: String, sha256: String },
    /// P6-580: `true` = `coada-porneste`, `false` = `coada-opreste`.
    Queue(bool),
    /// P6-582: `opreste-urgent`; `now` = level 2 (`opreste-acum`).
    Emergency { now: bool, reason: String },
    /// P6-584: `actualizeaza`; `version` as asked (checked by [`release_ok`]).
    Update { version: String },
}

impl Call {
    pub fn tool(&self) -> &'static str {
        match self {
            Call::Status => "stare",
            Call::Card => "placa",
            Call::List { .. } => "listeaza",
            Call::Read { .. } => "citeste",
            Call::Write { .. } => "scrie",
            Call::Copy { .. } => "copiaza",
            Call::CheckList { .. } => "lista-verifica",
            Call::Power(Power::Off) => "opreste-calculatorul",
            Call::Power(_) => "reporneste",
            Call::StartList { .. } => "lista-porneste",
            Call::Queue(true) => "coada-porneste",
            Call::Queue(false) => "coada-opreste",
            Call::Emergency { .. } => "opreste-urgent",
            Call::Update { .. } => "actualizeaza",
        }
    }

    /// Changes nothing on any disk.
    pub fn read_only(&self) -> bool {
        !matches!(self, Call::Write { .. } | Call::Copy { .. } | Call::Power(_) | Call::StartList { .. } | Call::Queue(_) | Call::Emergency { .. } | Call::Update { .. })
    }

    /// Allowed while the card works. P6-580: pausing the queue only keeps a new row from starting. P6-582: the emergency
    /// stop is for exactly that time.
    fn while_busy(&self) -> bool {
        matches!(self, Call::Status | Call::Card | Call::List { .. } | Call::Read { .. } | Call::Queue(false) | Call::Emergency { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// 0 for a folder.
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Status(String),
    /// `total` counts only what the bridge may see.
    List { entries: Vec<Entry>, total: usize },
    /// `next`: where the following piece starts, `None` at the end of the file.
    Read { data: Vec<u8>, size: u64, next: Option<u64> },
    Stored { bytes: u64, sha256: [u8; 32] },
    /// One verdict for every row that is not empty or a comment; the hash names exactly this text.
    Checked { rows: Vec<(String, Result<(), String>)>, sha256: [u8; 32] },
    /// P6-578: prepared; what will happen. P6-580: also what a started list or the queue does now.
    Power(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Outside the allowed folders, a secret, or really missing: the three look the same from outside.
    NotFound,
    /// The file is there already; the bridge never writes over one.
    Exists,
    TooBig,
    BadRequest(&'static str),
    Busy,
    TooMany,
    NoSpace,
    Failed(String),
    /// P6-578: the machine said no (its own words).
    Refused(String),
}

impl Refusal {
    pub fn text(&self) -> String {
        match self {
            Refusal::NotFound => "nu exista".into(),
            Refusal::Exists => "exista deja; puntea nu scrie peste un fisier".into(),
            Refusal::TooBig => "prea mare".into(),
            Refusal::BadRequest(why) => format!("cerere gresita: {}", why),
            Refusal::Busy => "placa lucreaza: acum merg doar stare, placa, listeaza, citeste, coada-opreste si opreste-urgent (repornirea, oprirea, actualizarea si o lista noua, dupa oprirea curata a rularii)".into(),
            Refusal::TooMany => format!("prea multe cereri (cel mult {} pe minut)", PER_MINUTE),
            Refusal::NoSpace => "nu e loc destul pe disc".into(),
            Refusal::Failed(why) => format!("eroare: {}", why),
            Refusal::Refused(why) => format!("refuzat: {}", why),
        }
    }
}

/// The bridge. One request at a time (`&mut self`).
#[derive(Default)]
pub struct Bridge {
    /// When the last requests came, oldest first (at most `PER_MINUTE`).
    recent: Vec<u64>,
}

impl Bridge {
    pub fn new() -> Bridge {
        Bridge::default()
    }

    /// Runs one request. The second value is its line for the journal (`punte.txt`): tool, path, bytes, result; never content.
    pub fn run(&mut self, host: &mut dyn Host, call: &Call) -> (Result<Reply, Refusal>, String) {
        let result = self.admit(host, call).and_then(|()| execute(host, call));
        let line = journal(call, &result);
        (result, line)
    }

    fn admit(&mut self, host: &dyn Host, call: &Call) -> Result<(), Refusal> {
        let now = host.now_s();
        self.recent.retain(|t| now.saturating_sub(*t) < 60);
        if self.recent.len() >= PER_MINUTE {
            return Err(Refusal::TooMany);
        }
        self.recent.push(now);
        if host.busy() && !call.while_busy() {
            return Err(Refusal::Busy);
        }
        Ok(())
    }
}

fn execute(host: &mut dyn Host, call: &Call) -> Result<Reply, Refusal> {
    match call {
        Call::Status => Ok(Reply::Status(host.status())),
        Call::Card => Ok(Reply::Status(host.card())),
        Call::List { path, from } => list(host, path, *from),
        Call::Read { path, offset, len } => read(host, path, *offset, *len),
        Call::Write { path, text } => write(host, path, text),
        Call::Copy { from, to } => copy(host, from, to),
        Call::CheckList { text } => check_list(host, text),
        Call::Power(what) => {
            if let Power::Windows { minutes } = what
                && !(WINDOWS_MIN..=WINDOWS_MAX).contains(minutes)
            {
                return Err(Refusal::BadRequest("minute: intre 10 si 960"));
            }
            host.power(*what).map(Reply::Power).map_err(Refusal::Refused)
        }
        Call::StartList { text, sha256 } => start_list(host, text, sha256),
        Call::Queue(on) => host.queue(*on).map(Reply::Power).map_err(Refusal::Refused),
        Call::Emergency { now, reason } => {
            if reason.chars().count() > REASON_MAX || reason.chars().any(char::is_control) {
                return Err(Refusal::BadRequest("motiv: cel mult 200 de caractere, pe un singur rand"));
            }
            host.emergency(*now, reason.trim()).map(Reply::Power).map_err(Refusal::Refused)
        }
        Call::Update { version } => {
            if !release_ok(version) {
                return Err(Refusal::BadRequest("versiune: doar un Release oficial, os-<numar> (candidatii nu sunt semnati)"));
            }
            host.update(version).map(Reply::Power).map_err(Refusal::Refused)
        }
    }
}

/// P6-584: an official release's name, `os-` and 1 to 6 digits (the CI run's number), as the queue's `actualizare` row takes.
pub fn release_ok(version: &str) -> bool {
    version.strip_prefix("os-").is_some_and(|n| (1..=6).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A path the bridge may read, of the wanted kind.
fn readable(host: &dyn Host, path: &str, kind: Kind) -> Result<Path, Refusal> {
    let p = Path::new(path).filter(|p| p.readable() && !host.is_secret(&p.lower)).ok_or(Refusal::NotFound)?;
    match host.kind(&p.text) {
        Some(k) if k == kind => Ok(p),
        Some(Kind::Dir) => Err(Refusal::BadRequest("e un dosar")),
        Some(Kind::File) => Err(Refusal::BadRequest("e un fisier")),
        None => Err(Refusal::NotFound),
    }
}

fn list(host: &dyn Host, path: &str, from: usize) -> Result<Reply, Refusal> {
    let dir = readable(host, path, Kind::Dir)?;
    let mut all = host.list(&dir.text).map_err(Refusal::Failed)?;
    // What `citeste` would refuse is not shown either (a secret, a name the bridge cannot spell).
    all.retain(|(name, _)| Path::new(&format!("{}/{}", dir.text, name)).is_some_and(|p| p.readable() && !host.is_secret(&p.lower)));
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let total = all.len();
    let mut entries = Vec::new();
    for (name, kind) in all.into_iter().skip(from).take(LIST_MAX) {
        let size = if kind == Kind::File { host.size(&format!("{}/{}", dir.text, name)).unwrap_or(0) } else { 0 };
        entries.push(Entry { name, kind, size });
    }
    Ok(Reply::List { entries, total })
}

fn read(host: &dyn Host, path: &str, offset: u64, len: usize) -> Result<Reply, Refusal> {
    if len == 0 || len > READ_MAX {
        return Err(Refusal::BadRequest("lungimea: intre 1 si 65536 de octeti"));
    }
    let p = readable(host, path, Kind::File)?;
    let size = host.size(&p.text).map_err(Refusal::Failed)?;
    if offset > size {
        return Err(Refusal::BadRequest("inceputul e dupa sfarsitul fisierului"));
    }
    let mut data = vec![0u8; len];
    let got = fill(host, &p.text, offset, &mut data)?;
    data.truncate(got);
    // A text is cut between characters, so each piece can be shown as it is.
    if offset + (got as u64) < size {
        data.truncate(whole_chars(&data));
    }
    let end = offset + data.len() as u64;
    let next = (end < size && !data.is_empty()).then_some(end);
    Ok(Reply::Read { data, size, next })
}

/// Reads until `buf` is full or the file ends.
fn fill(host: &dyn Host, path: &str, offset: u64, buf: &mut [u8]) -> Result<usize, Refusal> {
    let mut got = 0;
    while got < buf.len() {
        match host.read(path, offset + got as u64, &mut buf[got..]).map_err(Refusal::Failed)? {
            0 => break,
            n => got += n,
        }
    }
    Ok(got)
}

/// The length of `data` without a UTF-8 character cut at its end. Anything else that is not UTF-8 stays as it is.
pub fn whole_chars(data: &[u8]) -> usize {
    match core::str::from_utf8(data) {
        Err(e) if e.error_len().is_none() && e.valid_up_to() > 0 => e.valid_up_to(),
        _ => data.len(),
    }
}

fn write(host: &mut dyn Host, path: &str, text: &str) -> Result<Reply, Refusal> {
    if text.len() > WRITE_MAX {
        return Err(Refusal::TooBig);
    }
    if text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        return Err(Refusal::BadRequest("doar text (fara caractere de control)"));
    }
    let p = Path::new(path).filter(Path::writable).ok_or(Refusal::NotFound)?;
    let want = Sha256::digest(text.as_bytes());
    let mut left = Some(text.as_bytes());
    store(host, &p, text.len() as u64, want, &mut |_, _| Ok(left.take().map(|t| t.to_vec()).unwrap_or_default()))
}

fn copy(host: &mut dyn Host, from: &str, to: &str) -> Result<Reply, Refusal> {
    let src = readable(host, from, Kind::File)?;
    let dst = Path::new(to).filter(Path::copy_target).ok_or(Refusal::NotFound)?;
    let size = host.size(&src.text).map_err(Refusal::Failed)?;
    let piece = |host: &dyn Host, at: u64| -> Result<Vec<u8>, Refusal> {
        let mut buf = vec![0u8; READ_MAX];
        let got = fill(host, &src.text, at, &mut buf)?;
        buf.truncate(got);
        Ok(buf)
    };
    // The source is hashed on its own first: a file still being written changes between the two readings and is refused.
    let want = hash(host, &src.text)?;
    store(host, &dst, size, want, &mut |h, at| piece(h, at))
}

fn hash(host: &dyn Host, path: &str) -> Result<[u8; 32], Refusal> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; READ_MAX];
    let mut at = 0u64;
    loop {
        let got = fill(host, path, at, &mut buf)?;
        h.update(&buf[..got]);
        at += got as u64;
        if got < buf.len() {
            return Ok(h.finish());
        }
    }
}

/// Puts `size` bytes with the hash `want` at `dst`: written beside it as `<name>.punte-nou`, read back, then renamed. On any error
/// nothing is left at `dst`.
fn store(
    host: &mut dyn Host,
    dst: &Path,
    size: u64,
    want: [u8; 32],
    next: &mut dyn FnMut(&dyn Host, u64) -> Result<Vec<u8>, Refusal>,
) -> Result<Reply, Refusal> {
    if host.is_secret(&dst.lower) {
        return Err(Refusal::NotFound);
    }
    let dir = dst.text.rsplit_once('/').map_or("", |(d, _)| d);
    if host.kind(dir) != Some(Kind::Dir) {
        return Err(Refusal::NotFound);
    }
    if host.kind(&dst.text).is_some() {
        return Err(Refusal::Exists);
    }
    if host.free(dir).map_err(Refusal::Failed)? < size.saturating_add(SPACE_KEPT) {
        return Err(Refusal::NoSpace);
    }
    let part = format!("{}{}", dst.text, cale::UNFINISHED);
    match host.kind(&part) {
        Some(Kind::Dir) => return Err(Refusal::Exists),
        // Left by a power cut in the middle of an earlier request.
        Some(Kind::File) => host.remove_unfinished(&part).map_err(Refusal::Failed)?,
        None => {}
    }
    host.create(&part).map_err(Refusal::Failed)?;
    let done = (|| {
        let mut at = 0u64;
        while at < size {
            let data = next(host, at)?;
            if data.is_empty() || at + data.len() as u64 > size {
                return Err(Refusal::Failed("sursa s-a schimbat in timpul copierii".into()));
            }
            host.append(&part, at, &data).map_err(Refusal::Failed)?;
            at += data.len() as u64;
        }
        if host.size(&part).map_err(Refusal::Failed)? != size || hash(host, &part)? != want {
            return Err(Refusal::Failed("recitit de pe disc, fisierul nu e acelasi".into()));
        }
        host.rename(&part, &dst.text).map_err(Refusal::Failed)
    })();
    if let Err(e) = done {
        let _ = host.remove_unfinished(&part);
        return Err(e);
    }
    Ok(Reply::Stored { bytes: size, sha256: want })
}

fn check_list(host: &dyn Host, text: &str) -> Result<Reply, Refusal> {
    if text.len() > READ_MAX || text.lines().count() > ROWS_MAX {
        return Err(Refusal::TooBig);
    }
    let rows: Vec<_> = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim()) // as `shell::auto` reads its list
        .filter(|r| !r.is_empty())
        .map(|r| (String::from(r), host.check_row(r, text)))
        .collect();
    if rows.is_empty() {
        return Err(Refusal::BadRequest("lista nu are niciun rand"));
    }
    Ok(Reply::Checked { rows, sha256: Sha256::digest(text.as_bytes()) })
}

/// P6-580: only the list `lista-verifica` saw (the same SHA-256), and only when every row is still accepted.
fn start_list(host: &mut dyn Host, text: &str, sha256: &str) -> Result<Reply, Refusal> {
    let checked = match check_list(host, text)? {
        Reply::Checked { rows, sha256 } => (rows, sha256),
        _ => unreachable!(),
    };
    let hex = mcp::hex(&checked.1);
    if !sha256.eq_ignore_ascii_case(&hex) {
        return Err(Refusal::BadRequest("sha256 nu e al acestui text: verifica intai lista cu lista-verifica si da sha256-ul primit"));
    }
    if let Some((row, Err(why))) = checked.0.iter().find(|r| r.1.is_err()) {
        return Err(Refusal::Refused(format!("randul `{}` e refuzat ({}); lista nu porneste", row, why)));
    }
    host.start_list(text, &hex).map(Reply::Power).map_err(Refusal::Refused)
}

fn journal(call: &Call, result: &Result<Reply, Refusal>) -> String {
    let what = match call {
        Call::Status | Call::Card | Call::CheckList { .. } => String::from("-"),
        Call::List { path, .. } | Call::Read { path, .. } | Call::Write { path, .. } => shown(path),
        Call::Copy { from, to } => format!("{} -> {}", shown(from), shown(to)),
        Call::Power(Power::Os) => String::from("os"),
        Call::Power(Power::Windows { minutes }) => format!("windows {} min", minutes),
        Call::Power(Power::Off) | Call::Queue(_) => String::from("-"),
        Call::StartList { sha256, .. } => format!("sha256 {}", shown(&sha256.chars().take(16).collect::<String>())),
        Call::Emergency { now, .. } => String::from(if *now { "opreste-acum" } else { "opreste" }),
        Call::Update { version } => shown(version),
    };
    let end = match result {
        Ok(Reply::Status(_)) => String::from("gata"),
        Ok(Reply::List { entries, total }) => format!("gata, {} din {}", entries.len(), total),
        Ok(Reply::Read { data, .. }) => format!("gata, {} octeti", data.len()),
        Ok(Reply::Stored { bytes, .. }) => format!("gata, {} octeti", bytes),
        Ok(Reply::Power(_)) => String::from(match call {
            Call::StartList { .. } => "gata, pornita",
            Call::Emergency { .. } => "gata, oprirea a inceput",
            Call::Update { .. } => "gata, actualizarea a inceput",
            Call::Queue(_) => "gata",
            _ => "gata, pregatit",
        }),
        Ok(Reply::Checked { rows, .. }) => format!("gata, {} primite, {} refuzate", rows.iter().filter(|r| r.1.is_ok()).count(), rows.iter().filter(|r| r.1.is_err()).count()),
        Err(e) => format!("REFUZAT: {}", e.text()),
    };
    format!("{} \u{b7} {} \u{b7} {}", call.tool(), what, end)
}

/// A path as the journal shows it: one line, at most 120 characters, whatever was asked.
fn shown(path: &str) -> String {
    let mut s: String = path.chars().take(120).map(|c| if cale::name_ok(c.encode_utf8(&mut [0; 4])) || matches!(c, '/' | '.' | ' ') { c } else { '?' }).collect();
    if path.chars().nth(120).is_some() {
        s.push('…');
    }
    s
}
