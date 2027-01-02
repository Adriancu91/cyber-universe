//! The Claude bridge's link (C-202 step b, P6-560): the OS calls the relay on the lab laptop (TUF, behind Tailscale Funnel), proves
//! that it knows the key, checks the relay's own proof, then answers the requests the relay passes on from claude.ai. What may
//! be asked is decided in `punte/` (the folders, the secrets, the limits); this file gives it the network, the files and the
//! journal. The form of the link: `punte/src/legatura.rs`.
//!
//! It starts at the console (`punte porneste`) or, P6-577 (C-206 p. 1, Adrian 22 Dec 12:09 "da"), by itself at boot when both the
//! key and the address are on the stick or the disk ([`start_at_boot`]); Settings > Pornire can turn the boot start off
//! (`pornire_punte = "oprit"`). Never from the automatic list or the hub.
//! It needs `punte.cheie` (the key shared with the relay, kernel-only) and the relay's address, the same `telecomanda.releu` the
//! remote screen uses; the two links are separate and may run together. Neither the key nor the address is ever logged.
//!
//! Every request leaves one line (tool, path, bytes, result; never content) in the log and in `/disk/raport/punte.txt`.
//!
//! P6-578 (C-206 p. 2, Adrian 22 Dec 12:13 "da"): `reporneste` and `opreste-calculatorul`. [`Machine::power`] only checks and
//! prepares ([`PENDING`]); once the answer has left, the link is closed, the journal gets its line, the disks are flushed and the
//! machine restarts or switches off ([`act`]). Never while the card works (`punte/`), nor in the first minute of a new version,
//! nor before the boot guard confirmed (a restart would end in Windows), nor during a cycle of tests.
//!
//! P6-580 (C-206 p. 3): `lista-porneste` (the list goes on the stick and runs in its own thread: `shell::coada_lista`, with
//! Adrian's key `permite-punte-lista`) and `coada-opreste` / `coada-porneste` (the bridge's pause of the hub's queue).
//!
//! P6-582 (C-206 p. 6): `opreste-urgent` = the hub's emergency stop, levels 1 and 2 (`shell::urgenta::from_bridge`).
//!
//! P6-591 (C-206, the centre's notes of 23 Dec 13:51 / 14:02): `copiaza` answers at once and copies on a thread of its own
//! ([`copy_thread`], one piece of `COPY_PIECE` bytes, then the processor is given up), so the bridge answers meanwhile; its
//! progress shows in `stare`, its end in the journal. One copy at a time; no restart, switch-off or update through the bridge
//! while it runs (that cut the 392 MB copy at 88 % on 23 Dec); the emergency stop still goes.
//!
//! P6-583 (C-206 p. 5): `placa` = the video card from the RAM copy of the last dashboard reading (`drivers::gpu_card`,
//! Cyber-GPU's `card_view`) and the processor's temperature (`hw::temp`, the thermal MSRs, read only). Nothing goes to the card.

use super::telecomanda;
use super::telecomanda_releu::{self as releu, PONG_MS, SILENCE_MS, now_ms, redial_s, span};
use super::tls_link::{self, Link};
use crate::fs;
use crate::sched::{self, Mutex};
use crate::shell::{auto, lucrare};
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use cyber_crypto::ct_eq;
use cyber_punte::legatura::{self, Reader, Said};
use cyber_punte::{Bridge, Call, CopyJob, Host, Kind, Power, Reply, cale, mcp};

