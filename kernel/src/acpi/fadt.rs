//! FADT (signature `FACP`): the reset register, used by `reboot`, and the ACPI PM timer port (P6-79, a reference
//! clock for the APIC calibration when the PIT does not count). P6-578: the switch-off (S5): the PM1 control blocks from the
//! FADT and the `\_S5` package from the DSDT, read once at boot.
//! Written from the ACPI Specification 6.5, §5.2.9 (FADT layout) and §5.2.3.2 (Generic Address Structure).

/// Where the reset register lives (`RESET_REG.AddressSpaceId`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Space {
    Memory,
    Io,
    /// PCI configuration space of a function on segment 0, bus 0.
    PciConfig,
    Other(u8),
}

/// The reset register and the value that resets the machine when written to it.
#[derive(Clone, Copy, Debug)]
pub struct ResetReg {
    pub space: Space,
    pub bit_width: u8,
    pub address: u64,
    pub value: u8,
    /// `RESET_REG_SUP` (FADT Flags bit 10): the firmware says the register works.
    pub supported: bool,
}

// FADT byte offsets (ACPI 6.5, table 5.9).
const FLAGS: usize = 112;
const RESET_REG: usize = 116;
const RESET_VALUE: usize = 128;
const RESET_REG_SUP: u32 = 1 << 10;
const PM_TMR_BLK: usize = 76;
/// C-195: the PM1a event block (on Intel chipsets its port is the ACPI I/O base, PMBASE / ABASE).
const PM1A_EVT_BLK: usize = 56;
const X_PM1A_EVT_BLK: usize = 148;
const X_PM_TMR_BLK: usize = 208;
/// P6-578: the DSDT, the SMI command port and its "ACPI on" value, the PM1 control blocks (ACPI 6.5, table 5.9).
const DSDT: usize = 40;
const X_DSDT: usize = 140;
const SMI_CMD: usize = 48;
const ACPI_ENABLE: usize = 52;
const PM1A_CNT_BLK: usize = 64;
const PM1B_CNT_BLK: usize = 68;
const X_PM1A_CNT_BLK: usize = 172;
const X_PM1B_CNT_BLK: usize = 184;
/// FADT Flags bit 8: the PM timer counter is 32 bits wide (else 24).
const TMR_VAL_EXT: u32 = 1 << 8;

static mut RESET: Option<ResetReg> = None;
/// P6-79: the PM timer's I/O port and whether it is 32 bits wide (0 = none).
static PM_PORT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// C-195: the PM1a event block's I/O port (0 = none).
static PM1A_PORT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// P6-578: the switch-off, read at boot (all 0 = unknown): PM1a_CNT | PM1b_CNT << 16 | SLP_TYPa << 32 | SLP_TYPb << 40 | 1 << 48.
static S5: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// P6-578: SMI_CMD | ACPI_ENABLE << 16 (0 = the firmware has no ACPI switch: ACPI is always on).
static SMI: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// P6-578: what the switch-off needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sleep {
    pub pm1a_cnt: u16,
    /// 0 = none.
    pub pm1b_cnt: u16,
    pub typ_a: u8,
    pub typ_b: u8,
    /// (SMI_CMD, ACPI_ENABLE), when ACPI must be switched on first.
    pub smi: Option<(u16, u8)>,
}

/// An I/O port from a 32-bit block field and its 64-bit GAS (ACPI 2+, I/O space only, wins when present).
fn io_block(fadt: &[u8], old: usize, gas: usize) -> Option<u16> {
    if fadt.len() >= gas + 12 && fadt[gas] == 1 {
        let a = u64::from_le_bytes(fadt[gas + 4..gas + 12].try_into().ok()?);
        if a != 0 && a <= 0xFFFF {
            return Some(a as u16);
        }
    }
    let a = u32::from_le_bytes(fadt.get(old..old + 4)?.try_into().ok()?);
    (a != 0 && a <= 0xFFFF).then_some(a as u16)
}

