//! AHCI (SATA) disks, one command at a time with polling (writes only reach volumes marked `cyber.rw`, see fat32).
//! Written from the Serial ATA AHCI 1.3.1 specification (HBA and port registers, command list,
//! command table, PRDT) and the ATA command set (ATA8-ACS: IDENTIFY DEVICE, READ/WRITE DMA EXT, FLUSH CACHE EXT).

use crate::block::{BlockDevice, BlockError, SECTOR};
use crate::mem::{frame, map::{PAGE_SIZE, phys_to_virt}, paging};

// HBA registers
const CAP: u64 = 0x00;
const GHC: u64 = 0x04;
const PI: u64 = 0x0C;
const CAP2: u64 = 0x24;
const BOHC: u64 = 0x28;
// Port registers (offset from the port's base)
const P_CLB: u64 = 0x00;
const P_CLBU: u64 = 0x04;
const P_FB: u64 = 0x08;
const P_FBU: u64 = 0x0C;
const P_IS: u64 = 0x10;
const P_CMD: u64 = 0x18;
const P_TFD: u64 = 0x20;
const P_SIG: u64 = 0x24;
const P_SSTS: u64 = 0x28;
const P_SERR: u64 = 0x30;
const P_CI: u64 = 0x38;

const CMD_ST: u32 = 1 << 0;
const CMD_FRE: u32 = 1 << 4;
const CMD_FR: u32 = 1 << 14;
const CMD_CR: u32 = 1 << 15;
const SATA_DISK: u32 = 0x0000_0101;
const ATA_IDENTIFY: u8 = 0xEC;
const ATA_READ_DMA_EXT: u8 = 0x25;
const ATA_WRITE_DMA_EXT: u8 = 0x35;
/// P6-100: writes the disk's own memory (write cache) to the medium; a command without data.
const ATA_FLUSH_CACHE_EXT: u8 = 0xEA;
/// P6-TUF-29: SMART (ATA8-ACS §7.52), only its reading sub-commands: READ DATA (D0h), READ THRESHOLDS (D1h, obsolete but
/// still answered by most disks) and RETURN STATUS (DAh).
const ATA_SMART: u8 = 0xB0;
const SMART_READ_DATA: u8 = 0xD0;
const SMART_READ_THRESHOLDS: u8 = 0xD1;
const SMART_RETURN_STATUS: u8 = 0xDA;
/// P6-100: FLUSH CACHE EXT commands that succeeded since start-up (the scenarios check that one was sent).
pub static FLUSHES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// P6-442 (C-197: the checkpoint still ~65 s): ATA commands sent since start-up (the `fatwrite` scenario counts the
/// commands of a big write and of its removal).
pub static COMMANDS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// P6-438 (C-197, the checkpoint written at ~11 MB/s on the workstation's SATA disk): up to this many 4 KiB DMA frames
/// per command, one PRDT entry each (the frames need not be contiguous; AHCI 1.3.1 §4.2.3). 32 frames = 128 KiB = 256
/// sectors per command, in place of one 4 KiB frame (8 sectors) before: ~16 times fewer commands for a large write.
const DMA_FRAMES: usize = 32;
/// Sectors one 4 KiB frame holds.
const SECTORS_PER_FRAME: u64 = PAGE_SIZE / SECTOR as u64;
const SPIN_LIMIT: u32 = 10_000_000;

struct Port {
    regs: u64,
    /// Command list (1 KiB) at offset 0 and received FIS (256 B) at offset 0x400 of this frame.
    lists: u64,
    /// Command table (header + one PRDT entry).
    table: u64,
    /// DMA buffer for one command: the first frame (IDENTIFY and SMART answer in it).
    buffer: u64,
    /// P6-438: every DMA frame of the buffer, `buffer` first (1 ..= `DMA_FRAMES`); one PRDT entry per frame used.
    frames: alloc::vec::Vec<u64>,
}

/// One SATA disk on an AHCI controller.
pub struct AhciDisk {
    port: crate::sched::Mutex<Port>,
    sectors: u64,
    pub model: alloc::string::String,
    /// IDENTIFY word 83 bit 13: the disk knows FLUSH CACHE EXT.
    can_flush: bool,
    /// P6-TUF-29: IDENTIFY word 82 bit 0 (SMART supported) and word 85 bit 0 (SMART enabled).
    smart: (bool, bool),
}

fn rd(addr: u64) -> u32 {
    // SAFETY: `addr` is a register of the mapped (uncached) AHCI register block.
    unsafe { (addr as *const u32).read_volatile() }
}