/// Where the key is looked for, in order.
const KEY_FILES: &[&str] = &["/usb/punte.cheie", "/disk/punte.cheie"];
const JOURNAL: &str = "/disk/raport/punte.txt";
/// P6-561: past `JOURNAL_MAX` bytes the journal goes on in a new file; this one keeps the part before it (so two files at most).
const JOURNAL_OLD: &str = "/disk/raport/punte-vechi.txt";
const JOURNAL_MAX: u64 = 256 * 1024;
/// Failed proofs in a row after which the bridge stops until the next `punte porneste`.
#[cfg(not(feature = "qemu-test"))]
const WRONG_MAX: u32 = 10;
#[cfg(feature = "qemu-test")]
const WRONG_MAX: u32 = 3;
/// The relay's part of the proofs must come within this.
const PROOF_MS: u64 = 15_000;
/// The rest of a request whose first bytes are here.
const REST_MS: u64 = 30_000;
const SEND_MS: u64 = 60_000;
/// The certificate checks and the tools run deeper than a plain kernel thread's 16 KiB.
const STACK: usize = 128 * 1024;

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static START: Mutex<Option<(releu::Target, Vec<u8>)>> = Mutex::new(None);
static STATE: Mutex<State> = Mutex::new(State { linked_since: None, unlinked_since: 0, links: 0, requests: 0, wrong: 0, last_error: String::new() });
/// P6-578: a restart or a switch-off asked through the bridge, done once its answer has left.
static PENDING: Mutex<Option<Power>> = Mutex::new(None);
/// P6-584: an update asked through the bridge is under way (its thread has not returned).
static UPDATING: AtomicBool = AtomicBool::new(false);
/// P6-584: the release that thread puts in place.
static UPDATE_TAG: Mutex<String> = Mutex::new(String::new());
/// P6-591: the copy under way (taken by its thread), its progress line, and how the last one ended.
static COPY: Mutex<Option<CopyJob>> = Mutex::new(None);
static COPYING: AtomicBool = AtomicBool::new(false);
static COPY_NOW: Mutex<String> = Mutex::new(String::new());
static COPY_LAST: Mutex<String> = Mutex::new(String::new());
/// How long after the answer: the relay passes it on to claude.ai meanwhile.
const ACT_AFTER_MS: u64 = 2_000;
/// For the bar: 0 = off, 1 = started, 2 = linked.
static SHOWN: AtomicU32 = AtomicU32::new(0);

struct State {
    linked_since: Option<u64>,
    /// P6-575: since when there is no link (the start, or the last fall), for the journal and `punte stare`.
    unlinked_since: u64,
    links: u32,
    requests: u32,
    /// Failed proofs in a row.
    wrong: u32,
    last_error: String,
}

fn read_key() -> Result<(Vec<u8>, &'static str), String> {
    for &path in KEY_FILES {
        let Ok(mut raw) = fs::read_all(path) else { continue };
        let key = legatura::key(&raw).map(<[u8]>::to_vec);
        raw.fill(0);
        return key.map(|k| (k, path)).ok_or_else(|| format!("cheia din {} nu e buna: trebuie {}-{} caractere vizibile, fara spatii", path, legatura::KEY_MIN, legatura::KEY_MAX));
    }
    Err(format!("lipseste cheia: pune un fisier punte.cheie (cel putin {} de caractere) pe stick sau pe disc", legatura::KEY_MIN))
}

/// Starts calling the relay. The text says what happened (for the console), never the address.
pub fn start() -> Result<String, String> {
    start_from("pornita de la consola")
}

/// P6-577 (C-206 p. 1): at boot, with the key and the address both on the stick or the disk, the bridge calls the relay
/// with nobody at the keyboard. Without the key: nothing (the bridge was never set up here). `true` if it was asked.
#[cfg_attr(all(feature = "qemu-test", not(feature = "test-punte")), allow(dead_code))]
pub fn start_at_boot() -> bool {
    let present = |files: &[&str]| files.iter().any(|p| fs::kind(p).is_ok());
    let asked = present(KEY_FILES) && present(releu::FILES);
    if asked {
        sched::spawn(|| {
            // Without a network address yet it starts all the same: the calls go on until the network is there.
            super::wait_ready(30_000);
            match start_from("pornita singura la pornire") {
                Ok(_) => {}
                Err(why) => {
                    crate::warn!("{}", why);
                    note(&format!("nu a pornit singura la pornire: {}", why));
                }
            }
        });
    }
    asked
}

