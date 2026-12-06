//! P6-386 (C-183 p.4): the probe for a processor reserved for the thread that feeds the board.
//!
//! The thread that drives a training run is pinned to the last processor, which is reserved (no other thread runs
//! there); every other thread shares the remaining processors. The probe measures a fixed amount of processor work per
//! "step" on that thread in three phases: alone, with busy threads on every other processor, and (for comparison)
//! with the same busy threads and no reservation. The goal of C-183 p.4: the step with work in parallel at most 1 %
//! slower than alone. The placement is checked on every step (the pinned thread always on its processor, the busy
//! threads never there); the 1 % is judged on real hardware only (under QEMU the virtual processors share the host's).

use super::{pin_current, reserve, running_cpus, spawn, yield_now, Mutex};
use crate::arch::x86_64::apic;
use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Integer work of one step (~1 ms on a desktop processor; a linear congruential generator; the kernel is built without vector registers).
const WORK: u64 = 8_000_000;

static STEPS: AtomicU64 = AtomicU64::new(0);
/// Processor the feeder is pinned to; `u64::MAX` = not pinned (the control phase).
static PIN: AtomicU64 = AtomicU64::new(u64::MAX);
static FEEDER_DONE: AtomicBool = AtomicBool::new(false);
/// Steps the feeder ran on another processor than `PIN`.
static FEEDER_OFF: AtomicU64 = AtomicU64::new(0);
static TIMES: Mutex<Vec<u64>> = Mutex::new(Vec::new());

static HOG_STOP: AtomicBool = AtomicBool::new(false);
static HOG_CPUS: AtomicU64 = AtomicU64::new(0);
static HOG_ROUNDS: AtomicU64 = AtomicU64::new(0);
static HOGS_LEFT: AtomicU64 = AtomicU64::new(0);

fn work() -> u64 {
    // The start comes from `black_box`, so the compiler cannot work the loop out in advance.
    let mut x = core::hint::black_box(1u64);
    for _ in 0..core::hint::black_box(WORK) {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    }
    core::hint::black_box(x)
}

fn now_us() -> u64 {
    crate::time::since_boot_us().unwrap_or_else(|| apic::ticks() * 1_000_000 / apic::HZ)
}

fn feeder() {
    let pin = PIN.load(Ordering::Acquire);
    if pin != u64::MAX {
        // The processor runs threads (checked by `run`), so pinning cannot fail.
        let _ = pin_current(Some(pin as usize));
    }
    let steps = STEPS.load(Ordering::Acquire);
    let mut times = Vec::with_capacity(steps as usize);
    let mut off = 0;
    for _ in 0..steps {
        let t0 = now_us();
        work();
        times.push(now_us().saturating_sub(t0));
        if pin != u64::MAX && super::current_cpu() as u64 != pin {
            off += 1;
        }
    }
    FEEDER_OFF.fetch_add(off, Ordering::AcqRel);
    *TIMES.lock() = times;
    FEEDER_DONE.store(true, Ordering::Release);
}

fn hog() {
    while !HOG_STOP.load(Ordering::Acquire) {
        HOG_CPUS.fetch_or(1 << super::current_cpu(), Ordering::Relaxed);
        work();
        HOG_ROUNDS.fetch_add(1, Ordering::Relaxed);
    }
    HOGS_LEFT.fetch_sub(1, Ordering::AcqRel);
}

/// Median, mean and 95th percentile of one phase, in microseconds.
#[derive(Clone, Copy)]
pub struct Phase {
    pub median: u64,
    pub mean: u64,
    pub p95: u64,
}

fn phase(pin: Option<usize>, steps: u64) -> Result<Phase, String> {
    PIN.store(pin.map_or(u64::MAX, |p| p as u64), Ordering::Release);
    STEPS.store(steps, Ordering::Release);
    FEEDER_DONE.store(false, Ordering::Release);
    spawn(feeder);
    let limit = apic::ticks() + 600 * apic::HZ;
    while !FEEDER_DONE.load(Ordering::Acquire) {
        if apic::ticks() > limit {
            return Err(String::from("firul de proba nu s-a terminat in 10 minute"));
        }
        super::sleep_ms(10);
    }
    let mut t = core::mem::take(&mut *TIMES.lock());
    if t.is_empty() {
        return Err(String::from("niciun pas masurat"));
    }
    t.sort_unstable();
    let n = t.len();
    Ok(Phase { median: t[n / 2], mean: t.iter().sum::<u64>() / n as u64, p95: t[(n * 95 / 100).min(n - 1)] })
}

