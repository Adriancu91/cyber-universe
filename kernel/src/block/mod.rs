//! Block devices: anything that stores 512-byte sectors (a disk, a partition, a disk image in memory).
//! File systems read through this interface only, so a real disk driver (AHCI/NVMe, Phase 3) can be
//! put underneath without changing them.

use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};

pub const SECTOR: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockError {
    OutOfRange,
    BadBuffer,
    /// The device (or its driver) cannot write.
    ReadOnly,
}

pub trait BlockDevice: Send + Sync {
    /// Number of sectors.
    fn sectors(&self) -> u64;
    /// Reads `buf.len() / 512` sectors starting at `lba`. `buf.len()` must be a multiple of 512.
    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), BlockError>;
    /// Writes `buf.len() / 512` sectors starting at `lba`. Devices that cannot write keep this default.
    fn write(&self, _lba: u64, _buf: &[u8]) -> Result<(), BlockError> {
        Err(BlockError::ReadOnly)
    }
    /// Makes sure everything written so far is on the medium, not only in the device's cache (USB sticks keep
    /// writes in memory for a while). Devices without a cache keep this default.
    fn flush(&self) -> Result<(), BlockError> {
        Ok(())
    }
    /// P6-TUF-29: the device's own name (model), for the Disks app; empty when it has none.
    fn model(&self) -> String {
        String::new()
    }
    /// P6-TUF-29: what the device says about its own health (SMART / NVMe health log), only from reads. Devices that
    /// cannot tell (sticks, images) keep this default.
    fn health(&self) -> Result<Health, String> {
        Err(String::from("discul nu spune nimic despre sanatatea lui (stick USB sau imagine)"))
    }
}

/// P6-TUF-29: a disk's health as it reports it.
pub struct Health {
    /// "bun", "atentie" or "rau": the disk's own verdict together with the counters that matter.
    pub verdict: &'static str,
    /// Why the verdict is not "bun" (empty when it is).
    pub why: String,
    /// (name, value) rows in Romanian, in the order to show them.
    pub rows: Vec<(String, String)>,
}

/// A disk image in memory (for now: a file loaded by Limine), read only.
pub struct MemDisk {
    data: &'static [u8],
}

impl MemDisk {
    pub fn new(data: &'static [u8]) -> Self {
        Self { data }
    }
}

impl BlockDevice for MemDisk {
    fn sectors(&self) -> u64 {
        (self.data.len() / SECTOR) as u64
    }

    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        if buf.len() % SECTOR != 0 {
            return Err(BlockError::BadBuffer);
        }
        let start = (lba as usize).checked_mul(SECTOR).ok_or(BlockError::OutOfRange)?;
        let end = start.checked_add(buf.len()).filter(|&e| e <= self.data.len()).ok_or(BlockError::OutOfRange)?;
        buf.copy_from_slice(&self.data[start..end]);
        Ok(())
    }
}

/// A range of sectors of another device, seen as a device of its own.
pub struct Partition {
    dev: Box<dyn BlockDevice>,
    start: u64,
    len: u64,
}

impl Partition {
    pub fn new(dev: Box<dyn BlockDevice>, start: u64, len: u64) -> Self {
        Self { dev, start, len }
    }
}

impl BlockDevice for Partition {
    fn sectors(&self) -> u64 {
        self.len
    }

    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        let count = (buf.len() / SECTOR) as u64;
        if lba.checked_add(count).is_none_or(|e| e > self.len) {
            return Err(BlockError::OutOfRange);
        }
        self.dev.read(self.start + lba, buf)
    }

    fn write(&self, lba: u64, buf: &[u8]) -> Result<(), BlockError> {
        let count = (buf.len() / SECTOR) as u64;
        if lba.checked_add(count).is_none_or(|e| e > self.len) {
            return Err(BlockError::OutOfRange);
        }
        self.dev.write(self.start + lba, buf)
    }

    fn flush(&self) -> Result<(), BlockError> {
        self.dev.flush()
    }
}

