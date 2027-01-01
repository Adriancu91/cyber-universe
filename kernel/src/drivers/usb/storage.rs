//! USB sticks and card readers: Mass Storage class, Bulk-Only Transport, SCSI commands (INQUIRY,
//! READ CAPACITY(10), READ(10), WRITE(10)). Written from the USB Mass Storage Class Bulk-Only Transport
//! 1.0 specification and the public SCSI Primary/Block Commands descriptions.

use super::xhci::{BULK, CC_SHORT_PACKET, CC_STALL, CC_SUCCESS, CC_TIMEOUT, Ring, UsbDevice, Xhci, cc_name};
use crate::block::{BlockDevice, BlockError, SECTOR};
use crate::mem::{frame, map::{PAGE_SIZE, phys_to_virt}};

const CBW_SIGNATURE: u32 = 0x4342_5355; // "USBC"
const CSW_SIGNATURE: u32 = 0x5342_5355; // "USBS"
const MAX_SECTORS: u32 = (PAGE_SIZE / SECTOR as u64) as u32;

/// P6-29 (C-29): reads of up to 64 KiB per READ(10) instead of 4 KiB (one Normal TRB moves up to 64 KiB when the
/// buffer does not cross a 64 KiB boundary: xHCI 1.2 §4.11.7.1, §6.4.1.1). A **variant chosen from the shell**
/// (`usb citire mare`), off by default (D-013: one behaviour change per Release on hardware-tested drivers);
/// it becomes the default only after the stick reads correctly on real hardware.
const BIG_BYTES: u64 = 64 * 1024;
const BIG_SECTORS: u32 = (BIG_BYTES / SECTOR as u64) as u32;
static BIG_READS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// `usb citire mare|mica`: switches the 64 KiB reads on or off (for every stick, from the next read).
pub fn set_big_reads(on: bool) {
    BIG_READS.store(on, core::sync::atomic::Ordering::Relaxed);
    crate::info!("usb: citire de pe stick: {}", if on { "64 KiB pe comanda (varianta noua)" } else { "4 KiB pe comanda (ca pana acum)" });
}

pub fn big_reads() -> bool {
    BIG_READS.load(core::sync::atomic::Ordering::Relaxed)
}

/// P6-740 (C-221 (B): `antrenare model-pe-stick` wrote 505 MiB in 3 688 s, ~137 KB/s, while reading the stick went at
/// ~5.5 MB/s): every WRITE(10) carried 4 KiB, so 1 MiB took 256 commands and a flash stick rewrites its erase block at
/// almost every one of them (~30 ms each). With this **variant** (`usb scriere mare`) a WRITE(10) carries up to 64 KiB
/// from the same 64 KiB buffer as `usb citire mare` (one Normal TRB, not crossing a 64 KiB boundary): 16 commands per MiB.
/// Off by default (D-013: one behaviour change per Release on hardware-tested drivers); the default only after the
/// workstation's stick writes with it and the copy reads back with the same SHA-256.
static BIG_WRITES: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// `usb scriere mare|mica`: 64 KiB or 4 KiB per WRITE(10) (for every stick, from the next write).
pub fn set_big_writes(on: bool) {
    BIG_WRITES.store(on, core::sync::atomic::Ordering::Relaxed);
    crate::info!("usb: scriere pe stick: {}", if on { "64 KiB pe comanda (varianta noua)" } else { "4 KiB pe comanda (ca pana acum)" });
}

pub fn big_writes() -> bool {
    BIG_WRITES.load(core::sync::atomic::Ordering::Relaxed)
}

/// P6-740: the bytes carried by the WRITE(10)s since power-on (with `WRITE_TIME`: the write speed in `usb timp`).
static WRITE_BYTES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// (WRITE(10) commands, bytes, total µs) since power-on.
pub fn write_stats() -> (u64, u64, u64) {
    let (n, us, _) = WRITE_TIME.get();
    (n, WRITE_BYTES.load(core::sync::atomic::Ordering::Relaxed), us)
}

/// 16 frames starting on a 64 KiB boundary (allocated as 31 contiguous frames, the unused ones given back).
fn alloc_big() -> Option<u64> {
    let frames = BIG_BYTES / PAGE_SIZE;
    let first = frame::alloc_contiguous_between(2 * frames - 1, 16 << 20, 1 << 32)?;
    let start = first.next_multiple_of(BIG_BYTES);
    for i in 0..2 * frames - 1 {
        let f = first + i * PAGE_SIZE;
        if f < start || f >= start + BIG_BYTES {
            frame::free_frame(f);
        }
    }
    Some(start)
}

