//! P6-103 (C-152 point 3): the chipset's watchdog (the TCO timer of the Intel ICH / PCH), written from Intel's public
//! datasheets: ICH9 §13.9 "TCO I/O Registers" and the 100-series-and-later PCH datasheets (vol. 2, "SMBus: TCOBASE /
//! TCOCTL" and the TCO registers).
//!
//! Where the registers are (I/O space, 32 bytes):
//! - PCH 100 series and later: the SMBus controller (00:1f.4), config 0x50 TCOBASE (bits 15:5), enabled by
//!   config 0x54 TCOCTL bit 8 (TCO_BASE_EN);
//! - ICH6 … 9 series (and QEMU's q35, an ICH9): the ACPI base in the LPC bridge (00:1f.0), config 0x40 bits 15:7,
//!   enabled by config 0x44 bit 7; the TCO block is at ACPI base + 0x60.
//! Registers used (16 bit): 0x00 TCO_RLD (any write reloads the timer), 0x04 TCO1_STS (bit 3 TIMEOUT), 0x06 TCO2_STS
//! (bit 1 SECOND_TO_STS: the last reset came from the watchdog), 0x08 TCO1_CNT (bit 11 TCO_TMR_HLT: 1 = stopped),
//! 0x12 TCO_TMR (bits 9:0: the start value, in 0.6 s ticks). The timer counts down twice before it resets the machine
//! (the first time it only sets TIMEOUT), so the real delay is about 2 × value × 0.6 s.
//!
//! Safety: on a real computer the code only READS (`line`) unless Adrian's key `/usb/hub/permite-paznic` is on the stick
//! (P6-351 step 6, C-179 "doar 1"). Test builds (QEMU) may always arm. NO_REBOOT (which some firmware sets so that the
//! watchdog never resets): cleared only on ICH-style chipsets (GCS in RCBA, ICH9 datasheet); on PCH 100 series and
//! later it lives in a private sideband register that this code does NOT write (the public volume 1 datasheets only say
//! "option to prevent reset the second timeout via HW strap"). Instead `probe` finds out from the outside: armed and not
//! fed, the second timeout either restarts the machine or only sets SECOND_TO_STS (= NO_REBOOT is on, no restart).

use alloc::{format, string::String};
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicU8, Ordering};

const RLD: u16 = 0x00;
const TCO1_STS: u16 = 0x04;
const TCO2_STS: u16 = 0x06;
const TCO1_CNT: u16 = 0x08;
const TMR: u16 = 0x12;
const TMR_HLT: u16 = 1 << 11;
const TICK_MS: u64 = 600;
/// Adrian's third key (P6-351 step 6): with it on the stick the watchdog is armed on a real computer too.
pub const KEY: &str = "/usb/hub/permite-paznic";
/// A cycle whose test wrote no line (serial / journal) for this long is no longer fed: the chipset restarts it.
pub const CYCLE_SILENT_MS: u64 = 30 * 60_000;

static BASE: AtomicU16 = AtomicU16::new(0);
static FEEDING: AtomicBool = AtomicBool::new(false);
static SILENT_LIMIT: AtomicU64 = AtomicU64::new(CYCLE_SILENT_MS);
/// The watchdog's verdict on the last reset, read once before anything clears it: 0 unknown, 1 no, 2 yes.
static BOOT_BY_WATCHDOG: AtomicU8 = AtomicU8::new(0);

fn inw(port: u16) -> u16 {
    let v: u16;
    // SAFETY: only called on the TCO block found by `locate` (ports given by the chipset's own configuration); reading
    // these registers has no side effect.
    unsafe { core::arch::asm!("in ax, dx", out("ax") v, in("dx") port, options(nomem, nostack, preserves_flags)) }
    v
}

fn outw(port: u16, v: u16) {
    // SAFETY: only `arm`, `feed` and `disarm` write, on the TCO block found by `locate`, and only in test builds or
    // where `armed_allowed` says (test builds, or Adrian's key on the stick; see the module comment).
    unsafe { core::arch::asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags)) }
}