/// P6-100: one disk shared by several partitions (the OS looks at every FAT partition of a disk to find the one marked
/// `cyber.rw`). Only one of them is mounted; the others are dropped after the look.
pub struct Shared(pub Arc<dyn BlockDevice>);

impl BlockDevice for Shared {
    fn sectors(&self) -> u64 {
        self.0.sectors()
    }
    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.0.read(lba, buf)
    }
    fn write(&self, lba: u64, buf: &[u8]) -> Result<(), BlockError> {
        self.0.write(lba, buf)
    }
    fn flush(&self) -> Result<(), BlockError> {
        self.0.flush()
    }
    fn model(&self) -> String {
        self.0.model()
    }
    fn health(&self) -> Result<Health, String> {
        self.0.health()
    }
}

/// P6-100 (C-148 point 5): what the OS saw of the computer's own disks at start-up (controller, model, size,
/// partitions), only from reads. Shown by `discuri` and written into the report of a board test cycle.
static INVENTORY: crate::sched::Mutex<Vec<String>> = crate::sched::Mutex::new(Vec::new());

/// Adds one row to the disk inventory.
pub fn note(row: String) {
    INVENTORY.lock().push(row);
}

/// The disk inventory, one row per disk / partition / port.
pub fn inventory() -> Vec<String> {
    let rows = INVENTORY.lock().clone();
    if rows.is_empty() {
        return alloc::vec![String::from("niciun disc propriu (AHCI/NVMe) vazut de OS")];
    }
    rows
}

/// P6-TUF-29: one partition of a registered disk, as the Disks app shows it.
pub struct PartRow {
    /// 1, 2, ... (0: a disk without a partition table, formatted whole).
    pub number: usize,
    pub table: &'static str,
    pub kind: String,
    pub start: u64,
    pub sectors: u64,
    /// FAT, NTFS, exFAT, unknown (from the first sector).
    pub content: &'static str,
    /// Whether the partition has `cyber.rw` (Some only for FAT partitions the OS opened).
    pub writable: Option<bool>,
    /// Where it is mounted ("" = nowhere).
    pub mounted: String,
}

/// P6-TUF-29: a disk the OS saw at start-up (own disks and sticks), kept so the Disks app can list it and ask it about
/// its health later. Nothing here writes to a disk.
pub struct Disk {
    /// "nvme", "sata", "usb".
    pub name: &'static str,
    pub model: String,
    pub sectors: u64,
    pub parts: Vec<PartRow>,
    dev: Arc<dyn BlockDevice>,
}

static DISKS: crate::sched::Mutex<Vec<Disk>> = crate::sched::Mutex::new(Vec::new());

/// Adds a disk (with its partitions) to the list; returns its index.
pub fn register(name: &'static str, dev: Arc<dyn BlockDevice>, parts: Vec<PartRow>) -> usize {
    let mut disks = DISKS.lock();
    disks.push(Disk { name, model: dev.model(), sectors: dev.sectors(), parts, dev });
    disks.len() - 1
}

/// P6-365 (C-184): every registered disk as `(index, name, device)`, for `pregateste-disc` (which writes only to a
/// partition that passed its checks).
pub fn devices() -> Vec<(usize, &'static str, Arc<dyn BlockDevice>)> {
    DISKS.lock().iter().enumerate().map(|(i, d)| (i, d.name, d.dev.clone())).collect()
}

/// Sets the partitions of disk `index` (after the OS looked at them).
pub fn set_parts(index: usize, parts: Vec<PartRow>) {
    if let Some(d) = DISKS.lock().get_mut(index) {
        d.parts = parts;
    }
}

/// Notes that partition `start` of disk `index` is mounted at `at`.
pub fn set_mounted(index: usize, start: u64, at: &str) {
    if let Some(p) = DISKS.lock().get_mut(index).and_then(|d| d.parts.iter_mut().find(|p| p.start == start)) {
        p.mounted = String::from(at);
    }
}