/// P6-83 (C-113): how long WRITE(10) and SYNCHRONIZE CACHE take on the sticks (count, total, longest, in µs), so a
/// journal that slows to ~1 s per line shows where the time goes (`usb timp`, and the `gpu` journal's last line).
pub struct Timing {
    count: core::sync::atomic::AtomicU64,
    total_us: core::sync::atomic::AtomicU64,
    max_us: core::sync::atomic::AtomicU64,
}

impl Timing {
    const fn new() -> Self {
        use core::sync::atomic::AtomicU64;
        Self { count: AtomicU64::new(0), total_us: AtomicU64::new(0), max_us: AtomicU64::new(0) }
    }

    fn add(&self, us: u64) {
        use core::sync::atomic::Ordering::Relaxed;
        self.count.fetch_add(1, Relaxed);
        self.total_us.fetch_add(us, Relaxed);
        self.max_us.fetch_max(us, Relaxed);
    }

    /// (count, total µs, longest µs).
    pub fn get(&self) -> (u64, u64, u64) {
        use core::sync::atomic::Ordering::Relaxed;
        (self.count.load(Relaxed), self.total_us.load(Relaxed), self.max_us.load(Relaxed))
    }
}

pub static WRITE_TIME: Timing = Timing::new();
pub static SYNC_TIME: Timing = Timing::new();

/// One line for people: "scrieri 600 (total 1.2 s, cea mai lunga 8 ms), sincronizari 600 (…)".
pub fn timing_line() -> alloc::string::String {
    let part = |name: &str, t: &Timing| {
        let (n, total, max) = t.get();
        let avg = if n == 0 { 0 } else { total / n };
        let ms = |us: u64| alloc::format!("{}.{} ms", us / 1000, us % 1000 / 100);
        alloc::format!("{} {} (total {}, in medie {}, cea mai lunga {})", name, n, ms(total), ms(avg), ms(max))
    };
    let refused = if SYNC_REFUSED.load(core::sync::atomic::Ordering::Relaxed) { "; stick fara sincronizare (refuzata, tolerata)" } else { "" };
    // P6-740: how much the writes carried and how fast (the time the stick took to answer them, not the file system's).
    let (_, bytes, us) = write_stats();
    let speed = alloc::format!(
        "; {} KiB scrisi, {} KB/s; {} KiB pe comanda",
        bytes >> 10,
        if us == 0 { 0 } else { bytes * 1000 / us },
        if big_writes() { 64 } else { 4 }
    );
    // The refusal first: a log line is cut at its end when it is long (the speed is the less important part).
    alloc::format!("usb: {}, {}{}{}", part("scrieri", &WRITE_TIME), part("sincronizari", &SYNC_TIME), refused, speed)
}

/// Some stick answered SYNCHRONIZE CACHE with ILLEGAL REQUEST (shown by `timing_line`; each stick remembers it in
/// `Bot::no_sync`).
static SYNC_REFUSED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Test builds only: SYNCHRONIZE CACHE is sent with an opcode no device knows (QEMU then answers ILLEGAL REQUEST,
/// sense 5/20/00, exactly like a stick without the command), to exercise the tolerated-refusal path.
#[cfg(feature = "qemu-test")]
static TEST_UNKNOWN_SYNC: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "qemu-test")]
pub fn test_unknown_sync(on: bool) {
    TEST_UNKNOWN_SYNC.store(on, core::sync::atomic::Ordering::Relaxed);
}

/// P6-512, test builds: a write to the stick never comes back (the thread that asked sleeps for ever, its locks held).
#[cfg(feature = "qemu-test")]
static TEST_HANG_WRITES: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "test-auto")]
pub fn test_hang_writes() {
    TEST_HANG_WRITES.store(true, core::sync::atomic::Ordering::Relaxed);
}

/// P6-510, test builds: the stick refuses every write (reads still work).
#[cfg(feature = "qemu-test")]
static TEST_REFUSE_WRITES: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "test-auto")]
pub fn test_refuse_writes(on: bool) {
    TEST_REFUSE_WRITES.store(on, core::sync::atomic::Ordering::Relaxed);
}

fn now_us() -> u64 {
    crate::time::since_boot_us().unwrap_or(0)
}

