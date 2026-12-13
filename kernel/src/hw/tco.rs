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
//!
//! C-195 (8 Dec 2026: `paznic proba` froze the whole workstation, no restart): at the FIRST timeout the chipset raises
//! an SMI when SMI_EN.TCO_EN is set (ICH9 datasheet §13.8.3 "SMI_EN — PMBASE + 30h", bit 13 TCO_EN, bit 0 GBL_SMI_EN;
//! PCH 100-series vol. 2, the same register at ABASE + 30h), and the firmware's SMI handler may never give the processor
//! back. So: `smi_line` READS SMI_EN, GBL_SMI_LOCK (GEN_PMCON bit 4 SMI_LOCK, config 0xA0 of the LPC bridge on ICH
//! chipsets or of the PMC 00:1f.2 on PCH 100+) and TCO1_CNT (bit 12 TCO_LOCK: TCO_EN can no longer change; bit 9
//! NMI2SMI_EN); before arming, `smi_guard` turns TCO_EN off for as long as the timer runs (and puts it back after),
//! and refuses when it cannot (TCO_LOCK set, or the write does not hold). PMBASE comes from the FADT's PM1a event block
//! (ACPI 6.5 table 5.9), which on Intel chipsets is PMBASE + 0 (the PM timer at + 8 is the cross-check). The idea of
//! clearing TCO_EN before using the watchdog is also what open-source watchdog drivers do (ideas only, no code).

use alloc::{format, string::String};
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};

const RLD: u16 = 0x00;
const TCO1_STS: u16 = 0x04;
const TCO2_STS: u16 = 0x06;
const TCO1_CNT: u16 = 0x08;
const TMR: u16 = 0x12;
const TMR_HLT: u16 = 1 << 11;
const TICK_MS: u64 = 600;
/// C-195: SMI_EN is at PMBASE + 0x30 (32 bit).
const SMI_EN_OFF: u16 = 0x30;
const GBL_SMI_EN: u32 = 1;
const TCO_EN: u32 = 1 << 13;
/// TCO1_CNT bit 12: TCO_EN is locked until the next reset; bit 9: NMIs become SMIs.
const TCO_LOCK: u16 = 1 << 12;
const NMI2SMI_EN: u16 = 1 << 9;
/// Adrian's third key (P6-351 step 6): with it on the stick the watchdog is armed on a real computer too.
pub const KEY: &str = "/usb/hub/permite-paznic";
/// A cycle whose test wrote no line (serial / journal) for this long is no longer fed: the chipset restarts it.
pub const CYCLE_SILENT_MS: u64 = 30 * 60_000;

static BASE: AtomicU16 = AtomicU16::new(0);
static FEEDING: AtomicBool = AtomicBool::new(false);
static SILENT_LIMIT: AtomicU64 = AtomicU64::new(CYCLE_SILENT_MS);
/// The watchdog's verdict on the last reset, read once before anything clears it: 0 unknown, 1 no, 2 yes.
static BOOT_BY_WATCHDOG: AtomicU8 = AtomicU8::new(0);
/// C-195: the TCO block was found in the LPC bridge (ICH style): PMBASE = TCO base - 0x60 there.
static VIA_LPC: AtomicBool = AtomicBool::new(false);
/// C-195: `smi_guard` turned TCO_EN off; `smi_restore` puts it back (once).
static TCO_EN_CLEARED: AtomicBool = AtomicBool::new(false);
static SMI_PORT: AtomicU32 = AtomicU32::new(0);

fn inw(port: u16) -> u16 {
    let v: u16;
    // SAFETY: only called on the TCO block found by `locate` (ports given by the chipset's own configuration); reading
    // these registers has no side effect.
    unsafe { core::arch::asm!("in ax, dx", out("ax") v, in("dx") port, options(nomem, nostack, preserves_flags)) }
    v
}

fn inl(port: u16) -> u32 {
    let v: u32;
    // SAFETY: only called on SMI_EN (PMBASE + 0x30, PMBASE from the firmware's FADT or the chipset); reading it has no
    // side effect.
    unsafe { core::arch::asm!("in eax, dx", out("eax") v, in("dx") port, options(nomem, nostack, preserves_flags)) }
    v
}

fn outl(port: u16, v: u32) {
    // SAFETY: only `smi_guard` / `smi_restore` write SMI_EN, only bit 13 (TCO_EN) changes, the rest is written back as
    // read; only where `armed_allowed` says (test builds, or Adrian's key on the stick).
    unsafe { core::arch::asm!("out dx, eax", in("dx") port, in("eax") v, options(nomem, nostack, preserves_flags)) }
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
    VIA_LPC.store(how.starts_with("LPC"), Ordering::Relaxed);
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

/// C-195: what the chipset does with the watchdog's first timeout, read from SMI_EN, GBL_SMI_LOCK and TCO1_CNT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Smi {
    pub port: u16,
    pub en: u32,
    /// GEN_PMCON SMI_LOCK; `None` when the register's device is not on PCI (hidden PMC).
    pub lock: Option<bool>,
    pub cnt: u16,
}