fn start_from(how: &str) -> Result<String, String> {
    let refuse = |why: String| format!("punte: {} (nu pornesc)", why);
    let (target, _) = releu::read_target().map_err(|why| format!("punte: {}", why))?;
    let (key, key_from) = read_key().map_err(refuse)?;
    if RUNNING.swap(true, Ordering::AcqRel) {
        return Err(String::from("punte: merge deja (`punte stare`)"));
    }
    *START.lock() = Some((target, key));
    *STATE.lock() = State { linked_since: None, unlinked_since: now_ms(), links: 0, requests: 0, wrong: 0, last_error: String::new() };
    STOP.store(false, Ordering::Release);
    SHOWN.store(1, Ordering::Release);
    // The only folders anything may be written in. Without them `scrie` and `copiaza` just say "nu exista".
    for dir in ["/disk/raport", cale::WRITE_DIR, "/usb/punte"] {
        let _ = fs::create_dirs(dir);
    }
    note(&format!("{} (cheia din {})", how, key_from));
    sched::spawn_with_stack(service, STACK);
    Ok(String::from("punte: porneste; `punte stare` arata legatura, `punte opreste` o opreste"))
}

/// Asks the bridge to end. `false` if it was not running.
pub fn stop() -> bool {
    let was = running();
    if was {
        STOP.store(true, Ordering::Release);
    }
    was
}

pub fn running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// For the desktop's bar: 0 = off (nothing is shown), 1 = started but without the relay, 2 = linked.
pub fn shown() -> u32 {
    SHOWN.load(Ordering::Acquire)
}

pub fn status() -> String {
    if !running() {
        let why = STATE.lock().last_error.clone();
        let why = if why.is_empty() { why } else { format!("; ultima eroare: {}", why) };
        return format!("punte: oprita (`punte porneste`; cheia: punte.cheie, adresa: telecomanda.releu, pe stick sau pe disc){}", why);
    }
    let s = STATE.lock();
    let what = match s.linked_since {
        Some(t) => format!("legata de {}", span(now_ms().saturating_sub(t))),
        None => format!("nelegata de {} (sun din nou singura, la cel mult {} min)", span(now_ms().saturating_sub(s.unlinked_since)), redial_s(u32::MAX) / 60),
    };
    format!("punte: {}; cereri: {}, legaturi: {}; ultima eroare: {}", what, s.requests, s.links, if s.last_error.is_empty() { "niciuna" } else { &s.last_error })
}

/// (links, requests, failed proofs in a row, last error), for the self-test.
#[cfg(any(feature = "test-punte", feature = "test-punte-tine"))]
pub fn counters() -> (u32, u32, u32, String) {
    let s = STATE.lock();
    (s.links, s.requests, s.wrong, s.last_error.clone())
}

/// One line in the log and in the journal on the disk.
/// P6-580: a line in the bridge's journal from the list it started.
pub fn note_from_list(line: &str) {
    note(line);
}

fn note(line: &str) {
    crate::info!("punte: {}", line);
    let text = format!("{} \u{b7} {}\n", auto::now_text(), line);
    if fs::size(JOURNAL).is_ok_and(|n| n > JOURNAL_MAX) {
        let _ = fs::remove(JOURNAL_OLD);
        if let Err(e) = fs::rename(JOURNAL, JOURNAL_OLD) {
            crate::warn!("punte: jurnalul {} nu s-a putut muta: {}", JOURNAL, e.message());
        }
    }
    let _ = fs::create(JOURNAL, fs::Kind::File);
    let written = fs::size(JOURNAL).and_then(|at| fs::write(JOURNAL, at, text.as_bytes())).and_then(|_| fs::flush(JOURNAL));
    if let Err(e) = written {
        crate::warn!("punte: jurnalul {} nu s-a scris: {}", JOURNAL, e.message());
    }
}