struct Bot {
    /// Index of the controller the stick is on (P6-25).
    ctrl: u8,
    slot: u8,
    port: u8,
    /// Endpoint addresses (for CLEAR_FEATURE after a stall) and their DCIs.
    ep_in: u8,
    ep_out: u8,
    dci_in: u8,
    dci_out: u8,
    ring_in: Ring,
    ring_out: Ring,
    /// Command/status block (first 64 bytes) and data buffer (the rest is unused).
    cmd: u64,
    data: u64,
    tag: u32,
    /// Status byte of the last command's CSW (0 passed, 1 failed, 2 phase error); None if no valid CSW came.
    last_csw: Option<u8>,
    /// 64 KiB data buffer for `usb citire mare` / `usb scriere mare` (physical, 64 KiB aligned), allocated at the first
    /// big read or write; 0 = none.
    big: u64,
    /// P6-83: the stick answered SYNCHRONIZE CACHE with ILLEGAL REQUEST (it has no such command, common on USB sticks):
    /// later syncs are skipped. Its WRITE(10)s already finished with success; the stick commits them to flash itself.
    no_sync: bool,
}

pub struct UsbDisk {
    bot: crate::sched::Mutex<Bot>,
    sectors: u64,
    /// Vendor and product from INQUIRY (P6-TUF-29, the Disks app).
    model: alloc::string::String,
}

impl Bot {
    /// One bulk transfer of `len` bytes from/to `buf` (physical). A failure is logged with the SCSI command and
    /// the stage; after a STALL the endpoint is cleared so the next command can run (BOT 1.0 §5.3, §6.7).
    /// RO86-1: `Ok(left)` = the bytes of `len` the controller did not move (the event's TRB Transfer Length, xHCI 1.2
    /// §6.4.2.1; 0 = all moved, > 0 after a short packet).
    fn bulk(&mut self, x: &mut Xhci, input: bool, buf: u64, len: u32, op: u8, stage: &str) -> Result<u32, u32> {
        let (dci, ep) = if input { (self.dci_in, self.ep_in) } else { (self.dci_out, self.ep_out) };
        let stale = x.drop_stale(self.slot, dci);
        if stale > 0 {
            crate::warn!("usb: port {}: {} transferuri vechi ignorate (raspunsuri dupa timp)", self.port, stale);
        }
        let ring = if input { &mut self.ring_in } else { &mut self.ring_out };
        x.queue(self.slot, dci, ring, buf, len);
        let t = x.wait_transfer(self.slot, dci);
        let code = t.map_or(CC_TIMEOUT, |t| t.2);
        if code == CC_SUCCESS || code == CC_SHORT_PACKET {
            return Ok(t.map_or(0, |t| t.3.min(len)));
        }
        crate::warn!(
            "usb: port {}: SCSI {:02x}, {}: cod {} ({})",
            self.port, op, stage, code, cc_name(code)
        );
        if code == CC_STALL {
            let ring = if input { &self.ring_in } else { &self.ring_out };
            if let Err(c) = x.clear_halt(self.slot, dci, ep, ring) {
                crate::warn!("usb: port {}: stergerea STALL a esuat (cod {}: {})", self.port, c, cc_name(c));
            }
        }
        Err(code)
    }

    /// Runs one SCSI command with an optional data stage of `len` bytes: into `self.data`, or from it
    /// to the device if `out`.
    fn scsi(&mut self, x: &mut Xhci, cb: &[u8], len: u32, out: bool) -> Result<(), BlockError> {
        let data = self.data;
        self.scsi_with(x, cb, len, out, data)
    }