/// C-195: PMBASE (the ACPI I/O base) and where it came from: the FADT's PM1a event block; on ICH-style chipsets the
/// TCO base - 0x60 when the FADT has none.
fn pmbase() -> Result<(u16, &'static str), String> {
    if let Some(p) = crate::acpi::fadt::pm1a_port() {
        return Ok((p, "FADT PM1a_EVT_BLK"));
    }
    let (b, _) = locate().map_err(String::from)?;
    if VIA_LPC.load(Ordering::Relaxed) {
        return Ok((b - 0x60, "TCO - 0x60"));
    }
    Err(String::from("FADT fara PM1a_EVT_BLK: nu stiu unde e SMI_EN"))
}

/// C-195: GBL_SMI_LOCK (bit 4 of GEN_PMCON at config 0xA0): of the LPC bridge on ICH chipsets, of the PMC 00:1f.2 on
/// PCH 100+; `None` when that device is not visible.
fn smi_lock() -> Option<bool> {
    let dev = if VIA_LPC.load(Ordering::Relaxed) { (0x1f, 0) } else { (0x1f, 2) };
    crate::pci::devices().iter().find(|d| d.bus == 0 && d.dev == dev.0 && d.func == dev.1 && d.vendor == 0x8086).map(|d| d.read32(0xA0) & (1 << 4) != 0)
}

/// C-195: reads SMI_EN, GBL_SMI_LOCK and TCO1_CNT (no write).
pub fn smi() -> Result<Smi, String> {
    let (b, _) = locate().map_err(String::from)?;
    let (pm, _) = pmbase()?;
    let port = pm + SMI_EN_OFF;
    SMI_PORT.store(u32::from(port), Ordering::Relaxed);
    Ok(Smi { port, en: inl(port), lock: smi_lock(), cnt: inw(b + TCO1_CNT) })
}

/// C-195: what the guard does with these values (pure, auto-test): `Ok(false)` = TCO_EN off, nothing to do;
/// `Ok(true)` = TCO_EN on, to be turned off for the probe; `Err` = on and locked: no probe, no arming.
pub fn smi_verdict(en: u32, cnt: u16) -> Result<bool, &'static str> {
    if en & TCO_EN == 0 {
        Ok(false)
    } else if cnt & TCO_LOCK != 0 {
        Err("TCO_EN e pus si blocat de TCO_LOCK (TCO1_CNT bit 12): la primul termen procesorul ar intra in SMI, la firmware, ca la proba din 8 dec; nu armez")
    } else {
        Ok(true)
    }
}

fn yes(b: bool) -> &'static str {
    if b { "da" } else { "nu" }
}

/// C-195: one line for `paznic`: SMI_EN (GBL_SMI_EN, TCO_EN), GBL_SMI_LOCK and TCO1_CNT (TCO_LOCK, NMI2SMI_EN).
pub fn smi_line() -> String {
    let (pm, from) = match pmbase() {
        Ok(p) => p,
        Err(why) => return format!("SMI (paznic): necitit ({})", why),
    };
    match smi() {
        Err(why) => format!("SMI (paznic): necitit ({})", why),
        Ok(s) => {
            let timer = crate::acpi::fadt::pm_timer().map(|(t, _)| t);
            format!(
                "SMI (paznic): PMBASE {:#x} ({}{}); SMI_EN {:#010x}: GBL_SMI_EN {}, TCO_EN {}; GBL_SMI_LOCK {}; TCO1_CNT {:#06x}: TCO_LOCK {}, NMI2SMI_EN {}; {}",
                pm,
                from,
                match timer {
                    Some(t) if t == pm + 8 => ", temporizatorul PM la +8: se potriveste",
                    Some(_) => ", temporizatorul PM NU e la +8",
                    None => "",
                },
                s.en,
                yes(s.en & GBL_SMI_EN != 0),
                yes(s.en & TCO_EN != 0),
                s.lock.map_or("necitit (PMC ascuns)", yes),
                s.cnt,
                yes(s.cnt & TCO_LOCK != 0),
                yes(s.cnt & NMI2SMI_EN != 0),
                match smi_verdict(s.en, s.cnt) {
                    Ok(false) => "primul termen nu cere SMI",
                    Ok(true) => "TCO_EN pus: inainte de armare il opresc (si il pun la loc dupa)",
                    Err(_) => "TCO_EN pus si BLOCAT: proba si armarea refuzate",
                }
            )
        }
    }
}