/// P6-578: (PM1a_CNT, PM1b_CNT, SMI_CMD and ACPI_ENABLE) from the raw FADT.
pub fn decode_pm1_cnt(fadt: &[u8]) -> (Option<u16>, Option<u16>, Option<(u16, u8)>) {
    let a = io_block(fadt, PM1A_CNT_BLK, X_PM1A_CNT_BLK);
    let b = io_block(fadt, PM1B_CNT_BLK, X_PM1B_CNT_BLK);
    let smi = fadt.get(SMI_CMD..SMI_CMD + 4).and_then(|s| {
        let port = u32::from_le_bytes(s.try_into().ok()?);
        let on = *fadt.get(ACPI_ENABLE)?;
        (port != 0 && port <= 0xFFFF && on != 0).then_some((port as u16, on))
    });
    (a, b, smi)
}

/// P6-578: the DSDT's physical address (`X_DSDT` when there, else `DSDT`).
fn dsdt_address(fadt: &[u8]) -> Option<u64> {
    if let Some(x) = fadt.get(X_DSDT..X_DSDT + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).filter(|a| *a != 0) {
        return Some(x);
    }
    let a = u32::from_le_bytes(fadt.get(DSDT..DSDT + 4)?.try_into().ok()?);
    (a != 0).then_some(a as u64)
}

/// P6-578: `(SLP_TYPa, SLP_TYPb)` of the `\_S5` object in AML: `Name (_S5, Package () { a, b, ... })` (ACPI 6.5 §7.4.2, §20.2.5.2
/// NameOp 0x08, §20.2.5.4 PackageOp 0x12, §20.2.4 PkgLength; the values as ZeroOp, OneOp or BytePrefix 0x0A). An `_S5` written
/// in any other way (a method, inside a condition) gives `None`: no switch-off rather than a wrong one.
pub fn decode_s5(aml: &[u8]) -> Option<(u8, u8)> {
    let at = aml.windows(4).enumerate().find_map(|(i, w)| {
        let named = (i >= 1 && aml[i - 1] == 0x08) || (i >= 2 && aml[i - 2] == 0x08 && aml[i - 1] == b'\\');
        (w == b"_S5_" && named && aml.get(i + 4) == Some(&0x12)).then_some(i + 5)
    })?;
    let lead = *aml.get(at)?;
    let mut p = at + 1 + (lead >> 6) as usize; // the PkgLength bytes
    let count = *aml.get(p)?;
    p += 1;
    if count < 1 {
        return None;
    }
    let mut value = || -> Option<u8> {
        let v = match *aml.get(p)? {
            0x00 => (0, 1),
            0x01 => (1, 1),
            0x0A => (*aml.get(p + 1)?, 2),
            _ => return None,
        };
        p += v.1;
        Some(v.0)
    };
    let a = value()?;
    let b = if count >= 2 { value()? } else { 0 };
    (a <= 7 && b <= 7).then_some((a, b))
}

/// P6-578: what the switch-off needs, read at boot; `None` = this machine cannot be switched off by the OS.
pub fn sleep_s5() -> Option<Sleep> {
    let v = S5.load(core::sync::atomic::Ordering::Relaxed);
    if v >> 48 == 0 {
        return None;
    }
    let smi = SMI.load(core::sync::atomic::Ordering::Relaxed);
    Some(Sleep {
        pm1a_cnt: v as u16,
        pm1b_cnt: (v >> 16) as u16,
        typ_a: (v >> 32) as u8 & 7,
        typ_b: (v >> 40) as u8 & 7,
        smi: (smi != 0).then_some((smi as u16, (smi >> 16) as u8)),
    })
}