/// How a link ended.
enum End {
    /// The relay had us and both proofs were good, then the link fell.
    Fell(String),
    /// It never came so far.
    Refused(String),
    /// One of the two proofs failed: the keys differ.
    WrongKey(&'static str),
}

fn service() {
    let Some((target, mut key)) = START.lock().take() else { return ended() };
    let mut bridge = Bridge::new(); // one for all links: calling again does not start the minute's count anew
    let mut fails = 0u32;
    let mut last = String::new();
    while !STOP.load(Ordering::Acquire) {
        let end = tls_link::with_tls(&target.host, target.address, target.port, |link| talk(link, &target.host, &key, &mut bridge)).unwrap_or_else(End::Refused);
        let linked_for = {
            let mut s = STATE.lock();
            let since = s.linked_since.take();
            if since.is_some() {
                s.unlinked_since = now_ms();
            }
            since.map(|t| now_ms().saturating_sub(t))
        };
        SHOWN.store(1, Ordering::Release);
        if let Some(what) = PENDING.lock().take() {
            act(what);
        }
        if STOP.load(Ordering::Acquire) {
            break;
        }
        let mut fell = false;
        let why = match end {
            End::Fell(why) => {
                fails = 0;
                last.clear();
                fell = true;
                format!("legatura a cazut ({})", why)
            }
            End::Refused(why) => {
                fails += 1;
                why
            }
            End::WrongKey(who) => {
                fails += 1;
                let wrong = {
                    let mut s = STATE.lock();
                    s.wrong += 1;
                    s.wrong
                };
                note(&format!("cheie gresita ({}), {} la rand", who, wrong));
                if wrong >= WRONG_MAX {
                    STATE.lock().last_error = format!("{} chei gresite la rand", wrong);
                    note(&format!("{} chei gresite la rand: ma opresc pana la `punte porneste`", wrong));
                    break;
                }
                format!("cheie gresita ({})", who)
            }
        };
        let wait = redial_s(fails.max(1));
        // The same refusal for hours (the laptop is off): after the first ones, about one line an hour. P6-575: in the journal
        // on the disk too, so a fall and the calls after it are still there after a restart.
        if fell {
            let held = linked_for.map(|ms| format!(" dupa {} legata", span(ms))).unwrap_or_default();
            note(&format!("{}{}; refac in {} s (incercarea {})", why, held, wait, fails.max(1)));
        } else if why != last || fails <= 7 || fails % 12 == 0 {
            note(&format!("{}; refac in {} s (incercarea {})", why, wait, fails.max(1)));
        }
        last.clone_from(&why);
        STATE.lock().last_error = why;
        let until = now_ms() + wait * 1000;
        while now_ms() < until && !STOP.load(Ordering::Acquire) {
            sched::sleep_ms(100);
        }
    }
    key.fill(0);
    ended();
    note("oprita");
}

fn ended() {
    SHOWN.store(0, Ordering::Release);
    RUNNING.store(false, Ordering::Release);
}

/// One link, from the request to its end.
fn talk(link: &mut Link, host: &str, key: &[u8], bridge: &mut Bridge) -> End {
    let mut said = Reader::new();
    match releu::open(link, host, legatura::PATH, legatura::UPGRADE, &STOP) {
        Ok(rest) => said.feed(&rest),
        Err(why) => return End::Refused(why),
    }
    if let Err(end) = prove(link, &mut said, key) {
        return end;
    }
    let (links, unlinked) = {
        let mut s = STATE.lock();
        s.wrong = 0;
        s.links += 1;
        s.linked_since = Some(now_ms());
        (s.links, now_ms().saturating_sub(s.unlinked_since))
    };
    SHOWN.store(2, Ordering::Release);
    let (dns, tcp, tls) = link.times;
    crate::info!("punte: legata (DNS {} ms, TCP {} ms, TLS {} ms, certificat si cheie verificate)", dns, tcp, tls);
    note(&format!("legatura {}: legata dupa {} fara releu", links, span(unlinked)));
    End::Fell(serve(link, &mut said, bridge))
}

/// The two proofs. The relay speaks first; our key never travels.
fn prove(link: &mut Link, said: &mut Reader, key: &[u8]) -> Result<(), End> {
    let deadline = now_ms() + PROOF_MS;
    let refused = |why: &str| End::Refused(String::from(why));
    let mut nonces: Option<([u8; 32], [u8; 32])> = None;
    loop {
        while let Some(what) = said.next().map_err(refused)? {
            match (what, &nonces) {
                (Said::Ping, _) => link.send(b"pong\n").map_err(End::Refused)?,
                (Said::Wait(relay), None) => {
                    let mut os = [0; 32];
                    crate::random::fill(&mut os);
                    link.send(legatura::os_line(key, &relay, &os).as_bytes()).map_err(End::Refused)?;
                    nonces = Some((relay, os));
                }
                (Said::Relay(proof), Some((relay, os))) => {
                    if !ct_eq(&proof, &legatura::relay_proof(key, relay, os)) {
                        return Err(End::WrongKey("dovada releului nu se potriveste"));
                    }
                    said.trust();
                    return Ok(());
                }
                (Said::WrongKey, Some(_)) => return Err(End::WrongKey("releul nu primeste dovada noastra")),
                (Said::Pong | Said::Other, _) => {}
                _ => return Err(refused("releul nu respecta ordinea dovezilor")),
            }
        }
        match releu::next(link, deadline, &STOP) {
            Ok(Some(d)) => said.feed(&d),
            Ok(None) => return Err(refused("releul nu a dovedit cheia la timp")),
            Err(why) => return Err(End::Refused(why)),
        }
    }
}

/// Answers requests, one at a time, until the link ends; why it ended.
fn serve(link: &mut Link, said: &mut Reader, bridge: &mut Bridge) -> String {
    let version = crate::versiune::running().unwrap_or_else(|| String::from("necunoscuta"));
    let mut heard = now_ms();
    let mut pinged = None;
    loop {
        loop {
            if STOP.load(Ordering::Acquire) {
                return String::from("oprita");
            }
            let what = match said.next() {
                Ok(Some(what)) => what,
                Ok(None) => break,
                Err(why) => return String::from(why),
            };
            let sent = match what {
                Said::Ping => link.send_within(b"pong\n", SEND_MS),
                Said::Request { number, head, body } => {
                    let (status, body) = answer(bridge, version.trim(), &head, &body);
                    let sent = link.send_within(&legatura::answer(number, status, &body), SEND_MS);
                    if sent.is_ok() && PENDING.lock().is_some() {
                        return String::from("repornire / oprire ceruta prin punte");
                    }
                    sent
                }
                Said::Pong | Said::Other => Ok(()),
                Said::Wait(_) | Said::Relay(_) | Said::WrongKey => return String::from("releul a reluat dovezile"),
            };
            if let Err(why) = sent {
                return why;
            }
            heard = now_ms();
            pinged = None;
        }
        let until = match pinged {
            _ if said.partial() => heard + REST_MS,
            None => heard + SILENCE_MS,
            Some(at) => at + PONG_MS,
        };
        match releu::next(link, until, &STOP) {
            Ok(Some(d)) => {
                said.feed(&d);
                heard = now_ms();
            }
            Ok(None) if STOP.load(Ordering::Acquire) => return String::from("oprita"),
            Ok(None) if said.partial() => return String::from("o cerere a ramas neterminata"),
            Ok(None) if pinged.is_some() => return format!("fara pong {} s", PONG_MS / 1000),
            Ok(None) => {
                if let Err(why) = link.send(b"ping\n") {
                    return why;
                }
                pinged = Some(now_ms());
            }
            Err(why) => return why,
        }
    }
}

fn answer(bridge: &mut Bridge, version: &str, head: &[u8], body: &[u8]) -> (u16, String) {
    STATE.lock().requests += 1;
    let Some((method, headers)) = legatura::head(head) else {
        crate::warn!("punte: cerere cu antete gresite, refuzata");
        return (400, String::new());
    };
    let r = mcp::answer(bridge, &mut Machine, version, &mcp::Request { method, headers: &headers, body });
    if let Some(line) = &r.journal {
        note(line);
    }
    (r.status, r.body)
}

/// P6-578: the restart or the switch-off asked through the bridge (its answer has left, the link is closed).
fn act(what: Power) {
    let (doing, how) = match what {
        Power::Os => ("repornesc acum", "reporneste"),
        Power::Windows { .. } => ("repornesc acum in Windows", "reporneste"),
        Power::Off => ("opresc calculatorul acum", "opreste"),
    };
    note(&format!("{} (cerut prin punte)", doing));
    sched::sleep_ms(ACT_AFTER_MS);
    let flushed = fs::flush_all();
    crate::info!("punte: {}: {}", how, flushed);
    match what {
        Power::Off => {
            if let Err(why) = crate::power::power_off() {
                note(&format!("nu s-a oprit: {}; puntea suna din nou", why));
            }
        }
        _ => crate::power::reboot(None),
    }
}

/// P6-578: why a restart or a switch-off cannot be prepared now (besides the card, which `punte/` checks).
fn power_refused(what: Power) -> Option<String> {
    if COPYING.load(Ordering::Acquire) {
        return Some(format!("o copie prin punte e in lucru ({}); dupa capatul ei", COPY_NOW.lock().as_str()));
    }
    if crate::revenire::confirming("/usb") {
        return Some(String::from("versiunea noua e in primul ei minut (inca neconfirmata); incearca peste un minut"));
    }
    if crate::shell::ciclu::in_progress() {
        return Some(String::from("ruleaza un ciclu de probe; dupa capatul lui"));
    }
    if what == Power::Os && crate::pornire::guard_pending() {
        return Some(String::from("garda pornirii nu a confirmat inca (primul minut): o repornire acum ar intra in Windows; incearca peste un minut"));
    }
    if what == Power::Off && crate::acpi::fadt::sleep_s5().is_none() {
        return Some(String::from("acest calculator nu se poate opri din OS (ACPI fara _S5_); `reporneste` merge"));
    }
    if let Power::Windows { .. } = what
        && let Err(why) = crate::shell::coada::windows_ready()
    {
        return Some(why);
    }
    None
}

/// This computer, as the bridge's tools see it.
struct Machine;

fn text(e: fs::FsError) -> String {
    String::from(e.message())
}

impl Host for Machine {
    fn now_s(&self) -> u64 {
        now_ms() / 1000
    }

