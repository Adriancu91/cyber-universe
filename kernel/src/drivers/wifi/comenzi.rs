//! P6-TUF-91 step 4: commands to the firmware and their answers.
//!
//! A command is one buffer — the "wide" header (cmd, group, sequence, length, reserved, version) then the payload — that a
//! long TFD on the command queue (queue 0) points to; the write pointer (`HBUS_TARG_WRPTR` = (queue << 16) | index) tells
//! the adapter. Legacy commands (group 0) are sent in the "long" group 1, as the firmware expects every command with
//! the wide header. The answer comes on the RX ring with the same sequence number; packets with bit 15 of the sequence
//! set are notifications the firmware sends by itself, kept for whoever waits for them.
//!
//! Sources: iwlwifi `fw/api/cmdhdr.h`, `pcie/internal.h` (TFD), `iwl-csr.h` (write pointer), read as a specification.

// Used by `wifi scaneaza` on the real adapter (step 5); until then by the simulated adapter of the test builds.
#![allow(dead_code)]

use super::pornire::{Adapter, CMD_BUF, CMD_COUNT, Packet, TFD_SIZE};
use super::regs::*;
use alloc::{format, string::String, vec::Vec};

/// Command ids (group, id) of iwlwifi `fw/api/commands.h`, `nvm-reg.h`.
pub const INIT_EXTENDED_CFG: (u8, u8) = (0x2, 0x03);
pub const NVM_ACCESS_COMPLETE: (u8, u8) = (0xC, 0x00);
pub const INIT_COMPLETE_NOTIF: (u8, u8) = (0x0, 0x04);
pub const TX_ANT_CONFIGURATION: (u8, u8) = (0x0, 0x98);
pub const SCAN_CFG: (u8, u8) = (0x0, 0x0C);
pub const SCAN_REQ_UMAC: (u8, u8) = (0x0, 0x0D);
pub const SCAN_ABORT_UMAC: (u8, u8) = (0x0, 0x0E);
pub const SCAN_COMPLETE_UMAC: (u8, u8) = (0x0, 0x0F);
pub const SCAN_ITERATION_COMPLETE_UMAC: (u8, u8) = (0x0, 0xB5);
pub const RX_MPDU: (u8, u8) = (0x0, 0xC1);

/// Sequence bit of the packets the firmware sends by itself.
pub const SEQ_UNSOLICITED: u16 = 0x8000;
/// The wide header: cmd (1), group (1), sequence (2), length (2), reserved (1), version (1).
pub const WIDE_HEADER: usize = 8;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TooBig(usize),
    NoAnswer(&'static str),
    Missing(&'static str),
}

impl Error {
    pub fn text(&self) -> String {
        match self {
            Error::TooBig(n) => format!("comanda de {} octeti nu incape", n),
            Error::NoAnswer(what) => format!("niciun raspuns la {}", what),
            Error::Missing(what) => format!("{} nu a venit", what),
        }
    }
}

/// The command queue and the packets that arrived but nobody asked for yet.
pub struct Commands {
    pub pending: Vec<Packet>,
}

/// Same command id, legacy commands counted in group 0 or 1.
pub fn is(p: &Packet, id: (u8, u8)) -> bool {
    p.cmd == id.1 && (p.group == id.0 || (id.0 <= 1 && p.group <= 1))
}

impl Commands {
    pub fn new() -> Commands {
        Commands { pending: Vec::new() }
    }

    /// Reads the RX ring once into `pending` (acknowledging FH_RX).
    pub fn collect(&mut self, bus: &mut dyn Bus, a: &mut Adapter) {
        let int = bus.read32(CSR_INT);
        if int & INT_FH_RX != 0 {
            bus.write32(CSR_INT, INT_FH_RX);
        }
        self.pending.extend(a.packets(bus));
    }

    /// Puts a command on the queue; returns its sequence number.
    pub fn send(&mut self, bus: &mut dyn Bus, a: &mut Adapter, id: (u8, u8), version: u8, payload: &[u8]) -> Result<u16, Error> {
        let len = WIDE_HEADER + payload.len();
        if len > CMD_BUF {
            return Err(Error::TooBig(len));
        }
        let index = a.cmd_write % CMD_COUNT;
        let sequence = index as u16; // queue 0: bits 8–12 stay 0
        let group = if id.0 == 0 { 1 } else { id.0 };
        let buf = a.cmd_bufs[index];
        let b = buf.bytes();
        b[0] = id.1;
        b[1] = group;
        b[2..4].copy_from_slice(&sequence.to_le_bytes());
        b[4..6].copy_from_slice(&(payload.len() as u16).to_le_bytes());
        b[6] = 0;
        b[7] = version;
        b[WIDE_HEADER..len].copy_from_slice(payload);
        // The TFD: one buffer (TB 0) with the whole command.
        let tfd = index * TFD_SIZE;
        let ring = a.cmd_ring.bytes();
        ring[tfd..tfd + TFD_SIZE].fill(0);
        ring[tfd..tfd + 2].copy_from_slice(&1u16.to_le_bytes());
        ring[tfd + 2..tfd + 4].copy_from_slice(&(len as u16).to_le_bytes());
        ring[tfd + 4..tfd + 12].copy_from_slice(&buf.phys.to_le_bytes());
        a.cmd_write += 1;
        bus.write32(HBUS_TARG_WRPTR, (a.cmd_write % CMD_COUNT) as u32);
        Ok(sequence)
    }

    /// Waits up to `ms` for a packet that `want` accepts; it is taken out of `pending`.
    pub fn wait(&mut self, bus: &mut dyn Bus, a: &mut Adapter, ms: u64, want: impl Fn(&Packet) -> bool) -> Option<Packet> {
        let start = crate::time::uptime_ms();
        let mut rounds = 0u64;
        loop {
            self.collect(bus, a);
            if let Some(i) = self.pending.iter().position(&want) {
                return Some(self.pending.remove(i));
            }
            rounds += 1;
            let over = match (start, crate::time::uptime_ms()) {
                (Some(s), Some(now)) => now.saturating_sub(s) >= ms,
                _ => rounds > ms * 100,
            };
            if over {
                return None;
            }
            for _ in 0..2000 {
                core::hint::spin_loop();
            }
        }
    }

    /// Sends a command and waits for its answer (same sequence, not a notification).
    pub fn call(&mut self, bus: &mut dyn Bus, a: &mut Adapter, id: (u8, u8), version: u8, payload: &[u8], what: &'static str) -> Result<Packet, Error> {
        let seq = self.send(bus, a, id, version, payload)?;
        self.wait(bus, a, 500, |p| p.sequence == seq && p.sequence & SEQ_UNSOLICITED == 0).ok_or(Error::NoAnswer(what))
    }
}

impl Default for Commands {
    fn default() -> Self {
        Self::new()
    }
}
