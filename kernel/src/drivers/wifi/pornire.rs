//! P6-TUF-91 step 3 (W1): starting the adapter's firmware ("ALIVE") on the 22000 family (AX201 = Qu / QuZ), the way
//! the gen2 transport does it:
//! 1. the adapter says it is ready (`NIC_READY`; else `PREPARE` and a second try — the chipset or ME may hold it);
//! 2. power and clocks (`INIT_DONE`, wait for `MAC_CLOCK_READY`);
//! 3. DMA memory: the RX rings (free buffers, used buffers, status) with 4 KiB buffers, the command ring (long TFDs);
//! 4. the "context info" (1792 bytes): versions, ring addresses, and the firmware sections copied into DMA memory
//!    (first CPU = LMAC, second CPU = UMAC, paging);
//! 5. its address in `CSR_CTXT_INFO_BA`, then `UREG_CPU_INIT_RUN` = 1 through the PRPH registers;
//! 6. wait for the ALIVE notification on the RX ring (at most a second), read its status and versions.
//!
//! `stop` resets the adapter (`SW_RESET`) and masks its interrupts; the DMA memory stays pinned (see `dma`).
//! Nothing here makes the radio transmit. Layouts: see `regs` (sources) and the module README.

// Used by `wifi porneste` on the real adapter (step 5); until then by the simulated adapter of the test builds.
#![allow(dead_code)]

use super::dma::{Arena, Piece};
use super::fw::{Firmware, Image};
use super::regs::*;
use alloc::{format, string::String, vec::Vec};

/// RX: 64 descriptors (the size is a power of two the context info gives as its exponent), 4 KiB buffers.
pub const RX_COUNT: usize = 64;
const RX_LOG2: u32 = 6;
/// Buffers given to the adapter at start: the ring minus 8 (the write index moves in steps of 8).
pub const RX_GIVEN: usize = RX_COUNT - 8;
pub const RB_SIZE: usize = 4096;
/// Free descriptor: rbid (2), reserved (6), buffer address (8).
pub const FREE_RBD: usize = 16;
/// Used descriptor (22000 family): reserved (4), rbid (2), flags (1), reserved (25).
pub const USED_RBD: usize = 32;
/// RX status: closed_rb_num (2; 12 bits), closed_fr_num (2), finished_rb_num (2), finished_fr_num (2), spare (4).
pub const RB_STATUS: usize = 12;

/// Command queue: 32 long TFDs of 256 bytes (num_tbs (2), 25 x {len (2), address (8)}, pad (4)).
pub const CMD_COUNT: usize = 32;
pub const TFD_SIZE: usize = 256;
/// Each command's own buffer (header + payload).
pub const CMD_BUF: usize = 4096;

/// The context info and the fields used (fw/api/ctxt-info.h).
pub const CTXT_SIZE: usize = 1792;
pub const CTXT_VERSION_MAC_ID: usize = 0;
pub const CTXT_VERSION_SIZE: usize = 4;
pub const CTXT_FLAGS: usize = 8;
pub const CTXT_FREE_RBD: usize = 24;
pub const CTXT_USED_RBD: usize = 32;
pub const CTXT_STATUS_WR: usize = 40;
pub const CTXT_CMD_QUEUE: usize = 48;
pub const CTXT_CMD_QUEUE_SIZE: usize = 56;
pub const CTXT_UMAC_IMG: usize = 192;
pub const CTXT_LMAC_IMG: usize = 704;
pub const CTXT_VIRTUAL_IMG: usize = 1216;
pub const DRAM_ENTRIES: usize = 64;
pub const FLAG_RB_CB_SHIFT: u32 = 4;
pub const FLAG_TFD_LONG: u32 = 0x0100;
pub const FLAG_RB_SIZE_SHIFT: u32 = 9;
pub const RB_SIZE_4K: u32 = 0x4;

/// RX packet: len_n_flags (4; bits 0–13 = length of header + payload), then the command header (cmd, group, sequence).
pub const PKT_LEN_MASK: u32 = 0x3FFF;
/// Packets inside one RX buffer start on 64-byte boundaries.
const PKT_ALIGN: usize = 64;
/// ALIVE: legacy group 0, command 1; status 0xCAFE = good.
pub const ALIVE_CMD: u8 = 0x01;
pub const ALIVE_OK: u16 = 0xCAFE;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NotReady,
    NoClock,
    NoDma,
    TooManySections(&'static str),
    NoAlive(u64),
    AdapterError(u32),
    BadAlive(u16),
}