    /// As `scsi`, with the data stage in the physical buffer `data` (`self.data` or the 64 KiB one).
    fn scsi_with(&mut self, x: &mut Xhci, cb: &[u8], len: u32, out: bool, data: u64) -> Result<(), BlockError> {
        self.tag = self.tag.wrapping_add(1);
        let mut cbw = [0u8; 31];
        cbw[0..4].copy_from_slice(&CBW_SIGNATURE.to_le_bytes());
        cbw[4..8].copy_from_slice(&self.tag.to_le_bytes());
        cbw[8..12].copy_from_slice(&len.to_le_bytes());
        cbw[12] = if out { 0x00 } else { 0x80 }; // direction of the data stage
        cbw[14] = cb.len() as u8;
        cbw[15..15 + cb.len()].copy_from_slice(cb);
        // SAFETY: the command frame belongs to this driver and is not in use by the controller.
        unsafe { core::ptr::copy_nonoverlapping(cbw.as_ptr(), phys_to_virt(self.cmd), cbw.len()) };
        let op = cb[0];
        self.bulk(x, false, self.cmd, 31, op, "comanda (CBW)").map_err(|_| BlockError::OutOfRange)?;
        // RO86-1: what the controller itself moved in the data stage (Err = the stage failed), for the verdict below.
        let mut moved = Ok(0);
        if len > 0 {
            // A stalled data stage still ends with a status block (BOT 1.0 §6.7.2, §6.7.3).
            moved = self.bulk(x, !out, data, len, op, if out { "date spre stick" } else { "date de la stick" }).map(|left| len - left);
        }
        let mut status = self.bulk(x, true, self.cmd + 64, 13, op, "stare (CSW)");
        if status == Err(CC_STALL) {
            status = self.bulk(x, true, self.cmd + 64, 13, op, "stare (CSW), a doua oara");
        }
        status.map_err(|_| BlockError::OutOfRange)?;
        // SAFETY: as above; the status (CSW) was written 64 bytes into the frame.
        let csw = unsafe { core::slice::from_raw_parts(phys_to_virt(self.cmd + 64), 13) };
        let valid = u32::from_le_bytes(csw[0..4].try_into().unwrap()) == CSW_SIGNATURE
            && u32::from_le_bytes(csw[4..8].try_into().unwrap()) == self.tag;
        if !valid {
            crate::warn!("usb: port {}: SCSI {:02x}: stare (CSW) invalida (semnatura sau eticheta gresita)", self.port, op);
            self.last_csw = None;
            return Err(BlockError::OutOfRange);
        }
        self.last_csw = Some(csw[12]);
        let residue = u32::from_le_bytes(csw[8..12].try_into().unwrap());
        match csw_verdict(op, csw[12], residue, len, moved) {
            Ok(None) => Ok(()),
            Ok(Some(why)) => {
                if !RESIDUE_NOTED.swap(true, core::sync::atomic::Ordering::Relaxed) {
                    crate::warn!("usb: port {}: SCSI {:02x}: {} (scris o singura data)", self.port, op, why);
                }
                Ok(())
            }
            Err(Some(why)) => {
                crate::warn!("usb: port {}: SCSI {:02x}: {}", self.port, op, why);
                Err(BlockError::OutOfRange)
            }
            Err(None) => Err(BlockError::OutOfRange),
        }
    }

    /// REQUEST SENSE (SPC): (sense key, ASC, ASCQ) of the last failed command; it also clears "unit attention".
    fn request_sense(&mut self, x: &mut Xhci) -> Option<[u8; 3]> {
        self.scsi(x, &[0x03, 0, 0, 0, 18, 0], 18, false).ok()?;
        let d = self.data(18);
        Some([d[2] & 0x0F, d[12], d[13]])
    }

    /// A CSW status and sense data in words, for the log.
    fn why(csw: Option<u8>, sense: Option<[u8; 3]>) -> alloc::string::String {
        let csw = match csw {
            Some(0) => "CSW 0 (reusit)",
            Some(1) => "CSW 1 (comanda esuata)",
            Some(2) => "CSW 2 (eroare de faza)",
            Some(_) => "CSW necunoscut",
            None => "fara CSW",
        };
        match sense {
            Some(k) => alloc::format!("{}, sense {:x}/{:02x}/{:02x}{}", csw, k[0], k[1], k[2], if k[0] == 6 { " (unit attention)" } else { "" }),
            None => alloc::format!("{}, fara sense", csw),
        }
    }

    /// The 64 KiB buffer of the big reads and writes, allocated the first time one is asked for; false = no 64 KiB
    /// contiguous memory (the caller falls back to 4 KiB per command and switches its variant off).
    fn ensure_big(&mut self, what: &str) -> bool {
        if self.big != 0 {
            return true;
        }
        match alloc_big() {
            Some(b) => {
                self.big = b;
                crate::info!("usb: port {}: buffer de 64 KiB pentru {} la 0x{:x}", self.port, what, b);
                true
            }
            None => {
                crate::warn!("usb: port {}: nu am 64 KiB contigui: raman la 4 KiB pe comanda ({})", self.port, what);
                false
            }
        }
    }

