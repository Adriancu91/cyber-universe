//! NVMe SSDs: admin queue, one I/O queue pair, one command at a time with polling (writes only reach volumes marked
//! `cyber.rw`, see fat32). Written from the NVM Express Base Specification 1.4 (controller registers, queues, Identify,
//! Create I/O Queue, Read, Write, Flush §6.8).

use crate::block::{BlockDevice, BlockError, SECTOR};
use crate::mem::{frame, map::{PAGE_SIZE, phys_to_virt}, paging};

const REG_CAP: u64 = 0x00;
const REG_CC: u64 = 0x14;
const REG_CSTS: u64 = 0x1C;
const REG_AQA: u64 = 0x24;
const REG_ASQ: u64 = 0x28;
const REG_ACQ: u64 = 0x30;

const QUEUE_SIZE: u16 = 16;
const MAX_SECTORS: u64 = PAGE_SIZE / SECTOR as u64;
const SPIN_LIMIT: u32 = 20_000_000;

const ADMIN_CREATE_SQ: u8 = 0x01;
const ADMIN_CREATE_CQ: u8 = 0x05;
const ADMIN_IDENTIFY: u8 = 0x06;
/// P6-TUF-29: Get Log Page (§5.14); log 02h is SMART / Health Information (§5.14.1.2), read only.
const ADMIN_GET_LOG_PAGE: u8 = 0x02;
const IO_FLUSH: u8 = 0x00;
const IO_WRITE: u8 = 0x01;
/// P6-100: Flush commands that succeeded since start-up (the scenarios check that one was sent).
pub static FLUSHES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
const IO_READ: u8 = 0x02;

/// A submission queue and its completion queue.
struct Queue {
    id: u16,
    sq: u64, // physical
    cq: u64, // physical
    tail: u16,
    head: u16,
    phase: bool,
}

struct Controller {
    regs: u64,
    stride: u64,
    admin: Queue,
    io: Queue,
    buffer: u64,
    next_cid: u16,
}

pub struct NvmeDisk {
    ctrl: crate::sched::Mutex<Controller>,
    sectors: u64,
    model: alloc::string::String,
    /// Identify Controller byte 525 bit 0 (VWC): the SSD has a volatile write cache that Flush empties.
    cache: bool,
}

fn rd32(a: u64) -> u32 {
    // SAFETY: `a` is a register of the mapped (uncached) NVMe register block.
    unsafe { (a as *const u32).read_volatile() }
}
fn wr32(a: u64, v: u32) {
    // SAFETY: as in `rd32`.
    unsafe { (a as *mut u32).write_volatile(v) }
}
fn rd64(a: u64) -> u64 {
    rd32(a) as u64 | (rd32(a + 4) as u64) << 32
}
fn wr64(a: u64, v: u64) {
    wr32(a, v as u32);
    wr32(a + 4, (v >> 32) as u32);
}

fn zeroed_frame() -> Option<u64> {
    let f = frame::alloc_frame()?;
    frame::pin(f, 1, "nvme"); // the card writes here by DMA: never given to anyone else
    // SAFETY: fresh frame, reachable through the HHDM.
    unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize) };
    Some(f)
}

