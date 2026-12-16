//! Unified kernel log: every message goes to the serial port and, once it exists, to the screen console.
//!
//! Format: `[  12.345] INFO  module: message` (time in seconds since boot; `-.---` until the timer exists).

use core::fmt::{self, Write};

#[allow(dead_code)] // every level is part of the public log API, even if not all are used yet
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERR",
        }
    }

    fn color(self) -> u32 {
        match self {
            Level::Debug => 0x0080_8890,
            Level::Info => crate::gfx::console::FOREGROUND,
            Level::Warn => 0x00FF_C040,
            Level::Error => 0x00FF_5050,
        }
    }
}

/// Lowest level that is printed. Debug messages only appear in debug builds.
const MIN_LEVEL: Level = if cfg!(debug_assertions) { Level::Debug } else { Level::Info };

/// Small fixed buffer so one log line is formatted once and sent to both outputs.
struct LineBuf {
    buf: [u8; 256],
    len: usize,
}

impl Write for LineBuf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let room = self.buf.len() - self.len;
        let n = s.len().min(room);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

impl LineBuf {
    fn as_str(&self) -> &str {
        // Truncation may cut a multi-byte character; keep only the valid prefix.
        match core::str::from_utf8(&self.buf[..self.len]) {
            Ok(s) => s,
            Err(e) => core::str::from_utf8(&self.buf[..e.valid_up_to()]).unwrap_or(""),
        }
    }
}

/// ERR lines logged since boot (the shell writes an automatic report when this grows, P6-22).
static ERRORS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

pub fn error_count() -> usize {
    ERRORS.load(core::sync::atomic::Ordering::Relaxed)
}

/// P6-351 step 6: the uptime of the last logged line (serial or ring); the watchdog of a cycle is fed only while the
/// test still writes lines (`hw::tco`).
static LAST_LINE_MS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// P6-439 (C-197, note 11 Dec 16:30): a long job's step counts as a sign of life for the watchdog's feeding thread
/// (`hw::tco`), as a written line does: a 2-hour or night run that writes no line for 30 min (only its report rows)
/// is still alive while its steps go on, so the watchdog on its own core does not restart it.
pub fn mark_alive() {
    if let Some(ms) = crate::time::uptime_ms() {
        note_line_ms(ms);
    }
}

/// P6-448 (CI 683): the time of the last line never goes back. Two cores writing at once could store an older time
/// after a newer one (each reads the clock, then stores); `fetch_max` keeps the newest.
fn note_line_ms(ms: u64) {
    LAST_LINE_MS.fetch_max(ms, core::sync::atomic::Ordering::Relaxed);
}

pub fn last_line_ms() -> u64 {
    LAST_LINE_MS.load(core::sync::atomic::Ordering::Relaxed)
}

#[doc(hidden)]
pub fn _log(level: Level, args: fmt::Arguments) {
    write_line(level, args, true);
}

/// P6-506: an INFO line on the serial port and in the ring, but not on the screen (the middle of a very long list).
pub fn off_screen(args: fmt::Arguments) {
    write_line(Level::Info, args, false);
}

fn write_line(level: Level, args: fmt::Arguments, screen: bool) {
    if level < MIN_LEVEL {
        return;
    }
    let mut line = LineBuf { buf: [0; 256], len: 0 };
    match crate::time::uptime_ms() {
        Some(ms) => {
            note_line_ms(ms);
            let _ = write!(line, "[{:>4}.{:03}] ", ms / 1000, ms % 1000);
        }
        None => {
            let _ = line.write_str("[   -.---] ");
        }
    }
    let _ = write!(line, "{:<5} {}\n", level.label(), args);
    let text = line.as_str();
    if level == Level::Error {
        ERRORS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }

    crate::drivers::serial::write_str(text);
    remember(text);
    if !screen {
        return;
    }
    crate::gfx::console::output(|c| {
        if let Some(c) = c {
            let old = c.color;
            c.color = level.color();
            let _ = c.write_str(text);
            c.color = old;
        }
    });
}

