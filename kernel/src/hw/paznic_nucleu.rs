//! P6-429 (C-195, the centre's note of 10 Dec 2026 08:55): "the watchdog on its own core" — the restart-on-hang for
//! the nights in the OS on the workstation, where the chipset's TCO watchdog cannot be used (the firmware keeps
//! SMI_EN.TCO_EN set and locked with TCO_LOCK, so its first timeout would enter the firmware's SMI handler, as on
//! 8 Dec when the whole machine froze).
//!
//! How: one processor (the last one of the MADT) is started only for this (`smp::start_watch`). It never joins the
//! scheduler, never takes a lock, never allocates and runs with its interrupts off, so whatever hangs on the other
//! processors (the scheduler, a thread spinning with interrupts off, a lock never released, a test that stopped
//! writing) cannot stop it. While armed it watches a counter that the same feeding thread as the TCO's increments
//! (`tco::feed` calls `pet`); when the counter has not moved for the term (measured with its own TSC), it writes one
//! line straight to COM1 and restarts the machine through the chipset's Reset Control Register (port 0xCF9, Intel PCH
//! datasheets: 0x02 then 0x06 = full reset). Not through the FADT's RESET_REG: on the workstation that is port 0xB2
//! (= an SMI to the firmware), the very path that froze.
//!
//! What it cannot see: a freeze of the whole machine (every processor stuck in the firmware's SMI handler, or the
//! PCIe / memory fabric locked). Only something outside the machine catches that (see `docs/plans/P6-429.md`).
//!
//! Safety: on a real computer it arms only with Adrian's key `/usb/hub/permite-paznic-nucleu` on the stick (off by
//! default); test builds (QEMU) may always arm. Sources: Intel SDM vol. 3 §8.4 (starting a processor), §17.17
//! (invariant TSC); Intel PCH datasheets, "Reset Control Register (RST_CNT) — I/O 0xCF9"; the 16550 datasheet (COM1).

use alloc::{format, string::String};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Adrian's key for arming on a real computer (a new key; the TCO's `permite-paznic` does not arm this one).
pub const KEY: &str = "/usb/hub/permite-paznic-nucleu";

static ARMED: AtomicBool = AtomicBool::new(false);
/// Incremented by every `pet`; the watching processor only compares it with what it saw last.
static PETS: AtomicU64 = AtomicU64::new(0);
/// The term in TSC ticks (written before `ARMED`).
static LIMIT_TSC: AtomicU64 = AtomicU64::new(0);
static LIMIT_MS: AtomicU64 = AtomicU64::new(0);
/// Heartbeat of the watching processor itself (its loop count / 2^20), for `line`.
static ROUNDS: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// P6-473: the feed count at the previous checkpoint row, so each row says how often it was fed since.
static PETS_SEEN: AtomicU64 = AtomicU64::new(0);

/// The rule without side effects (auto-test): test builds always; a real computer only with the key.
pub fn allowed(test_build: bool, key_on_stick: bool) -> bool {
    test_build || key_on_stick
}

/// Whether this watchdog may be armed here.
pub fn armed_allowed() -> bool {
    allowed(cfg!(feature = "qemu-test"), crate::fs::kind(KEY).is_ok())
}

/// The decision of the watching processor, pure (auto-test): restart when the counter stood still for the term.
pub fn overdue(now_tsc: u64, last_change_tsc: u64, limit_tsc: u64) -> bool {
    limit_tsc != 0 && now_tsc.saturating_sub(last_change_tsc) >= limit_tsc
}

/// Starts the watching processor (once) and arms it: about `secs` seconds without a `pet` = restart.
pub fn arm(secs: u64) -> Result<String, String> {
    if !armed_allowed() {
        return Err(format!("pe calculatorul real doar cu cheia lui Adrian {}", KEY));
    }
    let rate = crate::time::tsc_per_ms();
    if rate == 0 {
        return Err(String::from("ceasul procesorului (TSC) nu e masurat"));
    }
    let apic = crate::arch::x86_64::smp::start_watch().map_err(String::from)?;
    let ms = secs.max(2) * 1000;
    LIMIT_MS.store(ms, Ordering::Relaxed);
    LIMIT_TSC.store(ms * rate, Ordering::Release);
    PETS.fetch_add(1, Ordering::AcqRel);
    ARMED.store(true, Ordering::Release);
    Ok(format!("paznicul pe nucleu: armat pe nucleul APIC {} (~{} s fara hranire = repornire prin 0xCF9)", apic, ms / 1000))
}