/// C-195: before the timer runs: TCO_EN off (remembered for `smi_restore`), or `Err` when it is on and cannot be turned
/// off (TCO_LOCK, or the write does not hold) or SMI_EN cannot be read at all.
fn smi_guard() -> Result<&'static str, String> {
    let s = smi().map_err(|e| format!("nu pot citi SMI_EN ({}); fara el nu armez", e))?;
    match smi_verdict(s.en, s.cnt) {
        Ok(false) => Ok(""),
        Err(why) => Err(String::from(why)),
        Ok(true) => {
            outl(s.port, s.en & !TCO_EN);
            if inl(s.port) & TCO_EN != 0 {
                return Err(String::from("TCO_EN e pus si nu se poate opri (scrierea in SMI_EN nu tine): la primul termen procesorul ar intra in SMI, la firmware; nu armez"));
            }
            TCO_EN_CLEARED.store(true, Ordering::Release);
            Ok("; TCO_EN era pus: oprit cat merge ceasul (pus la loc dupa)")
        }
    }
}

/// C-195: puts TCO_EN back if `smi_guard` turned it off.
fn smi_restore() {
    if TCO_EN_CLEARED.swap(false, Ordering::AcqRel) {
        let port = SMI_PORT.load(Ordering::Relaxed) as u16;
        if port != 0 {
            outl(port, inl(port) | TCO_EN);
        }
    }
}