/// The TCO I/O base and how it was found, or why not.
pub fn locate() -> Result<(u16, &'static str), &'static str> {
    let cached = BASE.load(Ordering::Relaxed);
    if cached != 0 {
        return Ok((cached, "memorat"));
    }
    let devs = crate::pci::devices();
    let at = |dev: u8, func: u8| devs.iter().find(|d| d.bus == 0 && d.dev == dev && d.func == func && d.vendor == 0x8086).copied();
    let found = if let Some(smb) = at(0x1f, 4).filter(|d| d.read32(0x54) & (1 << 8) != 0) {
        let b = (smb.read32(0x50) & 0xFFE0) as u16;
        (b != 0).then_some((b, "SMBus 00:1f.4 TCOBASE"))
    } else {
        None
    };
    let found = found.or_else(|| {
        let lpc = at(0x1f, 0)?;
        if lpc.read32(0x44) & (1 << 7) == 0 {
            return None;
        }
        let acpi = (lpc.read32(0x40) & 0xFF80) as u16;
        (acpi != 0).then_some((acpi + 0x60, "LPC 00:1f.0 ACPI base + 0x60"))
    });
    let (base, how) = found.ok_or("nu gasesc cipul Intel al placii de baza cu TCO (SMBus 00:1f.4 sau LPC 00:1f.0)")?;
    BASE.store(base, Ordering::Relaxed);
    Ok((base, how))
}

/// One line for `hw` and for the cycle's report (reads only).
pub fn line() -> String {
    match locate() {
        Err(why) => format!("ceasul de paza (TCO): necitit ({})", why),
        Ok((b, how)) => {
            let cnt = inw(b + TCO1_CNT);
            let tmr = inw(b + TMR) & 0x3FF;
            let second = inw(b + TCO2_STS) & 0b10 != 0;
            format!(
                "ceasul de paza (TCO): la portul {:#x} ({}); {}; termen {} x 0,6 s (~{} s pana la repornire){}",
                b,
                how,
                if cnt & TMR_HLT != 0 { "oprit" } else { "PORNIT" },
                tmr,
                2 * u64::from(tmr) * TICK_MS / 1000,
                if second { "; ultima repornire a venit de la ceasul de paza" } else { "" }
            )
        }
    }
}

/// The rule, without side effects (auto-test): test builds always; a real computer only with the key.
pub fn allowed(test_build: bool, key_on_stick: bool) -> bool {
    test_build || key_on_stick
}

/// Whether the watchdog may be armed here (test builds; on real computers only with Adrian's key `KEY`).
pub fn armed_allowed() -> bool {
    allowed(cfg!(feature = "qemu-test"), crate::fs::kind(KEY).is_ok())
}

/// Whether the last reset came from the watchdog (TCO2_STS SECOND_TO_STS, kept across the reset). Read once, before
/// `arm` clears it, so the cycle that restarts afterwards can still say "paznicul a repornit".
pub fn last_reset_by_watchdog() -> bool {
    match BOOT_BY_WATCHDOG.load(Ordering::Acquire) {
        1 => false,
        2 => true,
        _ => {
            let yes = locate().is_ok_and(|(b, _)| inw(b + TCO2_STS) & 0b10 != 0);
            BOOT_BY_WATCHDOG.store(if yes { 2 } else { 1 }, Ordering::Release);
            yes
        }
    }
}

/// Arms the watchdog so that the machine restarts about `secs` seconds after the last `feed`. Only where
/// `armed_allowed` says (see the module comment).
pub fn arm(secs: u64) -> Result<String, String> {
    if !armed_allowed() {
        return Err(format!("pe calculatorul real doar citit; armarea cere cheia lui Adrian {}", KEY));
    }
    let (b, _) = locate().map_err(String::from)?;
    let note = match no_reboot_ich()? {
        NoReboot::WasSet => "; NO_REBOOT era pus, l-am scos",
        NoReboot::Clear => "",
        NoReboot::Elsewhere => "; NO_REBOOT pe cip seria 100+: necitit, neatins (`paznic proba` spune daca reporneste)",
    };
    start_timer(b, secs)?;
    let ticks = inw(b + TMR) & 0x3FF;
    Ok(format!("ceasul de paza: armat, {} x 0,6 s (~{} s fara hranire pana la repornire){}", ticks, 2 * u64::from(ticks) * TICK_MS / 1000, note))
}

/// Loads the term, clears the two status bits, starts the timer and checks it really runs (firmware may lock it).
fn start_timer(b: u16, secs: u64) -> Result<(), String> {
    last_reset_by_watchdog(); // read before SECOND_TO_STS is cleared
    let ticks = (secs * 1000 / (2 * TICK_MS)).clamp(4, 0x3FF) as u16;
    outw(b + TMR, (inw(b + TMR) & !0x3FF) | ticks);
    outw(b + TCO1_STS, 1 << 3); // clear TIMEOUT (write 1 to clear)
    outw(b + TCO2_STS, 0b10); // clear SECOND_TO_STS
    outw(b + RLD, 1);
    outw(b + TCO1_CNT, inw(b + TCO1_CNT) & !TMR_HLT);
    if inw(b + TCO1_CNT) & TMR_HLT != 0 {
        return Err(String::from("ceasul nu porneste (TCO_TMR_HLT ramane 1: blocat de firmware)"));
    }
    Ok(())
}

enum NoReboot {
    Clear,
    WasSet,
    /// PCH 100 series and later: not in GCS; not read, not written.
    Elsewhere,
}

/// ICH-style chipsets (ICH6 … 9 series, QEMU q35): the NO_REBOOT bit (GCS bit 5, chipset configuration registers at
/// RCBA + 0x3410; RCBA = LPC config 0xF0 bits 31:14, bit 0 = enabled). When set, the watchdog never resets; `arm` clears
/// it (`probe` does not call this: it measures what the chipset really does). PCH 100 series and
/// later (RCBA not enabled, or no LPC bridge at 00:1f.0) keep it elsewhere: `Elsewhere`, nothing touched.
fn no_reboot_ich() -> Result<NoReboot, String> {
    let devs = crate::pci::devices();
    let Some(lpc) = devs.iter().find(|d| d.bus == 0 && d.dev == 0x1f && d.func == 0 && d.vendor == 0x8086) else {
        return Ok(NoReboot::Elsewhere);
    };
    let rcba = lpc.read32(0xF0);
    if rcba & 1 == 0 {
        return Ok(NoReboot::Elsewhere);
    }
    let gcs_phys = u64::from(rcba & 0xFFFF_C000) + 0x3410;
    let page = gcs_phys & !0xFFF;
    let virt = crate::mem::paging::map_mmio(page, 0x1000).map_err(|e| format!("maparea GCS: {:?}", e))? + (gcs_phys - page);
    // SAFETY: GCS is a documented 32-bit chipset register at RCBA + 0x3410, mapped uncached just above; only bit 5
    // (NO_REBOOT) changes, the rest is written back as read.
    unsafe {
        let p = virt as *mut u32;
        let v = p.read_volatile();
        if v & (1 << 5) != 0 {
            p.write_volatile(v & !(1 << 5));
        }
        Ok(if v & (1 << 5) != 0 { NoReboot::WasSet } else { NoReboot::Clear })
    }
}

/// What `probe` found (without a restart; with a working watchdog the machine restarts instead and the next boot's
/// `line` says "ultima repornire a venit de la ceasul de paza").
#[derive(Debug, PartialEq, Eq)]
pub enum Probe {
    /// The second timeout came (SECOND_TO_STS) and the machine did not restart: NO_REBOOT is on.
    NoReboot,
    /// No second timeout in the time given: the timer does not count down.
    NotCounting,
}

/// The verdict line of `probe` (pure, auto-test).
pub fn probe_line(p: &Probe) -> &'static str {
    match p {
        Probe::NoReboot => "paznic proba: al doilea termen a trecut si calculatorul NU a repornit = NO_REBOOT e pus de firmware; paznicul nu poate reporni aceasta placa (ramane doar citit)",
        Probe::NotCounting => "paznic proba: ceasul nu a ajuns la al doilea termen = nu numara pe aceasta placa; paznicul nu poate reporni",
    }
}