    fn busy(&self) -> bool {
        telecomanda::board_running() || auto::list_in_loop() || auto::list_open() || crate::shell::coada_lista::bridge_list() || lucrare::running_job().is_some()
    }

    fn is_secret(&self, lower: &str) -> bool {
        crate::proc::rights::is_secret_anywhere(lower)
    }

    fn status(&self) -> String {
        let mut s = telecomanda::state_line();
        s.push_str(if auto::list_in_loop() || crate::shell::coada_lista::bridge_list() {
            "\nlista automata: ruleaza"
        } else if auto::list_open() {
            "\nlista automata: se deschide sau se inchide (raportul, agentul veghe); apoi repornirea"
        } else {
            "\nlista automata: nu ruleaza"
        });
        if let Some(job) = lucrare::running_job() {
            s.push_str(&format!("\nlucrare in curs: {}", job));
        }
        if crate::shell::urgenta::stop_asked() {
            s.push_str("\noprire de urgenta: in curs (la capat calculatorul reporneste)");
        }
        s.push_str(&copy_line());
        s.push('\n');
        s.push_str(&crate::shell::coada::state_text());
        for at in ["/disk", "/usb", "/usb2"] {
            if let Ok(Some((total, free))) = fs::space(at) {
                s.push_str(&format!("\n{}: {} MiB liberi din {}", at, free >> 20, total >> 20));
            }
        }
        if fs::started_from_own_disk() {
            s.push_str("\nOS-ul a pornit de pe discul propriu: /usb e acel disc, stick-ul e /usb2");
        }
        s
    }