fn wait(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..SPIN_LIMIT {
        if done() {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

impl Queue {
    fn new(id: u16) -> Option<Queue> {
        Some(Queue { id, sq: zeroed_frame()?, cq: zeroed_frame()?, tail: 0, head: 0, phase: true })
    }
}

impl Controller {
    fn doorbell(&self, queue: u16, completion: bool) -> u64 {
        self.regs + 0x1000 + (2 * queue as u64 + completion as u64) * self.stride
    }

    /// Submits a 64-byte command on the admin queue (`io` = false) or the I/O queue and waits for it.
    /// `cdw` are command dwords 10..15. Returns the status field (0 = success).
    fn run(&mut self, io: bool, opcode: u8, nsid: u32, prp1: u64, cdw: [u32; 6]) -> Result<(), u16> {
        let cid = self.next_cid;
        self.next_cid = self.next_cid.wrapping_add(1);
        let mut cmd = [0u32; 16];
        cmd[0] = opcode as u32 | (cid as u32) << 16;
        cmd[1] = nsid;
        cmd[6] = prp1 as u32;
        cmd[7] = (prp1 >> 32) as u32;
        cmd[10..16].copy_from_slice(&cdw);
        let q = if io { &mut self.io } else { &mut self.admin };
        // SAFETY: the queue frames belong to this controller; slot `tail` is free (one command at a time).
        unsafe {
            let slot = (phys_to_virt(q.sq) as *mut u32).add(q.tail as usize * 16);
            for (i, w) in cmd.iter().enumerate() {
                slot.add(i).write_volatile(*w);
            }
        }
        q.tail = (q.tail + 1) % QUEUE_SIZE;
        let (id, tail) = (q.id, q.tail);
        wr32(self.doorbell(id, false), tail as u32);

        let q = if io { &mut self.io } else { &mut self.admin };
        // SAFETY: completion entries are 16 bytes; slot `head` is inside the completion-queue frame.
        let entry = unsafe { (phys_to_virt(q.cq) as *const u32).add(q.head as usize * 4) };
        let phase = q.phase;
        // SAFETY: as above.
        let ok = wait(|| unsafe { (entry.add(3).read_volatile() >> 16) & 1 == phase as u32 });
        if !ok {
            return Err(0xFFFF);
        }
        // SAFETY: as above.
        let status = unsafe { (entry.add(3).read_volatile() >> 17) as u16 };
        q.head = (q.head + 1) % QUEUE_SIZE;
        if q.head == 0 {
            q.phase = !q.phase;
        }
        let (id, head) = (q.id, q.head);
        wr32(self.doorbell(id, true), head as u32);
        if status == 0 { Ok(()) } else { Err(status) }
    }

    fn buffer(&self) -> &[u8] {
        // SAFETY: the buffer frame belongs to this controller; the last command finished writing it.
        unsafe { core::slice::from_raw_parts(phys_to_virt(self.buffer), PAGE_SIZE as usize) }
    }

    fn buffer_mut(&mut self) -> &mut [u8] {
        // SAFETY: as above; no command is running, so the controller does not read it now.
        unsafe { core::slice::from_raw_parts_mut(phys_to_virt(self.buffer), PAGE_SIZE as usize) }
    }
}

impl BlockDevice for NvmeDisk {
    fn sectors(&self) -> u64 {
        self.sectors
    }

    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        if buf.len() % SECTOR != 0 {
            return Err(BlockError::BadBuffer);
        }
        let total = (buf.len() / SECTOR) as u64;
        if lba.checked_add(total).is_none_or(|e| e > self.sectors) {
            return Err(BlockError::OutOfRange);
        }
        let mut c = self.ctrl.lock();
        let mut done = 0;
        while done < total {
            let n = (total - done).min(MAX_SECTORS);
            let start = lba + done;
            let buffer = c.buffer;
            if let Err(status) = c.run(true, IO_READ, 1, buffer, [start as u32, (start >> 32) as u32, (n - 1) as u32, 0, 0, 0]) {
                crate::warn!("nvme: citirea la LBA {} a esuat (stare {:#x})", start, status);
                return Err(BlockError::OutOfRange);
            }
            let bytes = n as usize * SECTOR;
            buf[done as usize * SECTOR..done as usize * SECTOR + bytes].copy_from_slice(&c.buffer()[..bytes]);
            done += n;
        }
        Ok(())
    }

    fn write(&self, lba: u64, buf: &[u8]) -> Result<(), BlockError> {
        if crate::acasa::guest() {
            return Err(BlockError::ReadOnly); // P6-TUF-81: the guest mode writes nowhere
        }
        if buf.len() % SECTOR != 0 {
            return Err(BlockError::BadBuffer);
        }
        let total = (buf.len() / SECTOR) as u64;
        if lba.checked_add(total).is_none_or(|e| e > self.sectors) {
            return Err(BlockError::OutOfRange);
        }
        let mut c = self.ctrl.lock();
        let mut done = 0;
        while done < total {
            let n = (total - done).min(MAX_SECTORS);
            let start = lba + done;
            let bytes = n as usize * SECTOR;
            c.buffer_mut()[..bytes].copy_from_slice(&buf[done as usize * SECTOR..done as usize * SECTOR + bytes]);
            let buffer = c.buffer;
            if let Err(status) = c.run(true, IO_WRITE, 1, buffer, [start as u32, (start >> 32) as u32, (n - 1) as u32, 0, 0, 0]) {
                crate::warn!("nvme: scrierea la LBA {} a esuat (stare {:#x})", start, status);
                return Err(BlockError::OutOfRange);
            }
            done += n;
        }
        Ok(())
    }

    /// P6-100: Flush (namespace 1), so what was written is on the medium, not only in the SSD's memory.
    fn flush(&self) -> Result<(), BlockError> {
        if !self.cache {
            return Ok(()); // no volatile write cache: every write is already on the medium
        }
        if let Err(status) = self.ctrl.lock().run(true, IO_FLUSH, 1, 0, [0; 6]) {
            crate::warn!("nvme: golirea memoriei discului (Flush) a esuat (stare {:#x})", status);
            return Err(BlockError::OutOfRange);
        }
        FLUSHES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn model(&self) -> alloc::string::String {
        self.model.clone()
    }

    /// P6-TUF-29: the SMART / Health Information log (Get Log Page 02h, for the whole controller), read only.
    fn health(&self) -> Result<crate::block::Health, alloc::string::String> {
        let mut c = self.ctrl.lock();
        let buffer = c.buffer;
        // CDW10: log 02h, 128 dwords (512 bytes) -> NUMDL = 127.
        if let Err(status) = c.run(false, ADMIN_GET_LOG_PAGE, 0xFFFF_FFFF, buffer, [0x02 | 127 << 16, 0, 0, 0, 0, 0]) {
            return Err(alloc::format!("discul NVMe nu a dat jurnalul de sanatate (stare {:#x})", status));
        }
        Ok(health_from_log(&c.buffer()[..512]))
    }
}

/// P6-TUF-29: reads the SMART / Health Information log (NVMe Base 1.4, figure 194) into rows and a verdict.
fn health_from_log(b: &[u8]) -> crate::block::Health {
    use alloc::{format, string::String, vec::Vec};
    let u64_at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let warning = b[0];
    let kelvin = u16::from_le_bytes([b[1], b[2]]) as i32;
    let (spare, spare_min, used) = (b[3], b[4], b[5]);
    let (read, written) = (u64_at(32), u64_at(48)); // in units of 1000 sectors of 512 bytes
    let (cycles, hours, unsafe_off, media, errors) = (u64_at(112), u64_at(128), u64_at(144), u64_at(160), u64_at(176));
    let mut bad: Vec<&str> = Vec::new();
    let mut watch: Vec<String> = Vec::new();
    if warning & 1 << 2 != 0 {
        bad.push("discul spune ca fiabilitatea lui a scazut");
    }
    if warning & 1 << 3 != 0 {
        bad.push("discul a trecut singur in doar citire");
    }
    if warning & 1 != 0 {
        bad.push("rezerva de celule e sub prag");
    }
    if warning & 1 << 1 != 0 {
        watch.push(String::from("temperatura e peste prag"));
    }
    if used >= 100 {
        bad.push("uzura a ajuns la 100%");
    } else if used >= 90 {
        watch.push(format!("uzura {}%", used));
    }
    if media > 0 {
        watch.push(format!("{} erori de date", media));
    }
    let (verdict, why) = if !bad.is_empty() {
        ("rau", bad.join("; "))
    } else if !watch.is_empty() {
        ("atentie", watch.join("; "))
    } else {
        ("bun", String::new())
    };
    let bytes = |units: u64| {
        let b = units.saturating_mul(512_000);
        if b >= 10 << 30 { format!("{} GiB", b >> 30) } else { format!("{} MiB", b >> 20) }
    };
    let rows = alloc::vec![
        (String::from("Temperatura"), if kelvin > 0 { format!("{} C", kelvin - 273) } else { String::from("necunoscuta") }),
        (String::from("Uzura"), format!("{}% (100% = durata de viata promisa)", used)),
        (String::from("Rezerva de celule"), format!("{}% (prag {}%)", spare, spare_min)),
        (String::from("Ore de functionare"), format!("{}", hours)),
        (String::from("Porniri"), format!("{}", cycles)),
        (String::from("Opriri fara avertizare"), format!("{}", unsafe_off)),
        (String::from("Erori de date"), format!("{}", media)),
        (String::from("Erori in jurnal"), format!("{}", errors)),
        (String::from("Citit in total"), bytes(read)),
        (String::from("Scris in total"), bytes(written)),
        (String::from("Avertizari ale discului"), format!("{:#04x}", warning)),
    ];
    crate::block::Health { verdict, why, rows }
}

/// Finds the first NVMe controller, starts it and returns namespace 1 as a disk.
pub fn init() -> Option<NvmeDisk> {
    let dev = crate::pci::find(0x01, 0x08, 0x02)?;
    dev.enable();
    let regs = paging::map_mmio(dev.bar(0)?, 0x2000).ok()?;
    let cap = rd64(regs + REG_CAP);
    let stride = 4u64 << ((cap >> 32) & 0xF);
    if (cap >> 48) & 0xF != 0 {
        crate::warn!("nvme: controlerul nu accepta pagini de 4 KiB");
        return None;
    }
    // Reset, give it the admin queues, start it.
    wr32(regs + REG_CC, rd32(regs + REG_CC) & !1);
    if !wait(|| rd32(regs + REG_CSTS) & 1 == 0) {
        crate::warn!("nvme: controlerul nu se opreste");
        return None;
    }
    let mut ctrl = Controller { regs, stride, admin: Queue::new(0)?, io: Queue::new(1)?, buffer: zeroed_frame()?, next_cid: 0 };
    let size = (QUEUE_SIZE - 1) as u32;
    wr32(regs + REG_AQA, size << 16 | size);
    wr64(regs + REG_ASQ, ctrl.admin.sq);
    wr64(regs + REG_ACQ, ctrl.admin.cq);
    wr32(regs + REG_CC, 1 | (6 << 16) | (4 << 20)); // enable; SQ entries 64 B, CQ entries 16 B; 4 KiB pages
    if !wait(|| rd32(regs + REG_CSTS) & 0b11 == 1) {
        crate::warn!("nvme: controlerul nu porneste (CSTS={:#x})", rd32(regs + REG_CSTS));
        return None;
    }
    let buffer = ctrl.buffer;
    ctrl.run(false, ADMIN_IDENTIFY, 0, buffer, [1, 0, 0, 0, 0, 0]).ok()?; // controller
    let model = alloc::string::String::from(core::str::from_utf8(&ctrl.buffer()[24..64]).unwrap_or("?").trim());
    let cache = ctrl.buffer()[525] & 1 != 0;
    ctrl.run(false, ADMIN_IDENTIFY, 1, buffer, [0, 0, 0, 0, 0, 0]).ok()?; // namespace 1
    let ns = ctrl.buffer();
    let sectors = u64::from_le_bytes(ns[0..8].try_into().unwrap());
    let format = (ns[26] & 0xF) as usize;
    let lbads = ns[128 + format * 4 + 2];
    if lbads != 9 {
        crate::warn!("nvme: sectoare de {} octeti, doar 512 sunt suportate", 1u64 << lbads);
        return None;
    }
    let (cq, sq) = (ctrl.io.cq, ctrl.io.sq);
    ctrl.run(false, ADMIN_CREATE_CQ, 0, cq, [size << 16 | 1, 1, 0, 0, 0, 0]).ok()?;
    ctrl.run(false, ADMIN_CREATE_SQ, 0, sq, [size << 16 | 1, 1 << 16 | 1, 0, 0, 0, 0]).ok()?;
    crate::info!("nvme: disc {} ({} MiB)", model, sectors / 2048);
    let controllers = crate::pci::find_all(0x01, 0x08, 0x02).len();
    if controllers > 1 {
        crate::block::note(alloc::format!("nvme: {} controlere, folosit doar primul", controllers));
    }
    crate::block::note(alloc::format!(
        "nvme: disc {} ({} MiB, {} sectoare; memorie de scriere {})",
        model,
        sectors / 2048,
        sectors,
        if cache { "da, golita cu Flush" } else { "nu" }
    ));
    Some(NvmeDisk { ctrl: crate::sched::Mutex::new(ctrl), sectors, model, cache })
}