    fn data(&self, len: usize) -> &[u8] {
        // SAFETY: the data frame belongs to this driver; the last transfer finished.
        unsafe { core::slice::from_raw_parts(phys_to_virt(self.data), len) }
    }
}

/// Why `UsbDisk::start` gave no disk.
pub enum StartError {
    /// Medium Not Present (sense 2/3A) repeated: an empty card reader, not an error.
    NoMedium,
    /// Anything else (already logged as a warning).
    Failed,
}

impl UsbDisk {
    /// Configures `dev` (a Bulk-Only mass-storage device) and reads its size. `Err(NoMedium)` = the device answers
    /// but holds no medium (an empty card reader): not a failure, the caller only notes it.
    pub fn start(x: &mut Xhci, dev: &UsbDevice) -> Result<UsbDisk, StartError> {
        let mut no_medium = false;
        match Self::start_inner(x, dev, &mut no_medium) {
            Some(disk) => Ok(disk),
            None if no_medium => Err(StartError::NoMedium),
            None => Err(StartError::Failed),
        }
    }

    fn start_inner(x: &mut Xhci, dev: &UsbDevice, empty: &mut bool) -> Option<UsbDisk> {
        let port = dev.port;
        // SET_CONFIGURATION
        if let Err(c) = x.control_out(dev.slot, [0x00, 9, dev.config, 0, 0, 0, 0, 0]) {
            crate::warn!("usb: port {}: SET_CONFIGURATION {} a esuat (cod {}: {})", port, dev.config, c, cc_name(c));
            return None;
        }
        crate::info!("usb: port {}: SET_CONFIGURATION {} ok", port, dev.config);
        let (Some(ep_in), Some(ep_out)) = (dev.endpoint(BULK, true), dev.endpoint(BULK, false)) else {
            crate::warn!("usb: port {}: stick-ul nu are endpoint-uri bulk IN si OUT", port);
            return None;
        };
        let mut rings = x.configure_endpoints(dev, &[ep_in, ep_out])?;
        let (dci_out, ring_out) = rings.pop()?;
        let (dci_in, ring_in) = rings.pop()?;
        let mut bot = Bot {
            ctrl: dev.ctrl, slot: dev.slot, port, ep_in: ep_in.0, ep_out: ep_out.0, dci_in, dci_out, ring_in, ring_out,
            cmd: frame::alloc_frame()?, data: frame::alloc_frame()?, tag: 0, last_csw: None, big: 0, no_sync: false,
        };
        // INQUIRY; right after power-up a real stick may answer "command failed" (CSW 1, unit attention) until a
        // REQUEST SENSE clears it (SPC): up to 10 tries, 100 ms apart.
        let mut inquired = false;
        for attempt in 0..10 {
            if bot.scsi(x, &[0x12, 0, 0, 0, 36, 0], 36, false).is_ok() {
                inquired = true;
                break;
            }
            let csw = bot.last_csw;
            let sense = if csw == Some(1) { bot.request_sense(x) } else { None };
            crate::warn!("usb: port {}: INQUIRY, incercarea {}: {}", port, attempt + 1, Bot::why(csw, sense));
            crate::sched::sleep_ms(100);
        }
        if !inquired {
            crate::fs::note_failure("/usb", "stick-ul nu raspunde la INQUIRY (vezi log usb)");
            return None;
        }
        let inquiry = bot.data(36);
        let name = alloc::format!(
            "{} {}",
            core::str::from_utf8(&inquiry[8..16]).unwrap_or("?").trim(),
            core::str::from_utf8(&inquiry[16..32]).unwrap_or("?").trim()
        );
        // Real sticks often answer the first commands with "unit attention" or "becoming ready": each failure is
        // followed by REQUEST SENSE (which clears that state, SCSI SPC), then TEST UNIT READY / READ CAPACITY are
        // retried for up to ~3 s.
        let mut capacity = None;
        let mut last = alloc::string::String::new();
        let mut no_medium = 0; // consecutive "Medium Not Present" answers (sense 2/3A, SPC): a card reader without a card
        for attempt in 0..30 {
            let ready = bot.scsi(x, &[0x00, 0, 0, 0, 0, 0], 0, false).is_ok(); // TEST UNIT READY
            if ready && bot.scsi(x, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, false).is_ok() {
                capacity = Some(bot.data(8).to_vec());
                break;
            }
            let step = if ready { "READ CAPACITY" } else { "TEST UNIT READY" };
            let csw = bot.last_csw;
            let sense = bot.request_sense(x);
            no_medium = if sense.is_some_and(|k| k[0] == 2 && k[1] == 0x3A) { no_medium + 1 } else { 0 };
            if no_medium == 5 {
                crate::info!("usb: port {}: {} fara mediu (sense 2/3a, de ex. cititor de carduri gol): sar peste", port, name);
                *empty = true;
                return None;
            }
            last = alloc::format!("{}: {}", step, Bot::why(csw, sense));
            // "Medium Not Present" is the normal answer of an empty card reader: no warning while it repeats.
            if no_medium == 0 && (attempt < 3 || attempt % 10 == 9) {
                crate::warn!("usb: port {}: incercarea {}, {}", port, attempt + 1, last);
            }
            crate::sched::sleep_ms(if attempt < 5 { 20 } else { 100 });
        }
        let Some(c) = capacity else {
            let why = alloc::format!("stick-ul {} nu e gata ({})", name, last);
            crate::warn!("usb: {}", why);
            crate::fs::note_failure("/usb", &why);
            return None;
        };
        let last = u32::from_be_bytes(c[0..4].try_into().unwrap()) as u64;
        let block = u32::from_be_bytes(c[4..8].try_into().unwrap());
        if block as usize != SECTOR {
            crate::warn!("usb: stick cu blocuri de {} octeti, doar 512 sunt suportate", block);
            return None;
        }
        crate::info!("usb: stocare {} ({} MiB)", name, (last + 1) / 2048);
        Some(UsbDisk { bot: crate::sched::Mutex::new(bot), sectors: last + 1, model: name })
    }
}