fn wr(addr: u64, v: u32) {
    // SAFETY: as in `rd`.
    unsafe { (addr as *mut u32).write_volatile(v) }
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

/// A zeroed frame for DMA; the controller must be able to reach it (below 4 GiB unless it has 64-bit DMA).
fn dma_frame(s64a: bool) -> Option<u64> {
    let f = frame::alloc_frame()?;
    if !s64a && f >= 1 << 32 {
        frame::free_frame(f);
        return None;
    }
    frame::pin(f, 1, "ahci"); // the controller writes here by DMA: never given to anyone else
    // SAFETY: fresh frame, reachable through the HHDM.
    unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize) };
    Some(f)
}

impl Port {
    /// P6-438: the most sectors one command moves (all the DMA frames).
    fn max_sectors(&self) -> u64 {
        self.frames.len() as u64 * SECTORS_PER_FRAME
    }

    /// P6-438: copies `src` (at most `max_sectors` sectors) into the DMA frames, in order.
    fn fill(&mut self, src: &[u8]) {
        for (k, part) in src.chunks(PAGE_SIZE as usize).enumerate() {
            // SAFETY: frame `k` of this port's DMA buffer; no command runs, so the controller does not read it now.
            unsafe { core::ptr::copy_nonoverlapping(part.as_ptr(), phys_to_virt(self.frames[k]), part.len()) };
        }
    }

    /// P6-438: copies the DMA frames, in order, into `dst` (at most `max_sectors` sectors).
    fn drain(&self, dst: &mut [u8]) {
        for (k, part) in dst.chunks_mut(PAGE_SIZE as usize).enumerate() {
            // SAFETY: frame `k` of this port's DMA buffer; the command finished, so the controller does not write it.
            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(self.frames[k]) as *const u8, part.as_mut_ptr(), part.len()) };
        }
    }

    /// Runs one ATA command that moves `count` sectors (<= `max_sectors`) between the disk and the DMA
    /// buffer (to the disk if `write`). `count` = 0: a command without data (no PRDT entry).
    fn command(&mut self, ata: u8, lba: u64, count: u64, write: bool) -> Result<(), BlockError> {
        if !wait(|| rd(self.regs + P_TFD) & 0x88 == 0) {
            return Err(BlockError::OutOfRange); // still busy from before
        }
        COMMANDS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let mut fis = [0u8; 20];
        fis[0] = 0x27; // register FIS, host to device
        fis[1] = 0x80; // this is a command
        fis[2] = ata;
        fis[4] = lba as u8;
        fis[5] = (lba >> 8) as u8;
        fis[6] = (lba >> 16) as u8;
        fis[7] = 1 << 6; // LBA mode
        fis[8] = (lba >> 24) as u8;
        fis[9] = (lba >> 32) as u8;
        fis[10] = (lba >> 40) as u8;
        fis[12] = count as u8;
        fis[13] = (count >> 8) as u8;
        self.exec(&fis, count * SECTOR as u64, write)
    }

    /// P6-TUF-29: a SMART reading sub-command (`feature`); `data`: it returns one sector into the DMA buffer. The LBA
    /// mid/high registers must hold 4Fh/C2h (the SMART key).
    fn smart(&mut self, feature: u8, data: bool) -> Result<(), BlockError> {
        if !wait(|| rd(self.regs + P_TFD) & 0x88 == 0) {
            return Err(BlockError::OutOfRange);
        }
        let mut fis = [0u8; 20];
        fis[0] = 0x27;
        fis[1] = 0x80;
        fis[2] = ATA_SMART;
        fis[3] = feature;
        fis[5] = 0x4F;
        fis[6] = 0xC2;
        fis[12] = data as u8;
        self.exec(&fis, if data { SECTOR as u64 } else { 0 }, false)
    }

    /// P6-TUF-29: the LBA mid/high registers of the last "device to host" register FIS (where SMART RETURN STATUS
    /// answers: 4Fh/C2h = fine, F4h/2Ch = a threshold was passed).
    fn answer_lba_mid_high(&self) -> (u8, u8) {
        // SAFETY: the received-FIS area (256 B at 0x400 of the command-list frame) belongs to this port; the D2H
        // register FIS is at 0x40 in it. The command finished, so the controller does not write it now.
        unsafe {
            let f = phys_to_virt(self.lists + 0x400 + 0x40);
            (f.add(5).read_volatile(), f.add(6).read_volatile())
        }
    }

    /// Sends the command FIS `fis` with a data transfer of `bytes` (<= the DMA frames; 0 = no data) and waits for it.
    fn exec(&mut self, fis: &[u8; 20], bytes: u64, write: bool) -> Result<(), BlockError> {
        let p = self.regs;
        let (ata, lba) = (fis[2], fis[4] as u64 | (fis[5] as u64) << 8 | (fis[6] as u64) << 16);
        // Command header 0: FIS of 5 dwords, W (bit 6) = direction, PRDTL = one PRDT entry per 4 KiB frame used.
        let entries = bytes.div_ceil(PAGE_SIZE).min(self.frames.len() as u64);
        let header = phys_to_virt(self.lists) as *mut u32;
        // Command table: command FIS at 0, PRDT at 0x80.
        let table = phys_to_virt(self.table);
        // SAFETY: the command list and table frames belong to this port and are not in use by the
        // controller (CI is clear); offsets are inside the frames.
        unsafe {
            header.write_volatile(5 | (write as u32) << 6 | (entries as u32) << 16);
            header.add(1).write_volatile(0); // bytes transferred
            header.add(2).write_volatile(self.table as u32);
            header.add(3).write_volatile((self.table >> 32) as u32);
            core::ptr::copy_nonoverlapping(fis.as_ptr(), table, fis.len());
            // P6-438: entry k = frame k, 4 KiB each, the last one what is left (DBC = bytes - 1). 0x80 + 32 x 16 bytes
            // stays inside the table's frame.
            let prdt = table.add(0x80) as *mut u32;
            for k in 0..entries as usize {
                let e = prdt.add(4 * k);
                let len = (bytes - k as u64 * PAGE_SIZE).min(PAGE_SIZE);
                e.write_volatile(self.frames[k] as u32);
                e.add(1).write_volatile((self.frames[k] >> 32) as u32);
                e.add(2).write_volatile(0);
                e.add(3).write_volatile(len.saturating_sub(1) as u32);
            }
        }
        wr(p + P_IS, u32::MAX);
        wr(p + P_CI, 1);
        let finished = wait(|| rd(p + P_CI) & 1 == 0 || rd(p + P_IS) & (1 << 30) != 0);
        if !finished || rd(p + P_IS) & (1 << 30) != 0 || rd(p + P_TFD) & 1 != 0 {
            crate::warn!("ahci: comanda {:#x} la LBA {} a esuat (TFD={:#x})", ata, lba, rd(p + P_TFD));
            return Err(BlockError::OutOfRange);
        }
        Ok(())
    }

    fn buffer(&self) -> &[u8] {
        // SAFETY: the DMA buffer frame belongs to this port; the controller finished writing it.
        unsafe { core::slice::from_raw_parts(phys_to_virt(self.buffer), PAGE_SIZE as usize) }
    }
}