impl Error {
    pub fn text(&self) -> String {
        match self {
            Error::NotReady => String::from("placa nu e gata (NIC_READY nu vine nici dupa PREPARE; poate o tine chipsetul / ME)"),
            Error::NoClock => String::from("ceasul MAC nu porneste (MAC_CLOCK_READY lipseste dupa 25 ms)"),
            Error::NoDma => String::from("nu am memorie DMA continua sub 4 GiB"),
            Error::TooManySections(which) => format!("prea multe sectiuni {} pentru context info (cel mult 64)", which),
            Error::NoAlive(ms) => format!("fara ALIVE in {} ms", ms),
            Error::AdapterError(int) => format!("placa a semnalat o eroare (CSR_INT {:08x})", int),
            Error::BadAlive(s) => format!("ALIVE cu starea {:04X} (bun = CAFE)", s),
        }
    }
}

/// One packet the adapter wrote on the RX ring.
#[derive(Clone, Debug)]
pub struct Packet {
    pub cmd: u8,
    pub group: u8,
    pub sequence: u16,
    pub data: Vec<u8>,
}

/// What ALIVE says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alive {
    pub status: u16,
    pub lmac: (u32, u32),
    pub umac: (u32, u32),
}

/// A started adapter: its rings (for the commands of step 4).
pub struct Adapter {
    pub arena: Arena,
    pub ctxt: Piece,
    pub free_ring: Piece,
    pub used_ring: Piece,
    pub status: Piece,
    pub rx_bufs: Vec<Piece>,
    pub cmd_ring: Piece,
    pub cmd_bufs: Vec<Piece>,
    /// Used descriptors already read.
    rx_read: usize,
    /// Next free descriptor to hand back.
    rx_free_write: usize,
    pub cmd_write: usize,
}

/// DMA bytes a start needs for this firmware image.
fn dma_bytes(file_sections: &Image) -> usize {
    let page = |n: usize| n.max(1).next_multiple_of(4096);
    let sections: usize = file_sections.cpu1.iter().chain(&file_sections.cpu2).chain(&file_sections.paging).map(|s| page(s.len)).sum();
    page(CTXT_SIZE)
        + page(RX_COUNT * FREE_RBD)
        + page(RX_COUNT * USED_RBD)
        + page(RB_STATUS)
        + RX_COUNT * page(RB_SIZE)
        + page(CMD_COUNT * TFD_SIZE)
        + CMD_COUNT * page(CMD_BUF)
        + sections
}

/// Step 1: the adapter ready for the driver.
fn prepare(bus: &mut dyn Bus) -> Result<(), Error> {
    let ready = |bus: &mut dyn Bus| {
        bus.set_bits(CSR_HW_IF_CONFIG, HW_IF_NIC_READY);
        poll(bus, CSR_HW_IF_CONFIG, |v| v & HW_IF_NIC_READY != 0, 20)
    };
    if ready(bus) {
        return Ok(());
    }
    bus.set_bits(CSR_HW_IF_CONFIG, HW_IF_PREPARE);
    poll(bus, CSR_HW_IF_CONFIG, |v| v & HW_IF_PREPARE_DONE == 0, 150);
    if ready(bus) { Ok(()) } else { Err(Error::NotReady) }
}

/// Copies the sections of one CPU into DMA memory and writes their addresses into a context info array.
fn place(arena: &mut Arena, ctxt: &Piece, at: usize, list: &[super::fw::Section], file: &[u8], which: &'static str) -> Result<(), Error> {
    if list.len() > DRAM_ENTRIES {
        return Err(Error::TooManySections(which));
    }
    for (i, s) in list.iter().enumerate() {
        let p = arena.piece(s.len).ok_or(Error::NoDma)?;
        p.bytes().copy_from_slice(&file[s.offset..s.offset + s.len]);
        ctxt.write64(at + 8 * i, p.phys);
    }
    Ok(())
}

