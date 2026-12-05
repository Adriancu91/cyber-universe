//! Coada #44 (P6-TUF-46): the system's history over the last 24 hours — the processor's temperature (`temp`, reads
//! only), the memory in use and the processor's load — one sample a minute, written for the monitor to read.
//!
//! - `/etc/istoric-sistem.txt` (in memory) is rewritten at every sample: the monitor's "Ultimele 24 h" view reads it;
//! - `/disk/config/istoric-sistem.txt` gets the same text every 10 samples (only when the disk is marked for writing),
//!   so a restart keeps the day: at start the saved samples younger than 24 h are taken back.
//!
//! Format (text, one sample per line after a comment line):
//! `<minut unix> <temperatura °C sau -> <memorie folosita MiB> <memorie totala MiB> <procesor %>`.
//! Without a clock the minute is counted from boot (marked `b` before the number) and nothing is saved.
//! Inspiration (ideas only): the history graphs of desktop system monitors and of `sar`-like collectors.

use crate::sched::Mutex;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// 24 hours of one sample a minute.
pub const KEEP: usize = 24 * 60;
pub const LIVE: &str = "/etc/istoric-sistem.txt";
pub const SAVED: &str = "/disk/config/istoric-sistem.txt";
const HEADER: &str = "# istoric-sistem 1: minut temperatura_C memorie_MiB memorie_totala_MiB procesor_%\n";
/// Samples between two writes to the disk.
const SAVE_EVERY: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Minutes since 1970 (UTC as the clock keeps it), or since boot when `boot` is set.
    pub minute: u64,
    pub boot: bool,
    pub temp: Option<u32>,
    pub mem_mib: u32,
    pub total_mib: u32,
    pub cpu: u8,
}

static SAMPLES: Mutex<VecDeque<Sample>> = Mutex::new(VecDeque::new());
static STARTED: AtomicBool = AtomicBool::new(false);
static INTERVAL_MS: AtomicU64 = AtomicU64::new(60_000);

pub fn line(s: &Sample) -> String {
    let t = s.temp.map(|t| format!("{}", t)).unwrap_or_else(|| String::from("-"));
    format!("{}{} {} {} {} {}\n", if s.boot { "b" } else { "" }, s.minute, t, s.mem_mib, s.total_mib, s.cpu)
}

pub fn text(samples: &[Sample]) -> String {
    let mut out = String::from(HEADER);
    for s in samples {
        out.push_str(&line(s));
    }
    out
}

/// The samples of a history text; lines that do not parse are skipped.
pub fn parse(text: &str) -> Vec<Sample> {
    let mut v = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() != 5 || l.starts_with('#') {
            continue;
        }
        let (boot, m) = match f[0].strip_prefix('b') {
            Some(m) => (true, m),
            None => (false, f[0]),
        };
        let (Ok(minute), Ok(mem_mib), Ok(total_mib), Ok(cpu)) = (m.parse(), f[2].parse(), f[3].parse(), f[4].parse::<u8>()) else {
            continue;
        };
        let temp = if f[1] == "-" { None } else { f[1].parse().ok() };
        v.push(Sample { minute, boot, temp, mem_mib, total_mib, cpu: cpu.min(100) });
    }
    v
}

/// What stays of saved samples at minute `now`: clock samples of the last 24 h (not from the future), in order.
pub fn recent(mut v: Vec<Sample>, now: u64) -> Vec<Sample> {
    v.retain(|s| !s.boot && s.minute + KEEP as u64 > now && s.minute <= now + 1);
    v.sort_by_key(|s| s.minute);
    v.dedup_by_key(|s| s.minute);
    v
}

/// The clock's minute since 1970, if there is a clock.
fn clock_minute() -> Option<u64> {
    let t = crate::drivers::rtc::now()?;
    let days = crate::shell::copii::days_from_civil(t.year as i64, t.month as i64, t.day as i64);
    (days > 0).then(|| days as u64 * 1440 + t.hour as u64 * 60 + t.minute as u64)
}

/// One sample now; `prev` = (uptime ms, idle ticks) of the previous one, for the processor's load.
fn take(prev: &mut (u64, u64)) -> Sample {
    use crate::mem::{frame, map::PAGE_SIZE};
    let up = crate::time::uptime_ms().unwrap_or(0);
    let idle = crate::sched::cpu_ticks(crate::sched::IDLE).unwrap_or(0);
    let hz = crate::arch::x86_64::apic::HZ;
    let elapsed = (up.saturating_sub(prev.0) * hz / 1000).max(1);
    let cpu = if prev.0 == 0 { 0 } else { 100u64.saturating_sub(idle.saturating_sub(prev.1) * 100 / elapsed).min(100) };
    *prev = (up, idle);
    let used = frame::used_frames() * PAGE_SIZE;
    let total = used + frame::free_frames() * PAGE_SIZE;
    let (minute, boot) = match clock_minute() {
        Some(m) => (m, false),
        None => (up / 60_000, true),
    };
    Sample { minute, boot, temp: super::temp::read().ok().and_then(|r| r.hottest()), mem_mib: (used >> 20) as u32, total_mib: (total >> 20) as u32, cpu: cpu as u8 }
}

/// Rewrites a whole file (errors returned, the old file is gone only if the new one could be created).
fn put(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = crate::fs::remove(path);
    crate::fs::create(path, crate::fs::Kind::File).map_err(|e| format!("{}: {}", path, e.message()))?;
    match crate::fs::write(path, 0, data) {
        Ok(n) if n == data.len() => Ok(()),
        Ok(n) => Err(format!("{}: scris {} din {} octeti", path, n, data.len())),
        Err(e) => Err(format!("{}: {}", path, e.message())),
    }
}

/// Starts the recorder (once): a sample every `interval_ms` (60 000 normally; shorter in a test).
pub fn start(interval_ms: u64) {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    INTERVAL_MS.store(interval_ms.max(10), Ordering::Relaxed);
    if let (Ok(b), Some(now)) = (crate::fs::read_all(SAVED), clock_minute()) {
        let old = recent(parse(&String::from_utf8_lossy(&b)), now);
        crate::info!("istoric: {} masuratori din ultimele 24 h luate din {}", old.len(), SAVED);
        SAMPLES.lock().extend(old);
    }
    crate::sched::spawn_system(|| {
        let mut prev = (0, 0);
        let mut n = 0u64;
        let mut save_error = String::new();
        loop {
            let s = take(&mut prev);
            let all = {
                let mut q = SAMPLES.lock();
                if q.back().is_some_and(|b| b.boot == s.boot && b.minute == s.minute) {
                    q.pop_back(); // two samples in one minute (a short interval): the newest stands for it
                }
                q.push_back(s);
                while q.len() > KEEP {
                    q.pop_front();
                }
                text(q.make_contiguous())
            };
            let _ = put(LIVE, all.as_bytes());
            n += 1;
            if n % SAVE_EVERY == 0 && !s.boot && crate::fs::kind("/disk/config").is_ok() {
                match put(SAVED, all.as_bytes()) {
                    Ok(()) => {
                        let _ = crate::fs::flush("/disk");
                        save_error.clear();
                    }
                    Err(e) if e != save_error => {
                        crate::warn!("istoric: nu pot salva pe disc: {}", e);
                        save_error = e;
                    }
                    Err(_) => {}
                }
            }
            crate::sched::sleep_ms(INTERVAL_MS.load(Ordering::Relaxed));
        }
    });
    crate::info!("istoric: temperatura si memoria inregistrate la {} s, ultimele 24 h ({})", interval_ms / 1000, LIVE);
}
