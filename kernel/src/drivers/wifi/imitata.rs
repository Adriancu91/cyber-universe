//! P6-TUF-91 steps 3–4, test builds only: a simulated adapter, written by us from the same reading of the
//! specification as the driver. It answers the registers the start uses, reads the context info and the firmware
//! copies from DMA memory and checks them against the firmware file it was given, then writes ALIVE on the RX ring.
//! It proves the driver's state machine, its DMA memory and its parsing; only the real adapter can prove the exact
//! order of the registers (see the README).

use super::dma::at_phys;
use super::comenzi::*;
use super::fw::Firmware;
use super::ieee80211::{Security, build_beacon};
use super::scanare::*;
use super::pornire::*;
use super::regs::*;
use alloc::{format, string::String, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Answers everything.
    Good,
    /// Never says NIC_READY (held by the chipset).
    NotReady,
    /// Starts but never sends ALIVE.
    Silent,
    /// Finds a firmware copy different from the file: ALIVE with status DEAD.
    BadCopy,
}

pub struct Imitata {
    mode: Mode,
    file: Vec<u8>,
    fw: Firmware,
    hw_if: u32,
    int: u32,
    int_mask: u32,
    gp: u32,
    ctxt_ba: u64,
    prph_addr: u32,
    /// Free buffers the driver gave (its write index) and the next one this adapter takes.
    free_widx: u32,
    free_next: usize,
    /// Used descriptors written.
    used: usize,
    /// Commands read from the command queue.
    cmd_read: usize,
    /// Whether the firmware finished its init (INIT_COMPLETE sent).
    init_done: bool,
    /// What happened, for the test.
    pub log: Vec<String>,
}

impl Imitata {
    pub fn new(mode: Mode, file: &[u8], fw: &Firmware) -> Imitata {
        Imitata {
            mode,
            file: file.to_vec(),
            fw: fw.clone(),
            hw_if: 0,
            int: 0,
            int_mask: 0,
            gp: GP_RF_KILL_SW,
            ctxt_ba: 0,
            prph_addr: 0,
            free_widx: 0,
            free_next: 0,
            used: 0,
            cmd_read: 0,
            init_done: false,
            log: Vec::new(),
        }
    }

    fn reset(&mut self) {
        self.hw_if = 0;
        self.int = 0;
        self.int_mask = 0;
        self.gp = GP_RF_KILL_SW;
        self.ctxt_ba = 0;
        self.free_widx = 0;
        self.free_next = 0;
        self.used = 0;
        self.cmd_read = 0;
        self.init_done = false;
        self.log.push(String::from("reset"));
    }