/// Steps 1–6. `log` gets one line per step. `alive_ms` = how long to wait for ALIVE.
pub fn start(bus: &mut dyn Bus, file: &[u8], fw: &Firmware, alive_ms: u64, log: &mut Vec<String>) -> Result<(Adapter, Alive), Error> {
    prepare(bus)?;
    log.push(String::from("placa gata (NIC_READY)"));
    // Polling, no interrupts: everything acknowledged and masked until the kick.
    bus.write32(CSR_INT_MASK, 0);
    bus.write32(CSR_INT, 0xFFFF_FFFF);
    let gp = bus.read32(CSR_GP_CNTRL);
    log.push(String::from(if gp & GP_RF_KILL_SW != 0 { "radioul nu e oprit din buton (RF-kill)" } else { "radioul e oprit din buton (RF-kill); pornirea merge, scanarea nu" }));
    bus.set_bits(CSR_HW_IF_CONFIG, HW_IF_HAP_WAKE);
    bus.set_bits(CSR_GP_CNTRL, GP_INIT_DONE);
    if !poll(bus, CSR_GP_CNTRL, |v| v & GP_MAC_CLOCK_READY != 0, 25) {
        return Err(Error::NoClock);
    }
    log.push(String::from("ceasul MAC gata"));

    let mut arena = Arena::take(dma_bytes(&fw.runtime)).ok_or(Error::NoDma)?;
    let ctxt = arena.piece(CTXT_SIZE).ok_or(Error::NoDma)?;
    let free_ring = arena.piece(RX_COUNT * FREE_RBD).ok_or(Error::NoDma)?;
    let used_ring = arena.piece(RX_COUNT * USED_RBD).ok_or(Error::NoDma)?;
    let status = arena.piece(RB_STATUS).ok_or(Error::NoDma)?;
    let mut rx_bufs = Vec::new();
    for _ in 0..RX_COUNT {
        rx_bufs.push(arena.piece(RB_SIZE).ok_or(Error::NoDma)?);
    }
    let cmd_ring = arena.piece(CMD_COUNT * TFD_SIZE).ok_or(Error::NoDma)?;
    let mut cmd_bufs = Vec::new();
    for _ in 0..CMD_COUNT {
        cmd_bufs.push(arena.piece(CMD_BUF).ok_or(Error::NoDma)?);
    }
    for (i, b) in rx_bufs.iter().enumerate().take(RX_GIVEN) {
        free_ring.bytes()[i * FREE_RBD..i * FREE_RBD + 2].copy_from_slice(&(i as u16).to_le_bytes());
        free_ring.write64(i * FREE_RBD + 8, b.phys);
    }

    // The context info.
    let hw_rev = bus.read32(CSR_HW_REV);
    ctxt.bytes()[CTXT_VERSION_MAC_ID..CTXT_VERSION_MAC_ID + 2].copy_from_slice(&(hw_rev as u16).to_le_bytes());
    ctxt.bytes()[CTXT_VERSION_SIZE..CTXT_VERSION_SIZE + 2].copy_from_slice(&((CTXT_SIZE / 4) as u16).to_le_bytes());
    let flags = FLAG_TFD_LONG | (RX_LOG2 << FLAG_RB_CB_SHIFT) | (RB_SIZE_4K << FLAG_RB_SIZE_SHIFT);
    ctxt.write32(CTXT_FLAGS, flags);
    ctxt.write64(CTXT_FREE_RBD, free_ring.phys);
    ctxt.write64(CTXT_USED_RBD, used_ring.phys);
    ctxt.write64(CTXT_STATUS_WR, status.phys);
    ctxt.write64(CTXT_CMD_QUEUE, cmd_ring.phys);
    ctxt.bytes()[CTXT_CMD_QUEUE_SIZE] = (CMD_COUNT.trailing_zeros() - 3) as u8;
    place(&mut arena, &ctxt, CTXT_LMAC_IMG, &fw.runtime.cpu1, file, "LMAC")?;
    place(&mut arena, &ctxt, CTXT_UMAC_IMG, &fw.runtime.cpu2, file, "UMAC")?;
    place(&mut arena, &ctxt, CTXT_VIRTUAL_IMG, &fw.runtime.paging, file, "de paginare")?;
    log.push(format!(
        "context info gata: {} sectiuni copiate ({} KiB), {} buffere RX de 4 KiB, {} locuri de comenzi; {} KiB DMA",
        fw.runtime.count(),
        fw.runtime.bytes() / 1024,
        RX_GIVEN,
        CMD_COUNT,
        arena.used() / 1024
    ));

    // The kick.
    bus.write32(RFH_Q0_FRBDCB_WIDX_TRG, RX_GIVEN as u32);
    bus.write32(CSR_INT_MASK, INT_ALIVE | INT_FH_RX);
    bus.write64(CSR_CTXT_INFO_BA, ctxt.phys);
    bus.prph_write(UREG_CPU_INIT_RUN, 1);
    log.push(String::from("firmware pornit (UREG_CPU_INIT_RUN), astept ALIVE"));

    let mut adapter = Adapter { arena, ctxt, free_ring, used_ring, status, rx_bufs, cmd_ring, cmd_bufs, rx_read: 0, rx_free_write: RX_GIVEN, cmd_write: 0 };
    let errors = INT_SW_ERR | INT_HW_ERR;
    if !poll(bus, CSR_INT, |v| v & (INT_ALIVE | INT_FH_RX | errors) != 0, alive_ms) {
        return Err(Error::NoAlive(alive_ms));
    }
    let int = bus.read32(CSR_INT);
    bus.write32(CSR_INT, int);
    if int & errors != 0 {
        return Err(Error::AdapterError(int));
    }
    let alive = adapter
        .packets(bus)
        .into_iter()
        .find(|p| p.group == 0 && p.cmd == ALIVE_CMD)
        .map(|p| read_alive(&p.data))
        .ok_or(Error::NoAlive(alive_ms))?;
    if alive.status != ALIVE_OK {
        return Err(Error::BadAlive(alive.status));
    }
    log.push(format!("ALIVE: stare CAFE (buna), LMAC {}.{}, UMAC {}.{}", alive.lmac.0, alive.lmac.1, alive.umac.0, alive.umac.1));
    Ok((adapter, alive))
}