fn read_s5(fadt: &[u8]) {
    let (Some(a), b, smi) = decode_pm1_cnt(fadt) else {
        crate::info!("acpi: fara PM1a_CNT_BLK: OS-ul nu poate opri calculatorul");
        return;
    };
    let Some((_, dsdt)) = dsdt_address(fadt).and_then(super::table_at) else {
        crate::warn!("acpi: DSDT lipseste: OS-ul nu poate opri calculatorul");
        return;
    };
    // SAFETY: `table_at` returned a checked, reachable table; its length is in its header.
    let len = unsafe { (dsdt.add(4) as *const u32).read_unaligned() } as usize;
    // SAFETY: as above, `len` bytes from `dsdt` are reachable.
    let aml = unsafe { core::slice::from_raw_parts(dsdt, len) };
    match decode_s5(&aml[36.min(len)..]) {
        Some((ta, tb)) => {
            let v = u64::from(a) | u64::from(b.unwrap_or(0)) << 16 | u64::from(ta) << 32 | u64::from(tb) << 40 | 1 << 48;
            S5.store(v, core::sync::atomic::Ordering::Relaxed);
            if let Some((port, on)) = smi {
                SMI.store(u32::from(port) | u32::from(on) << 16, core::sync::atomic::Ordering::Relaxed);
            }
            crate::info!("acpi: oprirea (S5): PM1a_CNT {:#x}{}, SLP_TYP {} / {}", a, b.map(|b| alloc::format!(", PM1b_CNT {:#x}", b)).unwrap_or_default(), ta, tb);
        }
        None => crate::warn!("acpi: DSDT fara un pachet _S5_ simplu: OS-ul nu poate opri calculatorul"),
    }
}

/// C-195: the PM1a event block's I/O port from the raw FADT: `X_PM1a_EVT_BLK` first (ACPI 2+, only in I/O space),
/// else `PM1a_EVT_BLK`.
pub fn decode_pm1a(fadt: &[u8]) -> Option<u16> {
    if fadt.len() >= X_PM1A_EVT_BLK + 12 && fadt[X_PM1A_EVT_BLK] == 1 {
        let a = u64::from_le_bytes(fadt[X_PM1A_EVT_BLK + 4..X_PM1A_EVT_BLK + 12].try_into().ok()?);
        if a != 0 && a <= 0xFFFF {
            return Some(a as u16);
        }
    }
    let a = u32::from_le_bytes(fadt.get(PM1A_EVT_BLK..PM1A_EVT_BLK + 4)?.try_into().ok()?);
    (a != 0 && a <= 0xFFFF).then_some(a as u16)
}

/// C-195: the PM1a event block's I/O port read at boot (on Intel chipsets = PMBASE), if the FADT has one.
pub fn pm1a_port() -> Option<u16> {
    let v = PM1A_PORT.load(core::sync::atomic::Ordering::Relaxed);
    (v != 0).then_some(v as u16)
}

/// P6-79: the ACPI PM timer from the raw FADT: (I/O port, 32-bit counter). `X_PM_TMR_BLK` first (ACPI 2+, only
/// when it is in I/O space), else `PM_TMR_BLK`.
pub fn decode_pm_timer(fadt: &[u8]) -> Option<(u16, bool)> {
    if fadt.len() < FLAGS + 4 {
        return None;
    }
    let flags = u32::from_le_bytes(fadt[FLAGS..FLAGS + 4].try_into().ok()?);
    let wide = flags & TMR_VAL_EXT != 0;
    if fadt.len() >= X_PM_TMR_BLK + 12 && fadt[X_PM_TMR_BLK] == 1 {
        let a = u64::from_le_bytes(fadt[X_PM_TMR_BLK + 4..X_PM_TMR_BLK + 12].try_into().ok()?);
        if a != 0 && a <= 0xFFFF {
            return Some((a as u16, wide));
        }
    }
    let a = u32::from_le_bytes(fadt[PM_TMR_BLK..PM_TMR_BLK + 4].try_into().ok()?);
    (a != 0 && a <= 0xFFFF).then_some((a as u16, wide))
}