impl BlockDevice for AhciDisk {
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
        let mut port = self.port.lock();
        let mut done = 0;
        let max = port.max_sectors();
        while done < total {
            let n = (total - done).min(max);
            port.command(ATA_READ_DMA_EXT, lba + done, n, false)?;
            let bytes = (n as usize) * SECTOR;
            port.drain(&mut buf[done as usize * SECTOR..done as usize * SECTOR + bytes]);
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
        let mut port = self.port.lock();
        let mut done = 0;
        let max = port.max_sectors();
        while done < total {
            let n = (total - done).min(max);
            let bytes = (n as usize) * SECTOR;
            port.fill(&buf[done as usize * SECTOR..done as usize * SECTOR + bytes]);
            port.command(ATA_WRITE_DMA_EXT, lba + done, n, true)?;
            done += n;
        }
        Ok(())
    }

    /// P6-100: FLUSH CACHE EXT, so what was written is on the medium, not only in the disk's memory.
    fn flush(&self) -> Result<(), BlockError> {
        if !self.can_flush {
            return Ok(()); // a disk without the command has no write cache to empty
        }
        self.port.lock().command(ATA_FLUSH_CACHE_EXT, 0, 0, false)?;
        FLUSHES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn model(&self) -> alloc::string::String {
        self.model.clone()
    }

    /// P6-TUF-29: SMART RETURN STATUS, READ DATA and READ THRESHOLDS; only reads (SMART is never switched on here).
    fn health(&self) -> Result<crate::block::Health, alloc::string::String> {
        use alloc::string::String;
        match self.smart {
            (false, _) => return Err(String::from("discul SATA nu are SMART")),
            (true, false) => return Err(String::from("SMART e oprit pe acest disc (il pornesti din BIOS sau din Windows)")),
            _ => {}
        }
        let mut port = self.port.lock();
        port.smart(SMART_RETURN_STATUS, false).map_err(|_| String::from("discul nu a raspuns la SMART RETURN STATUS"))?;
        let passed = match port.answer_lba_mid_high() {
            (0x4F, 0xC2) => Some(false),
            (0xF4, 0x2C) => Some(true),
            _ => None,
        };
        port.smart(SMART_READ_DATA, true).map_err(|_| String::from("discul nu a dat valorile SMART"))?;
        let mut data = [0u8; SECTOR];
        data.copy_from_slice(&port.buffer()[..SECTOR]);
        // Thresholds are optional (obsolete in ACS-3): without them no attribute is judged against its threshold.
        let mut limits = [0u8; SECTOR];
        if port.smart(SMART_READ_THRESHOLDS, true).is_ok() {
            limits.copy_from_slice(&port.buffer()[..SECTOR]);
        }
        Ok(smart_health(passed, &data, &limits))
    }
}

/// P6-TUF-29: the name of a SMART attribute (the common meanings; the numbers are not standardised by ATA itself).
fn attribute_name(id: u8) -> Option<&'static str> {
    Some(match id {
        1 => "Erori de citire",
        3 => "Timpul de pornire a motorului",
        4 => "Porniri si opriri ale motorului",
        5 => "Sectoare mutate (realocate)",
        7 => "Erori de cautare",
        9 => "Ore de functionare",
        10 => "Reincercari de pornire a motorului",
        12 => "Porniri",
        177 => "Uzura celulelor",
        187 => "Erori necorectate",
        190 | 194 => "Temperatura",
        192 => "Opriri bruste",
        193 => "Parcari ale capetelor",
        196 => "Mutari de sectoare",
        197 => "Sectoare care asteapta mutarea",
        198 => "Sectoare care nu se pot citi",
        199 => "Erori de transfer (cablu)",
        231 => "Viata ramasa",
        241 => "Scris in total",
        242 => "Citit in total",
        _ => return None,
    })
}