    fn card(&self) -> String {
        card_text()
    }

    fn kind(&self, path: &str) -> Option<Kind> {
        fs::kind(path).ok().map(kind)
    }

    fn list(&self, path: &str) -> Result<Vec<(String, Kind)>, String> {
        Ok(fs::list(path).map_err(text)?.into_iter().map(|(name, k)| (name, kind(k))).collect())
    }

    fn size(&self, path: &str) -> Result<u64, String> {
        fs::size(path).map_err(text)
    }

    fn read(&self, path: &str, offset: u64, buf: &mut [u8]) -> Result<usize, String> {
        fs::read(path, offset, buf).map_err(text)
    }

    fn free(&self, path: &str) -> Result<u64, String> {
        let (_, free) = fs::space(path).map_err(text)?.ok_or("locul liber nu se poate afla")?;
        // The test disk is smaller than the space the bridge always leaves; that rule is tested in `punte/tests`.
        Ok(if cfg!(any(feature = "test-punte", feature = "test-punte-tine")) { free + cyber_punte::SPACE_KEPT } else { free })
    }

    fn create(&mut self, path: &str) -> Result<(), String> {
        fs::create(path, fs::Kind::File).map_err(text)
    }

    fn append(&mut self, path: &str, offset: u64, data: &[u8]) -> Result<(), String> {
        match fs::write(path, offset, data).map_err(text)? {
            n if n == data.len() => Ok(()),
            _ => Err(String::from("scriere incompleta")),
        }
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        // The file system refuses an existing `to` as well.
        if fs::kind(to).is_ok() {
            return Err(String::from("exista deja"));
        }
        fs::flush(from).map_err(text)?;
        fs::rename(from, to).map_err(text)?;
        fs::flush(to).map_err(text)
    }