/// The disk list as text for the Disks app, one tab-separated row per disk and partition:
/// `disc\t<index>\t<name>\t<model>\t<sectors>` and
/// `parte\t<index>\t<number>\t<table>\t<kind>\t<start>\t<sectors>\t<content>\t<da|nu|->\t<mounted or ->`.
pub fn list_text() -> String {
    let mut out = String::new();
    for (i, d) in DISKS.lock().iter().enumerate() {
        out += &alloc::format!("disc\t{}\t{}\t{}\t{}\n", i, d.name, clean(&d.model), d.sectors);
        for p in &d.parts {
            let rw = match p.writable {
                Some(true) => "da",
                Some(false) => "nu",
                None => "-",
            };
            let at = if p.mounted.is_empty() { "-" } else { p.mounted.as_str() };
            out += &alloc::format!(
                "parte\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                i, p.number, p.table, clean(&p.kind), p.start, p.sectors, p.content, rw, at
            );
        }
    }
    out
}

/// The health of disk `index` as text: `verdict\t<bun|atentie|rau>\t<why>` then `<name>\t<value>` rows; asks the disk
/// now (a read-only command). Err: no such disk.
pub fn health_text(index: usize) -> Option<String> {
    let dev = DISKS.lock().get(index)?.dev.clone();
    Some(match dev.health() {
        Ok(h) => {
            let mut out = alloc::format!("verdict\t{}\t{}\n", h.verdict, clean(&h.why));
            for (k, v) in &h.rows {
                out += &alloc::format!("{}\t{}\n", clean(k), clean(v));
            }
            out
        }
        Err(why) => alloc::format!("verdict\tnecunoscut\t{}\n", clean(&why)),
    })
}

/// A field without tabs or line ends (they separate the fields of the text above).
fn clean(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

/// P6-TUF-80 (`test-pc`): reads the start of disk `index` (1 MiB at a time) for at most `max_ms` or `max_bytes`;
/// (bytes read, ms). None: no such disk or a read error. Read only.
pub fn read_speed(index: usize, max_bytes: u64, max_ms: u64) -> Option<(u64, u64)> {
    let dev = DISKS.lock().get(index).map(|d| d.dev.clone())?;
    let chunk = (1 << 20) / SECTOR as u64;
    let mut buf = alloc::vec![0u8; 1 << 20];
    let t0 = crate::time::uptime_ms().unwrap_or(0);
    let (mut lba, mut bytes) = (0u64, 0u64);
    let ms = || crate::time::uptime_ms().unwrap_or(0) - t0;
    while lba + chunk <= dev.sectors() && bytes < max_bytes && ms() < max_ms {
        dev.read(lba, &mut buf).ok()?;
        lba += chunk;
        bytes += 1 << 20;
    }
    Some((bytes, ms()))
}

/// P6-TUF-81 (test): tries to change sector 2047 (the gap before the first partition) of every disk straight through
/// its driver, around the file system. Returns (disks tried, writes refused).
#[cfg(feature = "test-musafir")]
pub fn try_raw_writes() -> (usize, usize) {
    let devs: Vec<Arc<dyn BlockDevice>> = DISKS.lock().iter().map(|d| d.dev.clone()).collect();
    let mut refused = 0;
    for dev in &devs {
        let mut buf = alloc::vec![0u8; SECTOR];
        let _ = dev.read(2047, &mut buf);
        buf.iter_mut().for_each(|b| *b ^= 0x5a);
        if dev.write(2047, &buf) == Err(BlockError::ReadOnly) {
            refused += 1;
        }
    }
    (devs.len(), refused)
}

/// P6-TUF-29 (tests): a checksum of the first `sectors` sectors of disk `index` (0 when there is no such disk).
#[cfg(feature = "test-discuri")]
pub fn checksum(index: usize, sectors: u64) -> u64 {
    let Some(dev) = DISKS.lock().get(index).map(|d| d.dev.clone()) else {
        return 0;
    };
    let mut buf = alloc::vec![0u8; 64 * SECTOR];
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    let mut lba = 0;
    while lba < sectors.min(dev.sectors()) {
        if dev.read(lba, &mut buf).is_err() {
            return 1;
        }
        for &b in &buf {
            sum = (sum ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
        lba += 64;
    }
    sum
}