/// P6-TUF-29: SMART READ DATA (30 attributes of 12 bytes from byte 2: id, flags, current, worst, 6 raw bytes) and the
/// thresholds (id, threshold) into rows and a verdict. `passed`: RETURN STATUS said a threshold was passed.
fn smart_health(passed: Option<bool>, data: &[u8], limits: &[u8]) -> crate::block::Health {
    use alloc::{format, string::String, vec::Vec};
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    let mut watch: Vec<String> = Vec::new();
    match passed {
        Some(true) => bad.push(String::from("discul spune ca a trecut un prag SMART (se poate strica curand)")),
        Some(false) => rows.push((String::from("Verdictul discului"), String::from("in regula"))),
        None => rows.push((String::from("Verdictul discului"), String::from("necunoscut"))),
    }
    for i in 0..30 {
        let a = &data[2 + i * 12..14 + i * 12];
        let id = a[0];
        if id == 0 {
            continue;
        }
        let (current, worst) = (a[3], a[4]);
        let raw = a[5..11].iter().rev().fold(0u64, |acc, &b| acc << 8 | b as u64);
        let limit = (0..30).map(|j| &limits[2 + j * 12..14 + j * 12]).find(|t| t[0] == id).map(|t| t[1]).unwrap_or(0);
        let name = attribute_name(id).map(String::from).unwrap_or_else(|| format!("Atributul {}", id));
        let value = match id {
            190 | 194 => format!("{} C", raw & 0xFF),
            _ => format!("{}", raw),
        };
        rows.push((format!("{} ({})", name, id), format!("{} (stare {}, cea mai rea {}, prag {})", value, current, worst, limit)));
        if limit != 0 && current <= limit {
            bad.push(format!("{} e sub prag", name));
        } else if matches!(id, 5 | 196 | 197 | 198) && raw > 0 {
            watch.push(format!("{}: {}", name, raw));
        }
    }
    let (verdict, why) = if !bad.is_empty() {
        ("rau", bad.join("; "))
    } else if !watch.is_empty() {
        ("atentie", watch.join("; "))
    } else {
        ("bun", String::new())
    };
    crate::block::Health { verdict, why, rows }
}