impl BlockDevice for UsbDisk {
    fn sectors(&self) -> u64 {
        self.sectors
    }

    fn model(&self) -> alloc::string::String {
        self.model.clone()
    }

    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        if buf.len() % SECTOR != 0 {
            return Err(BlockError::BadBuffer);
        }
        let total = (buf.len() / SECTOR) as u64;
        if lba.checked_add(total).is_none_or(|e| e > self.sectors || e > u32::MAX as u64) {
            return Err(BlockError::OutOfRange);
        }
        let mut bot = self.bot.lock();
        if big_reads() && total > MAX_SECTORS as u64 && !bot.ensure_big("citire") {
            BIG_READS.store(false, core::sync::atomic::Ordering::Relaxed);
        }
        let (max, data) = if big_reads() && bot.big != 0 { (BIG_SECTORS, bot.big) } else { (MAX_SECTORS, bot.data) };
        let mut done = 0u64;
        while done < total {
            let n = ((total - done) as u32).min(max);
            let start = (lba + done) as u32;
            let s = start.to_be_bytes();
            let cmd = [0x28, 0, s[0], s[1], s[2], s[3], 0, (n >> 8) as u8, n as u8, 0]; // READ(10)
            super::with_controller(bot.ctrl, |x| bot.scsi_with(x, &cmd, n * SECTOR as u32, false, data))
                .ok_or(BlockError::OutOfRange)??;
            let bytes = n as usize * SECTOR;
            // SAFETY: `data` is this driver's buffer (one frame, or the 64 KiB block) and the transfer finished.
            let got = unsafe { core::slice::from_raw_parts(phys_to_virt(data), bytes) };
            buf[done as usize * SECTOR..done as usize * SECTOR + bytes].copy_from_slice(got);
            done += n as u64;
        }
        Ok(())
    }

    fn write(&self, lba: u64, buf: &[u8]) -> Result<(), BlockError> {
        if crate::acasa::guest() {
            return Err(BlockError::ReadOnly); // P6-TUF-81: the guest mode writes nowhere
        }
        #[cfg(feature = "qemu-test")]
        while TEST_HANG_WRITES.load(core::sync::atomic::Ordering::Relaxed) {
            crate::sched::sleep_ms(1000);
        }
        #[cfg(feature = "qemu-test")]
        if TEST_REFUSE_WRITES.load(core::sync::atomic::Ordering::Relaxed) {
            return Err(BlockError::ReadOnly);
        }
        if buf.len() % SECTOR != 0 {
            return Err(BlockError::BadBuffer);
        }
        let total = (buf.len() / SECTOR) as u64;
        if lba.checked_add(total).is_none_or(|e| e > self.sectors || e > u32::MAX as u64) {
            return Err(BlockError::OutOfRange);
        }
        let mut bot = self.bot.lock();
        // P6-740: 64 KiB per WRITE(10) with `usb scriere mare` (the buffer shared with the big reads, under this lock).
        if big_writes() && total > MAX_SECTORS as u64 && !bot.ensure_big("scriere") {
            BIG_WRITES.store(false, core::sync::atomic::Ordering::Relaxed);
        }
        let (max, data) = if big_writes() && bot.big != 0 { (BIG_SECTORS, bot.big) } else { (MAX_SECTORS, bot.data) };
        let mut done = 0u64;
        while done < total {
            let n = ((total - done) as u32).min(max);
            let bytes = n as usize * SECTOR;
            // SAFETY: `data` is this driver's buffer (one frame, or the 64 KiB block, at least `bytes` long); no transfer
            // is running on it (the stick's lock is held), so the controller does not read it now.
            let to = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(data), bytes) };
            to.copy_from_slice(&buf[done as usize * SECTOR..done as usize * SECTOR + bytes]);
            let s = ((lba + done) as u32).to_be_bytes();
            let cmd = [0x2A, 0, s[0], s[1], s[2], s[3], 0, (n >> 8) as u8, n as u8, 0]; // WRITE(10)
            let t0 = now_us();
            let r = super::with_controller(bot.ctrl, |x| {
                let r = bot.scsi_with(x, &cmd, n * SECTOR as u32, true, data);
                if r.is_err() {
                    // The reason goes to the log (P6-83); REQUEST SENSE also clears the stick's error state.
                    let csw = bot.last_csw;
                    let sense = if csw == Some(1) { bot.request_sense(x) } else { None };
                    crate::warn!("usb: port {}: WRITE(10) la sectorul {} ({} sectoare) refuzat: {}", bot.port, lba + done, n, Bot::why(csw, sense));
                }
                r
            });
            WRITE_TIME.add(now_us().saturating_sub(t0));
            r.ok_or(BlockError::OutOfRange)??;
            WRITE_BYTES.fetch_add(bytes as u64, core::sync::atomic::Ordering::Relaxed);
            done += n as u64;
        }
        Ok(())
    }

    /// SYNCHRONIZE CACHE(10) for the whole stick (SBC-3): writes held in the stick's memory go to its flash.
    /// P6-83 (C-113): many sticks do not have this command and answer ILLEGAL REQUEST (CSW 1, sense key 5); that is
    /// not a disk error — it is noted once and later syncs are skipped. "Unit attention" (key 6) gets one more try.
    /// Any other refusal is an error, with its reason in the log.
    fn flush(&self) -> Result<(), BlockError> {
        use core::sync::atomic::Ordering::Relaxed;
        let mut bot = self.bot.lock();
        if bot.no_sync {
            return Ok(());
        }
        #[allow(unused_mut)]
        let mut cmd = [0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        #[cfg(feature = "qemu-test")]
        if TEST_UNKNOWN_SYNC.load(Relaxed) {
            cmd[0] = 0xFF; // an opcode no device has (see `test_unknown_sync`)
        }
        let t0 = now_us();
        let r = super::with_controller(bot.ctrl, |x| {
            let mut last = None;
            for attempt in 0..2 {
                if bot.scsi(x, &cmd, 0, false).is_ok() {
                    return Ok(());
                }
                let csw = bot.last_csw;
                let sense = if csw == Some(1) { bot.request_sense(x) } else { None };
                let why = Bot::why(csw, sense);
                match sense {
                    Some([5, ..]) => {
                        bot.no_sync = true;
                        SYNC_REFUSED.store(true, Relaxed);
                        crate::warn!(
                            "usb: port {}: stick-ul nu are SYNCHRONIZE CACHE ({}): sincronizarea se sare de acum (scrierile s-au terminat deja cu succes)",
                            bot.port, why
                        );
                        return Ok(());
                    }
                    Some([6, ..]) if attempt == 0 => {
                        crate::warn!("usb: port {}: SYNCHRONIZE CACHE: {}: inca o incercare", bot.port, why);
                    }
                    _ => {
                        last = Some(why);
                        break;
                    }
                }
            }
            crate::warn!("usb: port {}: SYNCHRONIZE CACHE refuzat: {}", bot.port, last.as_deref().unwrap_or("unit attention de doua ori"));
            Err(BlockError::OutOfRange)
        });
        SYNC_TIME.add(now_us().saturating_sub(t0));
        r.ok_or(BlockError::OutOfRange)?
    }
}