    fn remove_unfinished(&mut self, path: &str) -> Result<(), String> {
        if !path.to_ascii_lowercase().ends_with(cale::UNFINISHED) {
            return Err(String::from("puntea nu sterge"));
        }
        fs::remove(path).map_err(text)
    }

    fn check_row(&self, row: &str, list: &str) -> Result<(), String> {
        auto::check_row(row, list)
    }

    fn power(&mut self, what: Power) -> Result<String, String> {
        if let Some(why) = power_refused(what) {
            return Err(why);
        }
        let mut pending = PENDING.lock();
        if pending.is_some() {
            return Err(String::from("o repornire / oprire e deja ceruta"));
        }
        let text = match what {
            Power::Os => String::from(
                "repornesc in Cyber Universe dupa acest raspuns (cateva secunde); legatura se inchide si puntea suna din nou dupa pornire. \
Daca firmware-ul porneste intai alt disc (de ex. Windows), calculatorul ajunge acolo.",
            ),
            Power::Windows { minutes } => {
                // The queue's own way (P6-461): the request on the stick, the guard disarmed, "Windows" the default.
                crate::pornire::leave_for_windows("/usb", 0, minutes)?;
                format!("repornesc in Windows dupa acest raspuns, cererea Q-0 pentru {} min; intoarcerea o face bucla-automata.ps1 inapoi", minutes)
            }
            Power::Off => String::from("opresc calculatorul dupa acest raspuns (cateva secunde); porneste din nou doar de la buton sau din BIOS"),
        };
        *pending = Some(what);
        Ok(text)
    }

    fn start_list(&mut self, text: &str, sha: &str) -> Result<String, String> {
        if PENDING.lock().is_some() {
            return Err(String::from("o repornire / oprire e deja ceruta"));
        }
        crate::shell::coada_lista::start_for_bridge(text, sha)
    }

    fn queue(&mut self, on: bool) -> Result<String, String> {
        crate::shell::coada::pause(on)
    }

    fn emergency(&mut self, now: bool, reason: &str) -> Result<String, String> {
        if PENDING.lock().is_some() {
            return Err(String::from("o repornire / oprire e deja ceruta"));
        }
        crate::shell::urgenta::from_bridge(now, reason)
    }

    fn update(&mut self, version: &str) -> Result<String, String> {
        let mut pending = PENDING.lock();
        if pending.is_some() {
            return Err(String::from("o repornire / oprire e deja ceruta"));
        }
        if let Some(why) = update_refused() {
            return Err(why);
        }
        if UPDATING.swap(true, Ordering::AcqRel) {
            return Err(String::from("o actualizare prin punte e deja in curs"));
        }
        let tag = String::from(version);
        let disk = if fs::started_from_own_disk() { "discul propriu (SSD-ul Kingston)" } else { "stick" };
        let text = format!(
            "actualizez la {} pe {} dupa acest raspuns: descarc, verific semnatura si fiecare fisier, apoi repornesc in ea. Daca nu se confirma la prima pornire, \
revine singur la versiunea de acum. Capatul: /disk/raport/punte.txt (randurile `actualizeaza {}: ...`).",
            tag, disk, tag
        );
        drop(pending);
        *UPDATE_TAG.lock() = tag;
        sched::spawn_system(update_thread);
        Ok(text)
    }