/// Finds the AHCI controller and returns its first SATA disk, ready to read. P6-100: the other ports with a device are
/// only noted in the disk inventory (from their status registers, no command sent to them).
pub fn init() -> Option<AhciDisk> {
    let controllers = crate::pci::find_all(0x01, 0x06, 0x01).len();
    if controllers > 1 {
        crate::block::note(alloc::format!("ahci: {} controlere SATA, folosit doar primul", controllers));
    }
    let dev = crate::pci::find(0x01, 0x06, 0x01)?;
    dev.enable();
    let Some(abar) = dev.bar(5) else {
        crate::warn!("ahci: controlerul nu are registre (BAR5)");
        return None;
    };
    let hba = paging::map_mmio(abar, 0x1100).ok()?;
    // Take the controller from the firmware, if it asks for that (BIOS/OS handoff).
    if rd(hba + CAP2) & 1 != 0 {
        wr(hba + BOHC, rd(hba + BOHC) | 1 << 1);
        wait(|| rd(hba + BOHC) & 1 == 0);
    }
    wr(hba + GHC, rd(hba + GHC) | 1 << 31); // AHCI mode
    let s64a = rd(hba + CAP) & (1 << 31) != 0;
    let implemented = rd(hba + PI);
    let mut found = None;
    for i in 0..32 {
        if implemented & (1 << i) == 0 {
            continue;
        }
        let p = hba + 0x100 + i as u64 * 0x80;
        let ssts = rd(p + P_SSTS);
        if ssts & 0xF != 3 {
            continue; // nothing on this port
        }
        let sig = rd(p + P_SIG);
        if found.is_some() || (ssts >> 8) & 0xF != 1 || sig != SATA_DISK {
            let what = match sig {
                SATA_DISK => "disc SATA",
                0xEB14_0101 => "unitate optica (ATAPI)",
                0x9669_0101 => "multiplicator de porturi",
                _ => "dispozitiv necunoscut",
            };
            crate::block::note(alloc::format!("ahci portul {}: {} (semnatura {:#010x}), nefolosit", i, what, sig));
            continue;
        }
        match start_port(p, s64a) {
            Some(disk) => {
                crate::info!("ahci: disc SATA pe portul {}: {} ({} MiB)", i, disk.model, disk.sectors / 2048);
                crate::block::note(alloc::format!(
                    "ahci portul {}: disc SATA {} ({} MiB, {} sectoare; FLUSH CACHE EXT {})",
                    i,
                    disk.model,
                    disk.sectors / 2048,
                    disk.sectors,
                    if disk.can_flush { "da" } else { "nu" }
                ));
                found = Some(disk);
            }
            None => {
                crate::warn!("ahci: portul {} nu porneste", i);
                crate::block::note(alloc::format!("ahci portul {}: disc SATA care nu porneste", i));
            }
        }
    }
    if found.is_none() {
        crate::info!("ahci: niciun disc SATA");
    }
    found
}

fn start_port(p: u64, s64a: bool) -> Option<AhciDisk> {
    // Stop the port before giving it our memory.
    wr(p + P_CMD, rd(p + P_CMD) & !CMD_ST);
    if !wait(|| rd(p + P_CMD) & CMD_CR == 0) {
        return None;
    }
    wr(p + P_CMD, rd(p + P_CMD) & !CMD_FRE);
    if !wait(|| rd(p + P_CMD) & CMD_FR == 0) {
        return None;
    }
    let (lists, table, buffer) = (dma_frame(s64a)?, dma_frame(s64a)?, dma_frame(s64a)?);
    wr(p + P_CLB, lists as u32);
    wr(p + P_CLBU, (lists >> 32) as u32);
    wr(p + P_FB, (lists + 0x400) as u32);
    wr(p + P_FBU, ((lists + 0x400) >> 32) as u32);
    wr(p + P_SERR, u32::MAX);
    wr(p + P_IS, u32::MAX);
    wr(p + P_CMD, rd(p + P_CMD) | CMD_FRE);
    wr(p + P_CMD, rd(p + P_CMD) | CMD_ST);

    // P6-438: more DMA frames for long transfers, as many as the memory gives (at least the first one).
    let mut frames = alloc::vec![buffer];
    while frames.len() < DMA_FRAMES {
        match dma_frame(s64a) {
            Some(f) => frames.push(f),
            None => break,
        }
    }
    let mut port = Port { regs: p, lists, table, buffer, frames };
    port.command(ATA_IDENTIFY, 0, 1, false).ok()?;
    let id = port.buffer();
    let word = |i: usize| u16::from_le_bytes([id[i * 2], id[i * 2 + 1]]);
    let sectors = (0..4).fold(0u64, |acc, k| acc | (word(100 + k) as u64) << (16 * k));
    // Model name: words 27..47, two ASCII characters per word, high byte first.
    let mut model = alloc::string::String::new();
    for w in 27..47 {
        let v = word(w);
        model.push((v >> 8) as u8 as char);
        model.push(v as u8 as char);
    }
    let model = alloc::string::String::from(model.trim());
    let can_flush = word(83) & (1 << 13) != 0;
    let smart = (word(82) & 1 != 0, word(85) & 1 != 0);
    Some(AhciDisk { port: crate::sched::Mutex::new(port), sectors, model, can_flush, smart })
}