/// P6-98 (C-148 point 1): an INFO line kept only in the ring (`log` in the shell shows it), not sent to the serial
/// port or the screen — for the routine rows of the gpu journal, which cost ~4 ms each on those outputs (os-308).
pub fn ring_only(args: fmt::Arguments) {
    let mut line = LineBuf { buf: [0; 256], len: 0 };
    match crate::time::uptime_ms() {
        Some(ms) => {
            note_line_ms(ms);
            let _ = write!(line, "[{:>4}.{:03}] ", ms / 1000, ms % 1000);
        }
        None => {
            let _ = line.write_str("[   -.---] ");
        }
    }
    let _ = write!(line, "{:<5} {}\n", Level::Info.label(), args);
    remember(line.as_str());
}

/// The last 64 KiB of the log, kept in memory for `log` in the shell (no serial port on a laptop).
const RING: usize = 64 * 1024;
struct Ring {
    buf: core::cell::UnsafeCell<[u8; RING]>,
    /// Total bytes ever written (the position in `buf` is `written % RING`).
    written: core::sync::atomic::AtomicUsize,
    busy: core::sync::atomic::AtomicBool,
}
// SAFETY: `buf` is only touched while `busy` is held (taken with compare_exchange; never waited for).
unsafe impl Sync for Ring {}
static LOG: Ring = Ring {
    buf: core::cell::UnsafeCell::new([0; RING]),
    written: core::sync::atomic::AtomicUsize::new(0),
    busy: core::sync::atomic::AtomicBool::new(false),
};

/// Runs `f` with the ring (interrupts off while it is held, so an interrupt on this processor never finds it taken;
/// another processor waits a little; after a fault in the middle of a line the line is skipped, never waited for).
fn with_ring<R>(f: impl FnOnce(&mut [u8; RING], &core::sync::atomic::AtomicUsize) -> R) -> Option<R> {
    let irq = crate::sched::spin::try_lock_for(&LOG.busy, 1_000_000)?;
    // SAFETY: `busy` is held, so this is the only reference to the buffer.
    let r = f(unsafe { &mut *LOG.buf.get() }, &LOG.written);
    crate::sched::spin::unlock(&LOG.busy, irq);
    Some(r)
}

fn remember(text: &str) {
    with_ring(|buf, written| {
        let mut at = written.load(core::sync::atomic::Ordering::Relaxed);
        for &b in text.as_bytes() {
            buf[at % RING] = b;
            at += 1;
        }
        written.store(at, core::sync::atomic::Ordering::Relaxed);
    });
}

/// The kept log lines (oldest first; a first line cut by the ring's start is dropped).
pub fn recent() -> alloc::vec::Vec<alloc::string::String> {
    let bytes = with_ring(|buf, written| {
        let n = written.load(core::sync::atomic::Ordering::Relaxed);
        let start = n.saturating_sub(RING);
        (start..n).map(|i| buf[i % RING]).collect::<alloc::vec::Vec<u8>>()
    })
    .unwrap_or_default();
    let text = alloc::string::String::from_utf8_lossy(&bytes).into_owned();
    let mut lines: alloc::vec::Vec<alloc::string::String> = text.lines().map(alloc::string::String::from).collect();
    if bytes.len() == RING && !lines.is_empty() {
        lines.remove(0);
    }
    lines
}

/// Logs at DEBUG level (debug builds only).
#[macro_export]
macro_rules! debug {
    ($($arg:tt)*) => { $crate::log::_log($crate::log::Level::Debug, format_args!($($arg)*)) };
}

/// Logs at INFO level.
#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => { $crate::log::_log($crate::log::Level::Info, format_args!($($arg)*)) };
}

/// Logs at WARN level.
#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => { $crate::log::_log($crate::log::Level::Warn, format_args!($($arg)*)) };
}

/// Logs at ERR level.
#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => { $crate::log::_log($crate::log::Level::Error, format_args!($($arg)*)) };
}
