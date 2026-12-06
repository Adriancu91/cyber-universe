//! `Instant` from the time since the computer started, `SystemTime` from its clock (UTC, as the OS keeps it).
pub use core::time::Duration;
use core::ops::{Add, Sub};
use core::sync::atomic::{AtomicU64, Ordering};

/// The clock's time at start, in ms since 1970, plus 1 (0 = not read yet).
static BOOT_MS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant {
    ms: u64,
}

impl Instant {
    pub fn now() -> Instant {
        Instant { ms: cyber_user::mem_info().map(|m| m.uptime_ms).unwrap_or(0) }
    }
    pub fn elapsed(&self) -> Duration {
        Instant::now().duration_since(*self)
    }
    pub fn duration_since(&self, earlier: Instant) -> Duration {
        Duration::from_millis(self.ms.saturating_sub(earlier.ms))
    }
    pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
        self.duration_since(earlier)
    }
    pub fn checked_duration_since(&self, earlier: Instant) -> Option<Duration> {
        self.ms.checked_sub(earlier.ms).map(Duration::from_millis)
    }
    pub fn checked_add(&self, d: Duration) -> Option<Instant> {
        self.ms.checked_add(d.as_millis() as u64).map(|ms| Instant { ms })
    }
}
impl Add<Duration> for Instant {
    type Output = Instant;
    fn add(self, d: Duration) -> Instant {
        Instant { ms: self.ms + d.as_millis() as u64 }
    }
}
impl Sub<Instant> for Instant {
    type Output = Duration;
    fn sub(self, o: Instant) -> Duration {
        self.duration_since(o)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SystemTime {
    /// Since 1970-01-01 00:00 UTC.
    since_epoch: Duration,
}

pub const UNIX_EPOCH: SystemTime = SystemTime { since_epoch: Duration::ZERO };

#[derive(Clone, Debug)]
pub struct SystemTimeError(Duration);
impl SystemTimeError {
    pub fn duration(&self) -> Duration {
        self.0
    }
}
impl core::fmt::Display for SystemTimeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("second time provided was later than self")
    }
}
impl core::error::Error for SystemTimeError {}

/// Days from 1970-01-01 to the given civil date (proleptic Gregorian calendar).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

impl SystemTime {
    pub const UNIX_EPOCH: SystemTime = UNIX_EPOCH;

    /// Now: the computer's clock (whole seconds) read once, then moved on by the milliseconds since start, so the
    /// time only goes forward and has millisecond steps (K.G.B. orders its backups by it). At most 1 s behind the
    /// clock; with no clock the count starts at 1970.
    pub fn now() -> SystemTime {
        let up = cyber_user::mem_info().map(|m| m.uptime_ms).unwrap_or(0);
        let mut base = BOOT_MS.load(Ordering::Relaxed);
        if base == 0 {
            let clock_ms = match cyber_user::time() {
                Some(t) => {
                    let days = days_from_civil(t.year as i64, t.month as u32, t.day as u32);
                    let secs = days * 86_400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64;
                    secs.max(0) as u64 * 1000
                }
                None => 0,
            };
            // +1 keeps 0 meaning "not read yet"; a race between threads only picks one of two equal readings.
            base = clock_ms.saturating_sub(up) + 1;
            BOOT_MS.store(base, Ordering::Relaxed);
        }
        SystemTime { since_epoch: Duration::from_millis(base - 1 + up) }
    }
    pub fn duration_since(&self, earlier: SystemTime) -> Result<Duration, SystemTimeError> {
        self.since_epoch.checked_sub(earlier.since_epoch).ok_or_else(|| SystemTimeError(earlier.since_epoch - self.since_epoch))
    }
    pub fn elapsed(&self) -> Result<Duration, SystemTimeError> {
        SystemTime::now().duration_since(*self)
    }
    pub fn checked_add(&self, d: Duration) -> Option<SystemTime> {
        self.since_epoch.checked_add(d).map(|since_epoch| SystemTime { since_epoch })
    }
    pub fn checked_sub(&self, d: Duration) -> Option<SystemTime> {
        self.since_epoch.checked_sub(d).map(|since_epoch| SystemTime { since_epoch })
    }
}
impl Add<Duration> for SystemTime {
    type Output = SystemTime;
    fn add(self, d: Duration) -> SystemTime {
        SystemTime { since_epoch: self.since_epoch + d }
    }
}
impl Sub<Duration> for SystemTime {
    type Output = SystemTime;
    fn sub(self, d: Duration) -> SystemTime {
        SystemTime { since_epoch: self.since_epoch - d }
    }
}
