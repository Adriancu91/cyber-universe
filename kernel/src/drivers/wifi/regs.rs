//! P6-TUF-91 step 3: how the driver talks to the adapter — 32-bit register reads and writes. Two implementations:
//! the real adapter through BAR0 (`Mmio`, only after Adrian types DA, step 5) and the simulated adapter of the test
//! builds (`imitata::Imitata`). The driver code above is the same for both.
//!
//! Offsets and bits: iwlwifi `iwl-csr.h`, `iwl-prph.h`, `iwl-fh.h`, `fw/api/ctxt-info.h` (GPL-2.0 OR BSD-3-Clause), read
//! as a specification. Values marked "(to check on the adapter)" were not in the parts read and come from what is known
//! of the driver; the simulated adapter uses the same values, so only the real adapter can confirm them.

// Used by `wifi porneste` on the real adapter (step 5); until then by the simulated adapter of the test builds.
#![allow(dead_code)]

pub const CSR_HW_IF_CONFIG: u32 = 0x000;
pub const CSR_INT: u32 = 0x008;
pub const CSR_INT_MASK: u32 = 0x00C;
pub const CSR_FH_INT_STATUS: u32 = 0x010;
pub const CSR_RESET: u32 = 0x020;
pub const CSR_GP_CNTRL: u32 = 0x024;
pub const CSR_HW_REV: u32 = 0x028;
/// The context info's physical address (64-bit, low word first).
pub const CSR_CTXT_INFO_BA: u32 = 0x040;

/// HW_IF_CONFIG bits. NIC_READY / PREPARE / PREPARE_DONE: (to check on the adapter).
pub const HW_IF_NIC_READY: u32 = 0x0040_0000;
pub const HW_IF_PREPARE_DONE: u32 = 0x0200_0000;
pub const HW_IF_PREPARE: u32 = 0x0800_0000;
pub const HW_IF_HAP_WAKE: u32 = 0x0008_0000;

pub const RESET_SW: u32 = 0x0000_0080;

pub const GP_MAC_CLOCK_READY: u32 = 1 << 0;
pub const GP_INIT_DONE: u32 = 1 << 2;
pub const GP_RF_KILL_SW: u32 = 1 << 27;

pub const INT_ALIVE: u32 = 1 << 0;
pub const INT_SW_ERR: u32 = 1 << 25;
pub const INT_FH_TX: u32 = 1 << 27;
pub const INT_HW_ERR: u32 = 1 << 29;
pub const INT_FH_RX: u32 = 1 << 31;

/// Peripheral ("PRPH") registers are reached through an address / data pair; bits 24–25 = bytes - 1 (3 = a dword).
pub const HBUS_PRPH_WADDR: u32 = 0x444;
pub const HBUS_PRPH_RADDR: u32 = 0x448;
pub const HBUS_PRPH_WDAT: u32 = 0x44C;
pub const HBUS_PRPH_RDAT: u32 = 0x450;
const PRPH_DWORD: u32 = 3 << 24;
/// Write pointer of a TX queue: (queue << 16) | index (the gen2 form; to check on the adapter).
pub const HBUS_TARG_WRPTR: u32 = 0x460;

/// Starts the adapter's processors once the context info is in place (22000 family: value 1).
pub const UREG_CPU_INIT_RUN: u32 = 0xA0_5C44;
/// Write index of the free RX buffer list, queue 0 (a shadow register: written directly).
pub const RFH_Q0_FRBDCB_WIDX_TRG: u32 = 0x1C80;

/// The register access of one adapter.
pub trait Bus {
    fn read32(&mut self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);

    fn set_bits(&mut self, off: u32, bits: u32) {
        let v = self.read32(off);
        self.write32(off, v | bits);
    }

    /// A 64-bit register as two dwords, low first.
    fn write64(&mut self, off: u32, v: u64) {
        self.write32(off, v as u32);
        self.write32(off + 4, (v >> 32) as u32);
    }

    fn prph_write(&mut self, addr: u32, v: u32) {
        self.write32(HBUS_PRPH_WADDR, (addr & 0x000F_FFFF) | PRPH_DWORD);
        self.write32(HBUS_PRPH_WDAT, v);
    }

    fn prph_read(&mut self, addr: u32) -> u32 {
        self.write32(HBUS_PRPH_RADDR, (addr & 0x000F_FFFF) | PRPH_DWORD);
        self.read32(HBUS_PRPH_RDAT)
    }
}

/// Waits up to `ms` milliseconds for `cond` on a register, checking every 100 µs or so. Returns whether it held.
pub fn poll(bus: &mut dyn Bus, off: u32, cond: impl Fn(u32) -> bool, ms: u64) -> bool {
    let start = crate::time::uptime_ms();
    // Without a clock (never on our machines), a bound on the number of checks instead.
    let mut left = ms * 1000;
    loop {
        if cond(bus.read32(off)) {
            return true;
        }
        left = left.saturating_sub(1);
        let over = match (start, crate::time::uptime_ms()) {
            (Some(s), Some(now)) => now.saturating_sub(s) >= ms,
            _ => left == 0,
        };
        if over {
            return cond(bus.read32(off));
        }
        for _ in 0..1000 {
            core::hint::spin_loop();
        }
    }
}