/// `paznic proba` (only with the key, by Adrian's hand): arms with the shortest term WITHOUT touching NO_REBOOT and
/// does not feed. A working watchdog restarts the machine (~5 s); otherwise the verdict says why not and the timer is
/// stopped again. Never call during a test on the card.
pub fn probe() -> Result<Probe, String> {
    if !armed_allowed() {
        return Err(format!("proba cere cheia lui Adrian {}", KEY));
    }
    if feeding() {
        return Err(String::from("ciclul tine ceasul acum; proba doar fara ciclu"));
    }
    let (b, _) = locate().map_err(String::from)?;
    start_timer(b, 5)?;
    let ticks = u64::from(inw(b + TMR) & 0x3FF);
    let wait = 2 * ticks * TICK_MS + 4_000;
    crate::info!("paznic proba: armat {} x 0,6 s, nehranit; astept {} s (repornirea = paznicul merge)", ticks, wait / 1000);
    crate::sched::sleep_ms(wait);
    let second = inw(b + TCO2_STS) & 0b10 != 0;
    outw(b + TCO1_CNT, inw(b + TCO1_CNT) | TMR_HLT);
    outw(b + TCO1_STS, 1 << 3);
    outw(b + TCO2_STS, 0b10);
    Ok(if second { Probe::NoReboot } else { Probe::NotCounting })
}

/// Reloads the timer (the system is alive).
pub fn feed() {
    if let Ok((b, _)) = locate() {
        if armed_allowed() {
            outw(b + RLD, 1);
        }
    }
}

/// Stops the timer.
pub fn disarm() {
    if let Ok((b, _)) = locate() {
        if armed_allowed() {
            outw(b + TCO1_CNT, inw(b + TCO1_CNT) | TMR_HLT);
        }
    }
}

/// Whether the feeding thread feeds now: the last logged line is at most `limit` old (pure, auto-test).
pub fn alive(now_ms: u64, last_line_ms: u64, limit_ms: u64) -> bool {
    now_ms.saturating_sub(last_line_ms) <= limit_ms
}