/// RO86-1: the "stick's residue disagrees with the controller" line goes to the log once per boot, not per command.
static RESIDUE_NOTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// RO85-1 / RO86-1 (hub `echipa-25/e25-revizie-os/RUNDA-5.md`, trecerile 85 și 86): the verdict of one Bulk-Only command
/// from its CSW status, `dCSWDataResidue` (BOT 1.0 §5.2) and what the controller itself moved in the data stage (`moved`:
/// bytes, or `Err(code)` when the stage failed). `Ok(None)` = done whole; `Ok(Some(why))` = done whole by the
/// controller's count while the stick claims a residue (some sticks report it wrong: their data is whole, a log line);
/// `Err(None)` = failed (status != 0, the caller asks REQUEST SENSE as before); `Err(Some(why))` = CSW 0 on a READ(10) /
/// WRITE(10) whose data stage failed or moved fewer bytes than asked: a hole that nothing else would see. On the other
/// commands (REQUEST SENSE, INQUIRY: a shorter answer than the buffer) both counts are normal and stay `Ok(None)`.
pub fn csw_verdict(op: u8, status: u8, residue: u32, len: u32, moved: Result<u32, u32>) -> Result<Option<alloc::string::String>, Option<alloc::string::String>> {
    if status != 0 {
        return Err(None);
    }
    if op != 0x28 && op != 0x2A {
        return Ok(None);
    }
    let what = if op == 0x2A { "WRITE(10)" } else { "READ(10)" };
    match moved {
        Err(code) => Err(Some(alloc::format!(
            "{} cu stare reusita (CSW 0), dar etapa de date a cazut (cod {}: {}); tratat ca eroare (RO86-1)",
            what, code, cc_name(code)
        ))),
        Ok(m) if m < len => Err(Some(alloc::format!(
            "{} cu stare reusita (CSW 0), dar controlerul a mutat {} din {} octeti (rest spus de stick: {}); tratat ca eroare (RO85-1, RO86-1)",
            what, m, len, residue.min(len)
        ))),
        Ok(_) if residue != 0 => Ok(Some(alloc::format!(
            "{}: stick-ul spune {} din {} octeti nemutati (dCSWDataResidue), dar controlerul i-a mutat pe toti: datele sunt intregi, restul lui se ignora (RO86-1)",
            what, residue.min(len), len
        ))),
        Ok(_) => Ok(None),
    }
}