    fn start_copy(&mut self, job: CopyJob) -> Result<String, String> {
        if PENDING.lock().is_some() || UPDATING.load(Ordering::Acquire) {
            return Err(String::from("o repornire / oprire / actualizare e deja ceruta"));
        }
        if COPYING.swap(true, Ordering::AcqRel) {
            return Err(format!("o copie prin punte e deja in lucru ({}); una odata", COPY_NOW.lock().as_str()));
        }
        let text = format!(
            "copia a inceput: {} MiB, {} -> {}. Merge singura, bucata cu bucata; puntea raspunde intre timp. Mersul: `stare` (randul `copie prin punte`); \
capatul: /disk/raport/punte.txt (randul `copiaza ... gata` sau `REFUZAT`).",
            job.size() >> 20,
            cyber_punte::shown(job.from()),
            cyber_punte::shown(job.to())
        );
        *COPY_NOW.lock() = job.progress();
        *COPY.lock() = Some(job);
        sched::spawn_system(copy_thread);
        Ok(text)
    }
}

/// P6-591: the copy asked through the bridge, one piece at a time; between pieces the processor goes to the others (the
/// bridge's own thread among them), and every file system call takes its lock on its own.
fn copy_thread() {
    let Some(mut job) = COPY.lock().take() else {
        COPYING.store(false, Ordering::Release);
        return;
    };
    let call = Call::Copy { from: String::from(job.from()), to: String::from(job.to()) };
    let begun = now_ms();
    let result = loop {
        match job.step(&mut Machine) {
            Ok(Some(reply)) => break Ok(reply),
            Ok(None) => {
                let s = now_ms().saturating_sub(begun).max(1);
                let (done, _) = job.work();
                *COPY_NOW.lock() = format!("{}, {} KiB/s", job.progress(), done * 1000 / 1024 / s);
                sched::yield_now();
            }
            Err(e) => break Err(e),
        }
    };
    let took = now_ms().saturating_sub(begun) / 1000;
    let mut line = cyber_punte::journal(&call, &result);
    if let Ok(Reply::Stored { sha256, .. }) = &result {
        line.push_str(&format!(", sha256 {}..., {} s", &mcp::hex_of(sha256)[..16], took));
    } else {
        line.push_str(&format!(", dupa {} s", took));
    }
    note(&line);
    *COPY_LAST.lock() = line;
    COPY_NOW.lock().clear();
    COPYING.store(false, Ordering::Release);
}

/// P6-591: the line of `stare` about the bridge's copy (empty when there never was one since the boot).
fn copy_line() -> String {
    if COPYING.load(Ordering::Acquire) {
        return format!("\ncopie prin punte: in lucru, {}", COPY_NOW.lock().as_str());
    }
    let last = COPY_LAST.lock();
    if last.is_empty() { String::new() } else { format!("\ncopie prin punte: nu e niciuna in lucru; ultima: {}", last.as_str()) }
}

/// P6-584: the update asked through the bridge, on its own thread once the answer has left.
fn update_thread() {
    sched::sleep_ms(ACT_AFTER_MS);
    let tag = UPDATE_TAG.lock().clone();
    note(&format!("actualizeaza {}: incepe (cerut prin punte)", tag));
    let text = crate::shell::ciclu::start_bridge(&tag); // returns only when no new version was started
    note(&format!("actualizeaza {}: {}", tag, crate::shell::ciclu::last_line(&text)));
    UPDATING.store(false, Ordering::Release);
}

/// P6-584 (C-206 p. 4): why the signed update cannot start now: the guards of a restart (the new version's first minute, a
/// cycle, the boot guard), the queue's own for `actualizare` (the signing key, a restart that comes back into the OS, a job or
/// a board command), an automatic list, an emergency stop.
fn update_refused() -> Option<String> {
    if let Some(why) = power_refused(Power::Os) {
        return Some(why);
    }
    if crate::shell::auto::list_in_loop() {
        return Some(String::from("ruleaza o lista automata; dupa capatul ei"));
    }
    if crate::shell::urgenta::stop_asked() {
        return Some(String::from("o oprire de urgenta e in curs"));
    }
    crate::shell::coada::update_blocked().map(|(why, next)| format!("{} ({})", why, next))
}

/// P6-583: the text of `placa`: the card (memory only) and the processor's temperature (two sensors read, nothing written).
pub fn card_text() -> String {
    let mut s = crate::drivers::gpu_card::bridge_text();
    s.push('\n');
    s.push_str(&crate::hw::temp::line());
    s
}

fn kind(k: fs::Kind) -> Kind {
    if k == fs::Kind::Dir { Kind::Dir } else { Kind::File }
}