/// The test timing of the cycle's silence limit (QEMU scenarios).
#[allow(dead_code)]
pub fn silent_limit(ms: u64) {
    SILENT_LIMIT.store(ms, Ordering::Release);
}

/// A system thread that feeds the watchdog every `every_ms` while `FEEDING` is set AND the test still writes lines
/// (`log::last_line_ms`, at most `SILENT_LIMIT` old): if the scheduler or the interrupts freeze, or the test hangs
/// silently, the feeding stops and the chipset restarts the machine (P6-351 step 6).
pub fn start_feeding(every_ms: u64) {
    if FEEDING.swap(true, Ordering::AcqRel) {
        return;
    }
    static EVERY: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1000);
    EVERY.store(every_ms, Ordering::Relaxed);
    crate::sched::spawn_system(|| {
        while FEEDING.load(Ordering::Acquire) {
            if alive(crate::time::uptime_ms().unwrap_or(0), crate::log::last_line_ms(), SILENT_LIMIT.load(Ordering::Acquire)) {
                feed();
            }
            crate::sched::sleep_ms(EVERY.load(Ordering::Relaxed));
        }
    });
}

/// Whether the feeding thread of the cycle runs (P6-133: the live session then leaves the watchdog to the cycle).
pub fn feeding() -> bool {
    FEEDING.load(Ordering::Acquire)
}

/// Stops the feeding thread (the watchdog keeps running: test of the restart).
pub fn stop_feeding() {
    FEEDING.store(false, Ordering::Release);
}

/// The end of a cycle (its report): the feeding stops and the timer is halted, so an idle machine is not restarted.
pub fn end_cycle() {
    if feeding() {
        stop_feeding();
        disarm();
    }
}

/// The cycle mode (`ciclu`): the row for its report; arms and feeds only where arming is allowed.
pub fn for_cycle() -> String {
    let status = line();
    match arm(5 * 60) {
        Ok(msg) => {
            start_feeding(10_000);
            format!("{}\n{}", status, msg)
        }
        Err(why) => format!("{}\nceasul de paza: neactivat ({})", status, why),
    }
}

/// Scenario `tco` (test builds, QEMU q35 with `-global ICH9-LPC.noreboot=false`): armed and fed = no restart for
/// longer than the term; then the feeding stops and the machine must restart (the scenario expects a reset).
#[cfg(feature = "test-tco")]
pub fn self_test() {
    crate::info!("{}", line());
    let msg = arm(5).expect("test: tco: armare");
    crate::info!("{}", msg);
    start_feeding(500);
    let start = crate::time::uptime_ms().unwrap_or(0);
    while crate::time::uptime_ms().unwrap_or(0) < start + 12_000 {
        crate::sched::sleep_ms(500);
    }
    assert!(line().contains("PORNIT"), "test: tco: ceasul trebuia sa fie pornit");
    crate::info!("test: tco: hranit 12 s, nicio repornire");
    stop_feeding();
    crate::info!("test: tco: nu mai hranesc; astept repornirea");
    let start = crate::time::uptime_ms().unwrap_or(0);
    while crate::time::uptime_ms().unwrap_or(0) < start + 30_000 {
        crate::sched::sleep_ms(500);
    }
    panic!("test: tco: ceasul de paza nu a repornit calculatorul in 30 s");
}

/// Boot-time auto-test of the pure rules (every test build): the key, the silence limit, the probe's verdicts.
pub fn pure_test() {
    assert!(allowed(true, false) && allowed(false, true) && allowed(true, true) && !allowed(false, false), "tco: regula cheii");
    assert!(alive(10_000, 10_000, 0) && alive(70_000, 10_000, 60_000) && !alive(70_001, 10_000, 60_000), "tco: limita de tacere");
    assert!(alive(5, 10, 0), "tco: o linie scrisa dupa citirea ceasului = viu");
    assert!(CYCLE_SILENT_MS == 30 * 60_000 && KEY == "/usb/hub/permite-paznic");
    assert!(probe_line(&Probe::NoReboot).contains("NU a repornit") && probe_line(&Probe::NotCounting).contains("nu numara"));
}

/// Scenario `paznic-proba` (QEMU q35 with the default `noreboot=true`, the case of a firmware that set NO_REBOOT):
/// the probe arms without touching NO_REBOOT, the second timeout comes, the machine does not restart -> `NoReboot`,
/// and the timer is halted again.
#[cfg(feature = "test-paznic-proba")]
pub fn probe_test() {
    let p = probe().expect("test: paznic proba");
    crate::info!("{}", probe_line(&p));
    assert!(p == Probe::NoReboot, "test: paznic proba: {:?}", p);
    assert!(line().contains("oprit"), "test: paznic proba: ceasul trebuia oprit dupa proba: {}", line());
    crate::info!("test: paznic proba: NO_REBOOT gasit fara repornire, ceasul oprit");
}