/// RO85-1: the verdict's cases, checked in the QEMU test `usb-disk` (QEMU's stick always answers whole, so a residue
/// cannot be made there).
#[cfg(feature = "test-usbdisk")]
pub fn self_test_csw_verdict() {
    assert!(matches!(csw_verdict(0x2A, 0, 0, 65536, Ok(65536)), Ok(None)), "RO85-1: WRITE(10) intreg");
    assert!(matches!(csw_verdict(0x2A, 0, 4096, 65536, Ok(61440)), Err(Some(_))), "RO85-1: WRITE(10) cu rest");
    assert!(matches!(csw_verdict(0x28, 0, 512, 4096, Ok(3584)), Err(Some(_))), "RO85-1: READ(10) cu rest");
    assert!(matches!(csw_verdict(0x28, 0, 0, 4096, Ok(0)), Err(Some(_))), "RO86-1: READ(10) scurt la controler, rest 0 la stick");
    assert!(matches!(csw_verdict(0x28, 0, 0, 4096, Err(4)), Err(Some(_))), "RO86-1: etapa de date cazuta, CSW 0");
    assert!(matches!(csw_verdict(0x28, 0, 512, 4096, Ok(4096)), Ok(Some(_))), "RO86-1: rest gresit al stick-ului, date intregi");
    assert!(matches!(csw_verdict(0x03, 0, 4, 18, Ok(14)), Ok(None)), "RO85-1: REQUEST SENSE cu rest e firesc");
    assert!(matches!(csw_verdict(0x12, 0, 0x20, 36, Ok(4)), Ok(None)), "RO85-1: INQUIRY cu rest e firesc");
    assert!(matches!(csw_verdict(0x2A, 1, 0, 65536, Ok(0)), Err(None)), "RO85-1: stare 1 = esec ca inainte");
}