/// C-195 (QEMU tests only): sets TCO_EN, and TCO_LOCK when `lock` (irreversible until reset), as a firmware might.
#[cfg(feature = "test-paznic-proba")]
fn test_set_firmware_bits(lock: bool) {
    let s = smi().expect("test: SMI_EN");
    outl(s.port, s.en | TCO_EN);
    if lock {
        let (b, _) = locate().expect("test: TCO");
        outw(b + TCO1_CNT, inw(b + TCO1_CNT) | TCO_LOCK);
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
    // C-195: first the SMI guard (it refuses without writing anything when TCO_EN is locked).
    let smi_note = smi_guard()?;
    let note = match no_reboot_ich() {
        Ok(NoReboot::WasSet) => "; NO_REBOOT era pus, l-am scos",
        Ok(NoReboot::Clear) => "",
        Ok(NoReboot::Elsewhere) => "; NO_REBOOT pe cip seria 100+: necitit, neatins (`paznic proba` spune daca reporneste)",
        Err(e) => {
            smi_restore();
            return Err(e);
        }
    };
    if let Err(e) = start_timer(b, secs) {
        smi_restore();
        return Err(e);
    }
    let ticks = inw(b + TMR) & 0x3FF;
    Ok(format!("ceasul de paza: armat, {} x 0,6 s (~{} s fara hranire pana la repornire){}{}", ticks, 2 * u64::from(ticks) * TICK_MS / 1000, note, smi_note))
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
    crate::info!("paznic proba: {}", smi_line());
    let smi_note = smi_guard()?;
    if let Err(e) = start_timer(b, 5) {
        smi_restore();
        return Err(e);
    }
    let ticks = u64::from(inw(b + TMR) & 0x3FF);
    let wait = 2 * ticks * TICK_MS + 4_000;
    crate::info!("paznic proba: armat {} x 0,6 s, nehranit; astept {} s (repornirea = paznicul merge){}", ticks, wait / 1000, smi_note);
    crate::sched::sleep_ms(wait);
    let second = inw(b + TCO2_STS) & 0b10 != 0;
    outw(b + TCO1_CNT, inw(b + TCO1_CNT) | TMR_HLT);
    outw(b + TCO1_STS, 1 << 3);
    outw(b + TCO2_STS, 0b10);
    smi_restore();
    Ok(if second { Probe::NoReboot } else { Probe::NotCounting })
}

/// Reloads the timer (the system is alive).
pub fn feed() {
    super::paznic_nucleu::pet(); // P6-429: the same feeding, for the watchdog on its own core
    if let Ok((b, _)) = locate() {
        if armed_allowed() {
            outw(b + RLD, 1);
        }
    }
}

/// Stops the timer.
pub fn disarm() {
    super::paznic_nucleu::disarm(); // P6-429
    if let Ok((b, _)) = locate() {
        if armed_allowed() {
            outw(b + TCO1_CNT, inw(b + TCO1_CNT) | TMR_HLT);
            smi_restore();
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
    let status = format!("{}\n{}", line(), smi_line());
    match arm(5 * 60) {
        Ok(msg) => {
            start_feeding(10_000);
            format!("{}\n{}", status, msg)
        }
        // P6-429: the TCO cannot be used (on the workstation: TCO_EN locked) -> the watchdog on its own core, where
        // allowed (QEMU, or Adrian's key `permite-paznic-nucleu` on the stick).
        Err(why) if super::paznic_nucleu::armed_allowed() => match super::paznic_nucleu::arm(5 * 60) {
            Ok(msg) => {
                start_feeding(10_000);
                format!("{}\nceasul de paza: neactivat ({})\n{}", status, why, msg)
            }
            Err(e) => format!("{}\nceasul de paza: neactivat ({})\npaznicul pe nucleu: neactivat ({})", status, why, e),
        },
        Err(why) => format!("{}\nceasul de paza: neactivat ({})\n{}", status, why, super::paznic_nucleu::line()),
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
    // P6-439: a long job's step (`auto::push_safety_clock`) is a sign of life, as a written line.
    // P6-448 (CI 683): the line time is read ONCE and BEFORE the clock: a line written by another core between the two
    // reads (the boot's other threads log at the same time) made `last <= now` false, a test race, not a defect.
    let before = crate::time::uptime_ms().unwrap_or(0);
    crate::log::mark_alive();
    let last = crate::log::last_line_ms();
    let now = crate::time::uptime_ms().unwrap_or(0);
    assert!(before <= last && last <= now && alive(now, last, 1_000), "tco: pasul unei lucrari lungi = viu ({} {} {})", before, last, now);
    assert!(CYCLE_SILENT_MS == 30 * 60_000 && KEY == "/usb/hub/permite-paznic");
    assert!(probe_line(&Probe::NoReboot).contains("NU a repornit") && probe_line(&Probe::NotCounting).contains("nu numara"));
    // C-195: TCO_EN off = nothing; on = turned off for the probe; on + TCO_LOCK = refused.
    assert!(smi_verdict(0x1, 0) == Ok(false) && smi_verdict(0x1, TCO_LOCK) == Ok(false), "tco: SMI fara TCO_EN");
    assert!(smi_verdict(TCO_EN | GBL_SMI_EN, TMR_HLT) == Ok(true), "tco: TCO_EN de oprit");
    assert!(smi_verdict(TCO_EN, TCO_LOCK | TMR_HLT).is_err_and(|w| w.contains("TCO_LOCK")), "tco: TCO_EN blocat");
}

/// Scenario `paznic-proba` (QEMU q35 with the default `noreboot=true`, the case of a firmware that set NO_REBOOT):
/// the probe arms without touching NO_REBOOT, the second timeout comes, the machine does not restart -> `NoReboot`,
/// and the timer is halted again.
#[cfg(feature = "test-paznic-proba")]
pub fn probe_test() {
    crate::info!("{}", smi_line());
    let p = probe().expect("test: paznic proba");
    crate::info!("{}", probe_line(&p));
    assert!(p == Probe::NoReboot, "test: paznic proba: {:?}", p);
    assert!(line().contains("oprit"), "test: paznic proba: ceasul trebuia oprit dupa proba: {}", line());
    crate::info!("test: paznic proba: NO_REBOOT gasit fara repornire, ceasul oprit");
    // C-195: a firmware that left TCO_EN on: the probe turns it off while the timer runs, then puts it back.
    test_set_firmware_bits(false);
    assert!(smi().expect("test: SMI").en & TCO_EN != 0, "test: paznic proba: TCO_EN nu s-a pus");
    let p = probe().expect("test: paznic proba cu TCO_EN");
    assert!(p == Probe::NoReboot, "test: paznic proba cu TCO_EN: {:?}", p);
    assert!(smi().expect("test: SMI").en & TCO_EN != 0, "test: paznic proba: TCO_EN nu a fost pus la loc");
    crate::info!("test: paznic proba: TCO_EN oprit pe durata probei si pus la loc");
    // ... and with TCO_LOCK as well: refused, nothing armed.
    test_set_firmware_bits(true);
    crate::info!("{}", smi_line());
    let why = probe().expect_err("test: paznic proba trebuia refuzata cu TCO_LOCK");
    crate::info!("paznic proba: nu pornesc ({})", why);
    assert!(why.contains("TCO_LOCK") && line().contains("oprit"), "test: paznic proba cu TCO_LOCK: {} / {}", why, line());
    assert!(arm(60).is_err_and(|w| w.contains("TCO_LOCK")) && line().contains("oprit"), "test: armarea cu TCO_LOCK");
    crate::info!("test: paznic proba: TCO_EN blocat = proba si armarea refuzate, ceasul oprit");
}