/// P6-79: the ACPI PM timer read at boot, if the FADT has one in I/O space.
pub fn pm_timer() -> Option<(u16, bool)> {
    let v = PM_PORT.load(core::sync::atomic::Ordering::Relaxed);
    (v & 0xFFFF != 0).then_some((v as u16, v >> 16 != 0))
}

/// Decodes the reset register from the raw FADT bytes (`None` if the table is too short to have one).
pub fn decode(fadt: &[u8]) -> Option<ResetReg> {
    if fadt.len() <= RESET_VALUE {
        return None;
    }
    let flags = u32::from_le_bytes(fadt[FLAGS..FLAGS + 4].try_into().ok()?);
    let gas = &fadt[RESET_REG..RESET_REG + 12];
    let space = match gas[0] {
        0 => Space::Memory,
        1 => Space::Io,
        2 => Space::PciConfig,
        n => Space::Other(n),
    };
    let address = u64::from_le_bytes(gas[4..12].try_into().ok()?);
    if address == 0 {
        return None;
    }
    Some(ResetReg { space, bit_width: gas[1], address, value: fadt[RESET_VALUE], supported: flags & RESET_REG_SUP != 0 })
}

/// Reads the FADT once at boot (the reset path must not map memory or take locks).
pub fn init() {
    let Some((p, len)) = super::find(b"FACP") else {
        crate::warn!("acpi: FADT lipseste (reboot fara RESET_REG)");
        return;
    };
    // SAFETY: `find` returned a checked, reachable table of `len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(p, len) };
    if let Some((port, wide)) = decode_pm_timer(bytes) {
        PM_PORT.store(u32::from(port) | (u32::from(wide) << 16), core::sync::atomic::Ordering::Relaxed);
        crate::info!("acpi: temporizator PM la portul {:#x} ({} biti)", port, if wide { 32 } else { 24 });
    }
    if let Some(p) = decode_pm1a(bytes) {
        PM1A_PORT.store(u32::from(p), core::sync::atomic::Ordering::Relaxed);
    }
    read_s5(bytes);
    let r = decode(bytes);
    match r {
        Some(r) => {
            // A memory reset register is mapped now, while mapping is still safe.
            if r.space == Space::Memory {
                if let Err(e) = crate::mem::paging::map_mmio(r.address, 1) {
                    crate::warn!("acpi: nu pot mapa RESET_REG {:#x}: {:?}", r.address, e);
                }
            }
            crate::info!(
                "acpi: FADT rev {}, RESET_REG {} {:#x} <- {:#04x} ({}, {} biti)",
                bytes[8],
                space_name(r.space),
                r.address,
                r.value,
                if r.supported { "declarat suportat" } else { "NEdeclarat suportat" },
                r.bit_width
            );
        }
        None => crate::info!("acpi: FADT rev {} ({} octeti) fara RESET_REG", bytes[8], len),
    }
    // SAFETY: single-threaded boot; read-only afterwards.
    unsafe { RESET = r };
}

/// The reset register read at boot, if any.
pub fn reset_reg() -> Option<ResetReg> {
    // SAFETY: written once during boot, read-only afterwards.
    unsafe { *core::ptr::addr_of!(RESET) }
}

pub fn space_name(s: Space) -> &'static str {
    match s {
        Space::Memory => "mem",
        Space::Io => "io",
        Space::PciConfig => "pci",
        Space::Other(_) => "alt-spatiu",
    }
}