/// The system is alive (called by `tco::feed`, i.e. by the same feeding thread and under the same rule).
pub fn pet() {
    PETS.fetch_add(1, Ordering::Release);
}

/// Stops watching (the processor keeps looping, idle).
pub fn disarm() {
    ARMED.store(false, Ordering::Release);
}

pub fn armed() -> bool {
    ARMED.load(Ordering::Acquire)
}

/// One line for `paznic` and the reports.
pub fn line() -> String {
    if !RUNNING.load(Ordering::Acquire) {
        return format!(
            "paznicul pe nucleu: nepornit ({})",
            if armed_allowed() { "armarea permisa" } else { "pe calculatorul real doar cu cheia /usb/hub/permite-paznic-nucleu" }
        );
    }
    format!(
        "paznicul pe nucleu: {} (nucleul lui merge: {} runde x 2^20){}",
        if armed() { "ARMAT" } else { "oprit" },
        ROUNDS.load(Ordering::Relaxed),
        if armed() { format!(", termen ~{} s", LIMIT_MS.load(Ordering::Relaxed) / 1000) } else { String::new() }
    )
}

/// P6-473 (C-201 p.2 b): the row for `pe parcurs` at every checkpoint of a long run, pure (auto-test): armed or not,
/// and how often it was fed since the previous row (fed = the feeding thread is alive; its term restarts a hang).
pub fn checkpoint_text(running: bool, armed: bool, allowed: bool, fed: u64, limit_s: u64, rounds: u64) -> String {
    if !running {
        return format!(
            "paznicul pe nucleu: NEARMAT (nepornit; {})",
            if allowed { "armarea permisa, dar ciclul nu l-a armat" } else { "pe calculatorul real doar cu cheia /usb/hub/permite-paznic-nucleu" }
        );
    }
    if !armed {
        return format!("paznicul pe nucleu: NEARMAT (oprit; nucleul lui merge: {} runde x 2^20)", rounds);
    }
    format!(
        "paznicul pe nucleu: ARMAT, termen ~{} s; {} de la randul trecut (nucleul lui merge: {} runde x 2^20)",
        limit_s,
        if fed == 0 { String::from("NEHRANIT") } else { format!("hranit de {} ori", fed) },
        rounds
    )
}

/// P6-473: [`checkpoint_text`] for now; each call starts the next row's feed count.
pub fn checkpoint_line() -> String {
    let pets = PETS.load(Ordering::Acquire);
    let prev = PETS_SEEN.swap(pets, Ordering::AcqRel);
    checkpoint_text(
        RUNNING.load(Ordering::Acquire),
        armed(),
        armed_allowed(),
        pets.wrapping_sub(prev),
        LIMIT_MS.load(Ordering::Relaxed) / 1000,
        ROUNDS.load(Ordering::Relaxed),
    )
}

/// P6-433: the line written (to the stick) just before the boot processor freezes; after the restart the list's
/// report finds it and says the watchdog works.
pub const PROBE_FREEZE: &str = "paznic proba-nucleu: pas 3: armat din nou (~10 s); nucleul 0 ingheata cu intreruperile oprite";
/// P6-433: the verdict when the machine came back without a restart (written only if the freeze ended by itself).
pub const PROBE_NO_RESTART: &str = "paznic proba-nucleu: NU a repornit";

/// The verdict read at the next boot from the probe's notes (pure, auto-test): the freeze was reached and the
/// probe never came back to write that it did not restart.
pub fn probe_restarted(notes: &str) -> bool {
    notes.contains(PROBE_FREEZE) && !notes.contains(PROBE_NO_RESTART)
}