/// What the probe found.
pub struct Report {
    pub cpus: u64,
    pub reserved: usize,
    pub steps: u64,
    pub hogs: u64,
    pub alone: Phase,
    pub together: Phase,
    pub control: Phase,
    /// Steps of the pinned phases run on another processor than the reserved one (must be 0).
    pub feeder_off: u64,
    /// Processors the busy threads ran on during the reserved phase (must not include `reserved`).
    pub hog_cpus: u64,
    pub hog_rounds: u64,
}

impl Report {
    #[allow(dead_code)] // used by the SMP test
    /// Whether the placement held: the feeder always on the reserved processor, the busy threads ran, never there.
    pub fn placement_ok(&self) -> bool {
        self.feeder_off == 0 && self.hog_rounds > 0 && self.hog_cpus != 0 && self.hog_cpus & (1 << self.reserved) == 0
    }

    /// The slowdown with work in parallel, in thousandths (median of the step; negative = faster).
    pub fn slowdown_permille(&self) -> i64 {
        (self.together.median as i64 - self.alone.median as i64) * 1000 / self.alone.median.max(1) as i64
    }

    pub fn lines(&self) -> Vec<String> {
        let ph = |p: &Phase| format!("mediana {} us, medie {} us, p95 {} us", p.median, p.mean, p.p95);
        let pm = self.slowdown_permille();
        let pct = format!("{}{},{}", if pm < 0 { "-" } else { "+" }, pm.unsigned_abs() / 10, pm.unsigned_abs() % 10);
        let mask = |m: u64| (0..64).filter(|i| m & (1 << i) != 0).map(|i| format!("{}", i)).collect::<Vec<_>>().join(",");
        alloc::vec![
            format!(
                "cpu proba-rezervare: {} nuclee; nucleul {} rezervat pentru firul care hraneste placa; {} pasi pe faza",
                self.cpus, self.reserved, self.steps
            ),
            format!("  singur:                       {}", ph(&self.alone)),
            format!("  cu {} fire ocupate alaturi:    {}", self.hogs, ph(&self.together)),
            format!("  fara rezervare (comparatie):  {}", ph(&self.control)),
            format!(
                "  asezarea: firul pe nucleul {} la toti pasii: {}; firele ocupate pe nucleele {} ({} runde), niciodata pe {}: {}",
                self.reserved,
                if self.feeder_off == 0 { "DA" } else { "NU" },
                mask(self.hog_cpus),
                self.hog_rounds,
                self.reserved,
                if self.hog_cpus & (1 << self.reserved) == 0 { "DA" } else { "NU" }
            ),
            format!(
                "  pasul cu lucru in paralel fata de singur: {} % (pragul C-183: <= 1 %: {})",
                pct,
                if pm <= 10 { "TRECE" } else { "NU TRECE" }
            ),
        ]
    }
}

fn stop_hogs() {
    HOG_STOP.store(true, Ordering::Release);
    let limit = apic::ticks() + 60 * apic::HZ;
    while HOGS_LEFT.load(Ordering::Acquire) != 0 && apic::ticks() < limit {
        super::sleep_ms(10);
    }
}

/// Runs the three phases with `steps` steps each. Starts the other processors if needed; leaves nothing reserved or
/// pinned and every busy thread stopped, also on failure.
pub fn run(steps: u64) -> Result<Report, String> {
    if running_cpus() < 2 {
        crate::arch::x86_64::smp::start_all();
    }
    let cpus = running_cpus();
    if cpus < 2 {
        return Err(String::from("un singur nucleu: nu am ce rezerva"));
    }
    let r = (cpus - 1) as usize;
    let hogs = 2 * (cpus - 1);
    FEEDER_OFF.store(0, Ordering::Release);
    HOG_CPUS.store(0, Ordering::Release);
    HOG_ROUNDS.store(0, Ordering::Release);
    reserve(Some(r)).map_err(String::from)?;
    let result = (|| {
        let alone = phase(Some(r), steps)?;
        HOG_STOP.store(false, Ordering::Release);
        HOGS_LEFT.store(hogs, Ordering::Release);
        for _ in 0..hogs {
            spawn(hog);
        }
        let start = apic::ticks();
        while HOG_ROUNDS.load(Ordering::Acquire) < hogs && apic::ticks() < start + 10 * apic::HZ {
            yield_now(); // the busy threads are running before the measured phase
        }
        let together = phase(Some(r), steps)?;
        let (hog_cpus, hog_rounds) = (HOG_CPUS.load(Ordering::Acquire), HOG_ROUNDS.load(Ordering::Acquire));
        reserve(None).map_err(String::from)?;
        let control = phase(None, steps)?;
        Ok(Report {
            cpus,
            reserved: r,
            steps,
            hogs,
            alone,
            together,
            control,
            feeder_off: FEEDER_OFF.load(Ordering::Acquire),
            hog_cpus,
            hog_rounds,
        })
    })();
    stop_hogs();
    let _ = reserve(None);
    result
}