#[cfg(feature = "qemu-test")]
pub fn self_test() -> bool {
    let mut t = [0u8; 132];
    t[FLAGS + 1] = 0x04; // bit 10
    t[RESET_REG] = 1;
    t[RESET_REG + 1] = 8;
    t[RESET_REG + 4] = 0xF9;
    t[RESET_REG + 5] = 0x0C;
    t[RESET_VALUE] = 6;
    let ok1 = matches!(decode(&t), Some(ResetReg { space: Space::Io, address: 0xCF9, value: 6, supported: true, .. }));
    let ok2 = decode(&t[..116]).is_none(); // FADT 1.0: too short
    t[FLAGS + 1] = 0;
    let ok3 = matches!(decode(&t), Some(ResetReg { supported: false, .. }));
    // P6-79: PM_TMR_BLK 0x608, 24 bits; then X_PM_TMR_BLK (I/O) 0xB008 with TMR_VAL_EXT -> 32 bits.
    let mut f = [0u8; 220];
    f[PM_TMR_BLK] = 0x08;
    f[PM_TMR_BLK + 1] = 0x06;
    let ok4 = decode_pm_timer(&f) == Some((0x608, false));
    f[FLAGS + 1] = 0x01; // bit 8
    f[X_PM_TMR_BLK] = 1;
    f[X_PM_TMR_BLK + 4] = 0x08;
    f[X_PM_TMR_BLK + 5] = 0xB0;
    let ok5 = decode_pm_timer(&f) == Some((0xB008, true));
    // C-195: PM1a_EVT_BLK 0x1800; then X_PM1a_EVT_BLK (I/O) 0x600 wins; missing -> None.
    let ok6 = decode_pm1a(&[0u8; 60]).is_none();
    f[PM1A_EVT_BLK + 1] = 0x18;
    let ok7 = decode_pm1a(&f) == Some(0x1800);
    f[X_PM1A_EVT_BLK] = 1;
    f[X_PM1A_EVT_BLK + 5] = 0x06;
    let ok8 = decode_pm1a(&f) == Some(0x600);
    // P6-578: PM1a_CNT 0x604 (old field), then X_PM1a_CNT (I/O) 0xB004 wins; PM1b none; SMI_CMD 0xB2 with ACPI_ENABLE 0xF1.
    let mut c = [0u8; 200];
    c[PM1A_CNT_BLK] = 0x04;
    c[PM1A_CNT_BLK + 1] = 0x06;
    c[SMI_CMD] = 0xB2;
    c[ACPI_ENABLE] = 0xF1;
    let ok9 = decode_pm1_cnt(&c) == (Some(0x604), None, Some((0xB2, 0xF1)));
    c[X_PM1A_CNT_BLK] = 1;
    c[X_PM1A_CNT_BLK + 4] = 0x04;
    c[X_PM1A_CNT_BLK + 5] = 0xB0;
    c[ACPI_ENABLE] = 0;
    let ok10 = decode_pm1_cnt(&c) == (Some(0xB004), None, None);
    // `Name (\_S5, Package (4) { 5, 0, 0, 0 })` as compilers write it, the short forms, and what is refused.
    let ok11 = decode_s5(&[0x10, 0x08, b'\\', b'_', b'S', b'5', b'_', 0x12, 0x0A, 0x04, 0x0A, 0x05, 0x00, 0x00, 0x00]) == Some((5, 0));
    let ok12 = decode_s5(&[0x08, b'_', b'S', b'5', b'_', 0x12, 0x06, 0x02, 0x0A, 0x07, 0x01]) == Some((7, 1));
    let ok13 = decode_s5(&[0x08, b'_', b'S', b'5', b'_', 0x12, 0x40, 0x00, 0x02, 0x0A, 0x05, 0x0A, 0x05]) == Some((5, 5)); // 2-byte PkgLength
    let ok14 = decode_s5(&[0x14, b'_', b'S', b'5', b'_', 0x00]).is_none() // a method
        && decode_s5(&[0x08, b'_', b'S', b'5', b'_', 0x12, 0x04, 0x01, 0x0A, 0x09]).is_none() // past 3 bits
        && decode_s5(&[0x08, b'_', b'S', b'5', b'_', 0x12, 0x04, 0x02, 0x0C]).is_none(); // not a constant
    ok1 && ok2 && ok3 && ok4 && ok5 && ok6 && ok7 && ok8 && ok9 && ok10 && ok11 && ok12 && ok13 && ok14
}