/// `paznic proba-nucleu` (P6-433; C-197 note 10 Dec 22:15, Adrian's "da" 22:08): the day probe on the real board,
/// only with Adrian's key. Step 1: armed (~10 s) and fed 25 s = no restart. Step 2: disarmed, 15 s without feeding
/// = no restart. Step 3: armed again, then the boot processor freezes with its interrupts off; the watching
/// processor must restart the machine through 0xCF9 within ~10 s. The freeze is bounded (60 s): if nothing
/// restarted, the processor thaws and the verdict says so. `note` gets every step before the next one starts.
pub fn probe(note: &mut dyn FnMut(&str)) -> Result<String, String> {
    if !armed_allowed() {
        return Err(format!("proba cere cheia lui Adrian {}", KEY));
    }
    if super::tco::feeding() {
        return Err(String::from("ciclul tine paznicul acum; proba doar fara ciclu"));
    }
    let rate = crate::time::tsc_per_ms();
    note(&format!("paznic proba-nucleu: pornesc; {}", line()));
    let msg = arm(10)?;
    note(&msg);
    let start = crate::time::uptime_ms().unwrap_or(0);
    while crate::time::uptime_ms().unwrap_or(0) < start + 25_000 {
        pet();
        crate::sched::sleep_ms(500);
    }
    if !armed() {
        return Err(format!("dupa pasul 1 paznicul nu mai e armat: {}", line()));
    }
    note(&format!("paznic proba-nucleu: pas 1: armat si hranit 25 s, nicio repornire; {}", line()));
    disarm();
    let start = crate::time::uptime_ms().unwrap_or(0);
    while crate::time::uptime_ms().unwrap_or(0) < start + 15_000 {
        crate::sched::sleep_ms(500);
    }
    note("paznic proba-nucleu: pas 2: oprit, 15 s fara hranire si fara repornire");
    arm(10)?;
    note(&format!("{}; astept repornirea prin 0xCF9 (cel mult 60 s)", PROBE_FREEZE));
    let end = crate::arch::x86_64::rdtsc().saturating_add(60_000 * rate);
    // SAFETY: deliberately freezes this (the boot) processor with its interrupts off — the probe's whole point; the
    // loop is bounded by the TSC (60 s), then interrupts are enabled again exactly as before the probe.
    unsafe { core::arch::asm!("cli", options(nomem, nostack)) }
    while crate::arch::x86_64::rdtsc() < end {
        core::hint::spin_loop();
    }
    // SAFETY: the shell runs with interrupts enabled; this restores that state.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) }
    disarm();
    Ok(format!(
        "{} in 60 s de nucleu 0 inghetat: nucleul de paza nu a reusit (0xCF9 nu reporneste aceasta placa sau nucleul nu merge); {}",
        PROBE_NO_RESTART,
        line()
    ))
}

/// Writes straight to COM1 (no lock: the processor holding the serial lock may be the one that hung).
fn raw_serial(s: &str) {
    for b in s.bytes() {
        for _ in 0..100_000 {
            // SAFETY: reading the 16550 line status register of COM1 has no side effect.
            if unsafe { crate::arch::x86_64::inb(0x3FD) } & (1 << 5) != 0 {
                break;
            }
            core::hint::spin_loop();
        }
        // SAFETY: COM1's data register; without a COM1 the write is ignored.
        unsafe { crate::arch::x86_64::outb(0x3F8, b) };
    }
}

/// The loop of the watching processor (from `smp::ap_entry`): interrupts off, no locks, no allocation.
pub fn watch() -> ! {
    // SAFETY: this processor runs nothing else; with interrupts off no handler can run here (NMIs aside).
    unsafe { core::arch::asm!("cli", options(nomem, nostack)) }
    RUNNING.store(true, Ordering::Release);
    let mut seen = PETS.load(Ordering::Acquire);
    let mut since = crate::arch::x86_64::rdtsc();
    let mut n: u64 = 0;
    loop {
        let now = crate::arch::x86_64::rdtsc();
        let pets = PETS.load(Ordering::Acquire);
        if pets != seen || !ARMED.load(Ordering::Acquire) {
            seen = pets;
            since = now;
        } else if overdue(now, since, LIMIT_TSC.load(Ordering::Acquire)) {
            restart();
        }
        n = n.wrapping_add(1);
        if n & 0xF_FFFF == 0 {
            ROUNDS.fetch_add(1, Ordering::Relaxed);
        }
        core::hint::spin_loop();
    }
}