    /// Checks the context info and the firmware copies; returns what is wrong, if anything.
    fn check_ctxt(&self, c: &[u8]) -> Option<String> {
        let u16_at = |at: usize| u16::from_le_bytes([c[at], c[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes([c[at], c[at + 1], c[at + 2], c[at + 3]]);
        let u64_at = |at: usize| u64::from_le_bytes(c[at..at + 8].try_into().unwrap_or([0; 8]));
        if u16_at(CTXT_VERSION_SIZE) as usize != CTXT_SIZE / 4 {
            return Some(format!("marimea context info {}", u16_at(CTXT_VERSION_SIZE)));
        }
        let flags = u32_at(CTXT_FLAGS);
        if flags & FLAG_TFD_LONG == 0 || (flags >> FLAG_RB_SIZE_SHIFT) & 0xF != RB_SIZE_4K || (flags >> FLAG_RB_CB_SHIFT) & 0xF != 6 {
            return Some(format!("flagurile {:x}", flags));
        }
        if u64_at(CTXT_FREE_RBD) == 0 || u64_at(CTXT_USED_RBD) == 0 || u64_at(CTXT_STATUS_WR) == 0 || u64_at(CTXT_CMD_QUEUE) == 0 {
            return Some(String::from("o adresa de inel lipseste"));
        }
        for (at, list) in [(CTXT_LMAC_IMG, &self.fw.runtime.cpu1), (CTXT_UMAC_IMG, &self.fw.runtime.cpu2), (CTXT_VIRTUAL_IMG, &self.fw.runtime.paging)] {
            for (i, s) in list.iter().enumerate() {
                let phys = u64_at(at + 8 * i);
                let want = &self.file[s.offset..s.offset + s.len];
                let mut got = at_phys(phys, s.len).to_vec();
                if self.mode == Mode::BadCopy && i == 0 && at == CTXT_LMAC_IMG {
                    got[0] ^= 0xFF;
                }
                if phys == 0 || got != want {
                    return Some(format!("sectiunea {} de la {} difera", i, at));
                }
            }
            if u64_at(at + 8 * list.len()) != 0 {
                return Some(String::from("sectiuni in plus"));
            }
        }
        None
    }

    /// Writes a packet into the next free buffer, closes it on the used ring and raises FH_RX.
    pub fn rx(&mut self, cmd: u8, group: u8, sequence: u16, payload: &[u8]) {
        let c = at_phys(self.ctxt_ba, CTXT_SIZE);
        let u64_at = |at: usize| u64::from_le_bytes(c[at..at + 8].try_into().unwrap_or([0; 8]));
        let (free, used, status) = (u64_at(CTXT_FREE_RBD), u64_at(CTXT_USED_RBD), u64_at(CTXT_STATUS_WR));
        if (self.free_widx as usize + RX_COUNT - self.free_next % RX_COUNT) % RX_COUNT == 0 {
            self.log.push(String::from("niciun buffer RX liber"));
            return;
        }
        let f = at_phys(free + (self.free_next % RX_COUNT * FREE_RBD) as u64, FREE_RBD);
        let rbid = u16::from_le_bytes([f[0], f[1]]);
        let addr = u64::from_le_bytes(f[8..16].try_into().unwrap_or([0; 8]));
        self.free_next += 1;
        let buf = at_phys(addr, RB_SIZE);
        let len = 4 + payload.len();
        buf[0..4].copy_from_slice(&(len as u32).to_le_bytes());
        buf[4] = cmd;
        buf[5] = group;
        buf[6..8].copy_from_slice(&sequence.to_le_bytes());
        buf[8..8 + payload.len()].copy_from_slice(payload);
        let u = at_phys(used + (self.used % RX_COUNT * USED_RBD) as u64, USED_RBD);
        u[4..6].copy_from_slice(&rbid.to_le_bytes());
        self.used += 1;
        at_phys(status, 2).copy_from_slice(&((self.used % 4096) as u16).to_le_bytes());
        self.int |= INT_FH_RX;
    }

    fn boot(&mut self) {
        self.log.push(String::from("UREG_CPU_INIT_RUN"));
        if self.mode == Mode::Silent || self.ctxt_ba == 0 {
            return;
        }
        let ctxt = at_phys(self.ctxt_ba, CTXT_SIZE).to_vec();
        let status = match self.check_ctxt(&ctxt) {
            None => ALIVE_OK,
            Some(why) => {
                self.log.push(format!("context info gresit: {}", why));
                0xDEAD
            }
        };
        let mut alive = alloc::vec![0u8; 152];
        alive[0..2].copy_from_slice(&status.to_le_bytes());
        for lmac in 0..2 {
            let at = 4 + 48 * lmac;
            alive[at..at + 4].copy_from_slice(&self.fw.version.0.to_le_bytes());
            alive[at + 4..at + 8].copy_from_slice(&self.fw.version.2.to_le_bytes());
        }
        alive[100..104].copy_from_slice(&self.fw.version.0.to_le_bytes());
        alive[104..108].copy_from_slice(&1u32.to_le_bytes());
        self.rx(ALIVE_CMD, 0, 0x8000, &alive);
        self.int |= INT_ALIVE;
    }
}

/// The networks this adapter "hears": invented names, locally administered addresses.
const NETWORKS: [(&[u8], u8, Security, u8); 4] = [
    (b"proba-1", 1, Security::Wpa2Personal, 52),
    (b"proba-2", 6, Security::Wpa3Personal, 61),
    (b"", 11, Security::Open, 70),
    (b"proba-3", 36, Security::Wpa2Wpa3Personal, 58),
];

impl Imitata {
    /// Reads the commands the driver put on the queue up to `wptr` and answers them.
    fn commands(&mut self, wptr: u32) {
        let c = at_phys(self.ctxt_ba, CTXT_SIZE);
        let ring = u64::from_le_bytes(c[CTXT_CMD_QUEUE..CTXT_CMD_QUEUE + 8].try_into().unwrap_or([0; 8]));
        while self.cmd_read % CMD_COUNT != wptr as usize % CMD_COUNT {
            let tfd = at_phys(ring + ((self.cmd_read % CMD_COUNT) * TFD_SIZE) as u64, TFD_SIZE).to_vec();
            self.cmd_read += 1;
            let tbs = u16::from_le_bytes([tfd[0], tfd[1]]) & 0x1F;
            let len = u16::from_le_bytes([tfd[2], tfd[3]]) as usize;
            let addr = u64::from_le_bytes(tfd[4..12].try_into().unwrap_or([0; 8]));
            if tbs != 1 || len < WIDE_HEADER {
                self.log.push(format!("TFD gresit: {} TB, {} octeti", tbs, len));
                continue;
            }
            let cmd = at_phys(addr, len).to_vec();
            let (id, group, seq) = (cmd[0], cmd[1], u16::from_le_bytes([cmd[2], cmd[3]]));
            let plen = u16::from_le_bytes([cmd[4], cmd[5]]) as usize;
            let payload = &cmd[WIDE_HEADER..];
            if plen != payload.len() {
                self.log.push(format!("lungime gresita la comanda {:02x}", id));
                continue;
            }
            self.log.push(format!("comanda {:x}.{:02x} v{}", group, id, cmd[7]));
            self.rx(id, group, seq, &0u32.to_le_bytes());
            match (group, id) {
                (0xC, 0x00) => {
                    self.init_done = true;
                    self.rx(INIT_COMPLETE_NOTIF.1, 0, SEQ_UNSOLICITED, &[]);
                }
                (1, 0x0D) => self.scan(payload),
                _ => {}
            }
        }
    }

    /// Answers a scan request: the beacons of the invented networks on the requested channels, then "completed".
    fn scan(&mut self, req: &[u8]) {
        let flags = u16::from_le_bytes([req[SCAN_GENERAL], req[SCAN_GENERAL + 1]]);
        let mut status = SCAN_COMPLETED;
        if req.len() != SCAN_REQ_SIZE || flags & FLAG_FORCE_PASSIVE == 0 || !self.init_done {
            self.log.push(String::from("cerere de scanare refuzata (nu e pasiva, marime gresita sau fara init)"));
            status = 2;
        } else {
            let count = req[SCAN_CHANNELS + CH_COUNT] as usize;
            let channels: Vec<u8> = (0..count.min(CH_MAX)).map(|i| req[SCAN_CHANNELS + CH_CFG + i * CH_CFG_SIZE + 4]).collect();
            for (n, &(ssid, ch, sec, energy)) in NETWORKS.iter().enumerate() {
                if !channels.contains(&ch) {
                    continue;
                }
                let beacon = build_beacon([0x02, 0, 0, 0, 0, n as u8 + 1], ssid, ch, sec);
                // Each network heard twice, the second time weaker: the driver keeps one entry with the stronger signal.
                for extra in [0u8, 9] {
                    let mut d = alloc::vec![0u8; MPDU_DESC];
                    d[MPDU_LEN..MPDU_LEN + 2].copy_from_slice(&(beacon.len() as u16).to_le_bytes());
                    d[MPDU_ENERGY_A] = energy + extra;
                    d[MPDU_ENERGY_B] = energy + extra + 3;
                    d[MPDU_CHANNEL] = ch;
                    d.extend_from_slice(&beacon);
                    self.rx(RX_MPDU.1, 0, SEQ_UNSOLICITED, &d);
                }
            }
            // A frame cut short: ignored by the driver.
            let mut cut = alloc::vec![0u8; MPDU_DESC];
            cut[MPDU_LEN] = 200;
            cut.extend_from_slice(&[0x80, 0]);
            self.rx(RX_MPDU.1, 0, SEQ_UNSOLICITED, &cut);
        }
        let mut done = [0u8; 16];
        done[0..4].copy_from_slice(&req[0..4]);
        done[6] = status;
        self.rx(SCAN_COMPLETE_UMAC.1, 0, SEQ_UNSOLICITED, &done);
    }
}

impl Bus for Imitata {
    fn read32(&mut self, off: u32) -> u32 {
        match off {
            CSR_HW_IF_CONFIG => self.hw_if,
            CSR_INT => self.int,
            CSR_INT_MASK => self.int_mask,
            CSR_GP_CNTRL => self.gp,
            CSR_HW_REV => 0x0000_0354, // QuZ
            _ => 0,
        }
    }

    fn write32(&mut self, off: u32, v: u32) {
        match off {
            CSR_HW_IF_CONFIG => {
                self.hw_if = v;
                if self.mode == Mode::NotReady {
                    self.hw_if &= !HW_IF_NIC_READY;
                }
                // PREPARE is done at once.
                self.hw_if &= !HW_IF_PREPARE_DONE;
            }
            CSR_INT => self.int &= !v,
            CSR_INT_MASK => self.int_mask = v,
            CSR_GP_CNTRL => {
                self.gp = (v & !GP_MAC_CLOCK_READY) | GP_RF_KILL_SW;
                if v & GP_INIT_DONE != 0 {
                    self.gp |= GP_MAC_CLOCK_READY;
                }
            }
            CSR_RESET if v & RESET_SW != 0 => self.reset(),
            CSR_CTXT_INFO_BA => self.ctxt_ba = (self.ctxt_ba & !0xFFFF_FFFF) | v as u64,
            o if o == CSR_CTXT_INFO_BA + 4 => self.ctxt_ba = (self.ctxt_ba & 0xFFFF_FFFF) | (v as u64) << 32,
            RFH_Q0_FRBDCB_WIDX_TRG => self.free_widx = v,
            HBUS_TARG_WRPTR if self.ctxt_ba != 0 => self.commands(v & 0xFF),
            HBUS_PRPH_WADDR => self.prph_addr = v,
            HBUS_PRPH_WDAT => {
                if self.prph_addr == (UREG_CPU_INIT_RUN & 0x000F_FFFF) | 3 << 24 && v == 1 {
                    self.boot();
                }
            }
            _ => {}
        }
    }
}