/// The ALIVE notification (version 3: one LMAC block; versions 4+: two LMAC blocks of 48 bytes, then UMAC).
pub fn read_alive(d: &[u8]) -> Alive {
    let w = |at: usize| d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let status = d.get(0..2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let umac_at = if d.len() >= 116 { 4 + 2 * 48 } else { 4 + 48 };
    Alive { status, lmac: (w(4), w(8)), umac: (w(umac_at), w(umac_at + 4)) }
}

impl Adapter {
    /// The packets the adapter closed since the last call; their buffers go back to the free ring.
    pub fn packets(&mut self, bus: &mut dyn Bus) -> Vec<Packet> {
        let closed = (self.status.read16(0) & 0x0FFF) as usize;
        let mut out = Vec::new();
        while self.rx_read % 4096 != closed {
            let i = self.rx_read % RX_COUNT;
            let rbid = self.used_ring.read16(i * USED_RBD + 4) as usize;
            if let Some(buf) = self.rx_bufs.get(rbid) {
                let mut at = 0;
                while at + 8 <= RB_SIZE {
                    let len = (buf.read32(at) & PKT_LEN_MASK) as usize;
                    if len < 4 || len == PKT_LEN_MASK as usize || at + 4 + len > RB_SIZE {
                        break;
                    }
                    let b = buf.bytes();
                    out.push(Packet {
                        cmd: b[at + 4],
                        group: b[at + 5],
                        sequence: u16::from_le_bytes([b[at + 6], b[at + 7]]),
                        data: b[at + 8..at + 4 + len].to_vec(),
                    });
                    at = (at + 4 + len).next_multiple_of(PKT_ALIGN);
                }
                // The buffer goes back to the adapter, cleared.
                buf.bytes().fill(0);
                let w = self.rx_free_write % RX_COUNT;
                self.free_ring.bytes()[w * FREE_RBD..w * FREE_RBD + 2].copy_from_slice(&(rbid as u16).to_le_bytes());
                self.free_ring.write64(w * FREE_RBD + 8, buf.phys);
                self.rx_free_write += 1;
                if self.rx_free_write % 8 == 0 {
                    bus.write32(RFH_Q0_FRBDCB_WIDX_TRG, (self.rx_free_write % RX_COUNT) as u32);
                }
            }
            self.rx_read += 1;
        }
        out
    }
}

/// Stops the adapter: interrupts masked, software reset, clocks released. The DMA memory stays pinned.
pub fn stop(bus: &mut dyn Bus) {
    bus.write32(CSR_INT_MASK, 0);
    bus.write32(CSR_INT, 0xFFFF_FFFF);
    bus.write32(CSR_RESET, RESET_SW);
    for _ in 0..10_000 {
        core::hint::spin_loop();
    }
    let gp = bus.read32(CSR_GP_CNTRL);
    bus.write32(CSR_GP_CNTRL, gp & !GP_INIT_DONE);
}