fn restart() -> ! {
    raw_serial("\r\npaznicul pe nucleu: nicio hranire in termen: repornesc prin 0xCF9\r\n");
    // SAFETY: 0xCF9 is the chipset's Reset Control Register (Intel PCH / ICH datasheets): 0x02 selects a hard
    // reset, the 0 -> 1 edge of bit 2 (0x06) starts it. Deliberately the whole machine: it has hung.
    unsafe {
        crate::arch::x86_64::outb(0xCF9, 0x02);
        for _ in 0..1000 {
            core::hint::spin_loop();
        }
        crate::arch::x86_64::outb(0xCF9, 0x06);
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Boot-time auto-test of the pure rules (every test build).
#[allow(dead_code)] // called by test builds only
pub fn pure_test() {
    assert!(allowed(true, false) && allowed(false, true) && !allowed(false, false), "paznic nucleu: regula cheii");
    assert!(!overdue(100, 0, 0), "paznic nucleu: termen 0 = neinarmat");
    assert!(!overdue(1999, 1000, 1000) && overdue(2000, 1000, 1000) && !overdue(5, 10, 1), "paznic nucleu: termenul");
    assert!(KEY == "/usb/hub/permite-paznic-nucleu" && KEY != super::tco::KEY);
    // P6-433: the verdict read after the restart.
    assert!(probe_restarted(&format!("a\n{}; astept\n", PROBE_FREEZE)), "paznic nucleu: proba reusita");
    assert!(!probe_restarted("paznic proba-nucleu: pas 2: oprit"), "paznic nucleu: proba neajunsa la ingheatare");
    assert!(!probe_restarted(&format!("{}\n{} in 60 s\n", PROBE_FREEZE, PROBE_NO_RESTART)), "paznic nucleu: proba fara repornire");
    // P6-473: the checkpoint row.
    assert!(checkpoint_text(false, false, false, 0, 0, 0).contains("NEARMAT (nepornit; pe calculatorul real doar cu cheia"), "paznic nucleu: rand fara cheie");
    assert!(checkpoint_text(true, false, true, 3, 300, 7).starts_with("paznicul pe nucleu: NEARMAT (oprit;"), "paznic nucleu: rand oprit");
    assert!(checkpoint_text(true, true, true, 12, 300, 7) == "paznicul pe nucleu: ARMAT, termen ~300 s; hranit de 12 ori de la randul trecut (nucleul lui merge: 7 runde x 2^20)", "paznic nucleu: rand armat");
    assert!(checkpoint_text(true, true, true, 0, 300, 7).contains("; NEHRANIT de la randul trecut"), "paznic nucleu: rand nehranit");
}

/// Scenario `paznic-nucleu` (QEMU, 2 processors): armed and fed = no restart for longer than the term; then the boot
/// processor freezes with its interrupts off (the scheduler stops, nothing feeds) and the watching processor must
/// restart the machine (the scenario expects a reset).
#[cfg(feature = "test-paznic-nucleu")]
pub fn self_test() {
    crate::info!("{}", line());
    let msg = arm(3).expect("test: paznic nucleu: armare");
    crate::info!("{}", msg);
    let start = crate::time::uptime_ms().unwrap_or(0);
    while crate::time::uptime_ms().unwrap_or(0) < start + 9_000 {
        pet();
        crate::sched::sleep_ms(500);
    }
    assert!(line().contains("ARMAT"), "test: paznic nucleu: {}", line());
    // P6-473: the checkpoint row while armed and fed.
    let row = checkpoint_line();
    assert!(row.starts_with("paznicul pe nucleu: ARMAT, termen ~3 s; hranit de "), "test: paznic nucleu: {}", row);
    crate::info!("test: paznic nucleu: randul de la punctul de control: {}", row);
    crate::info!("test: paznic nucleu: hranit 9 s, nicio repornire; {}", line());
    disarm();
    let start = crate::time::uptime_ms().unwrap_or(0);
    while crate::time::uptime_ms().unwrap_or(0) < start + 6_000 {
        crate::sched::sleep_ms(500);
    }
    crate::info!("test: paznic nucleu: oprit, 6 s fara hranire si fara repornire");
    arm(3).expect("test: paznic nucleu: a doua armare");
    crate::info!("test: paznic nucleu: armat din nou; nucleul 0 ingheata cu intreruperile oprite");
    // SAFETY: deliberately freezes the boot processor for ever (the test's whole point); only a restart ends it.
    unsafe { core::arch::asm!("cli", "2:", "pause", "jmp 2b", options(noreturn)) }
}
