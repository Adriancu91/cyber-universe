//! The OS's own first program on its own disk (P6-553, C-203 point 4; PLAN-OS 3.6): `EFI/BOOT/BOOTX64.EFI`. It starts one
//! of the two copies of the OS kept there and nothing else:
//!
//! - the one in `boot/`, through `EFI/cyber/limine.efi`;
//! - the one before it, in `boot/vechi/`, which has its own `limine.efi` and `limine.conf`.
//!
//! Without the trial marker of an update (`boot/incercare.txt`) it hands over at once and writes nothing. With it, it
//! writes down which copy it starts (`boot/pornitor.txt`) *before* starting it, so a version that never gets as far as
//! reading the disk is found out at the next start (`cyber_pornitor::choose`). It also sets a clock: a loader that stops
//! with an error waits for a key for ever, so after `LIMIT_S` seconds the computer restarts. The clock belongs to the
//! firmware and dies when the kernel takes over the machine: a kernel that hangs later needs the power button once.
//!
//! It never renames or removes anything: the old kernel puts its own files back (`kernel/src/revenire.rs`). On any
//! error it does what the disk did before it existed: starts the copy in `boot/`.
//!
//! Sources: UEFI 2.10 §4 (tables), §7.1 (events and timers), §7.4 (images), §9 (loaded image), §10 (device paths),
//! §13.4–13.5 (files); Limine CONFIG.md (the configuration next to the program comes first). Our own code.
#![no_std]
#![no_main]

use core::ffi::c_void;
use core::ptr::null_mut;
use cyber_pornitor::{Found, RECORD, Slot, choose, starts_os};

type Handle = *mut c_void;
type Status = usize;

/// A copy that has not taken over the machine in this time has failed (45 MB from a SATA disk take about a second).
const LIMIT_S: u64 = 120;

const MARKER: &str = "\\boot\\incercare.txt";
const RECORD_FILE: &str = "\\boot\\pornitor.txt";
const CONF: &str = "\\boot\\limine\\limine.conf";
const NOW: [&str; 4] = ["\\EFI\\cyber\\limine.efi", CONF, "\\boot\\kernel", "\\boot\\initrd.tar"];
const OLD: [&str; 4] = ["\\boot\\vechi\\limine.efi", "\\boot\\vechi\\limine.conf", "\\boot\\vechi\\kernel", "\\boot\\vechi\\initrd.tar"];

const READ: u64 = 1;
const WRITE: u64 = 2;
const CREATE: u64 = 1 << 63;
const EVT_TIMER_SIGNAL: u32 = 0x8000_0200;
const TPL_CALLBACK: usize = 8;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const LOADED_IMAGE: Guid = Guid(0x5B1B_31A1, 0x9562, 0x11d2, [0x8E, 0x3F, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B]);
const FILE_SYSTEM: Guid = Guid(0x964e_5b22, 0x6459, 0x11d2, [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);
const DEVICE_PATH: Guid = Guid(0x0957_6e91, 0x6d3f, 0x11d2, [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);

#[repr(C)]
pub struct SystemTable {
    header: [u64; 3],
    vendor: *const u16,
    revision: u32,
    con_in: [usize; 2],
    con_out_handle: Handle,
    con_out: *mut TextOut,
    std_err: [usize; 2],
    runtime: *mut Runtime,
    boot: *mut Boot,
}

#[repr(C)]
struct TextOut {
    reset: usize,
    output: unsafe extern "efiapi" fn(*mut TextOut, *const u16) -> Status,
}

#[repr(C)]
struct Runtime {
    header: [u64; 3],
    unused: [usize; 10],
    reset: unsafe extern "efiapi" fn(u32, Status, usize, *const c_void),
}

#[repr(C)]
struct Boot {
    header: [u64; 3],
    memory: [usize; 7], // RaiseTPL .. FreePool
    create_event: unsafe extern "efiapi" fn(u32, usize, unsafe extern "efiapi" fn(Handle, *mut c_void), *mut c_void, *mut Handle) -> Status,
    set_timer: unsafe extern "efiapi" fn(Handle, u32, u64) -> Status,
    events: [usize; 3], // WaitForEvent, SignalEvent, CloseEvent
    check_event: usize,
    install: [usize; 3],
    handle_protocol: unsafe extern "efiapi" fn(Handle, *const Guid, *mut *mut c_void) -> Status,
    locate: [usize; 5], // reserved, RegisterProtocolNotify, LocateHandle, LocateDevicePath, InstallConfigurationTable
    load_image: unsafe extern "efiapi" fn(u8, Handle, *const u8, *const c_void, usize, *mut Handle) -> Status,
    start_image: unsafe extern "efiapi" fn(Handle, *mut usize, *mut *mut u16) -> Status,
}

// The offsets the specification gives (64-bit), so a slip in the tables above does not compile.
const _: () = {
    assert!(core::mem::offset_of!(SystemTable, con_out) == 64);
    assert!(core::mem::offset_of!(SystemTable, runtime) == 88);
    assert!(core::mem::offset_of!(SystemTable, boot) == 96);
    assert!(core::mem::offset_of!(Runtime, reset) == 104);
    assert!(core::mem::offset_of!(Boot, create_event) == 80);
    assert!(core::mem::offset_of!(Boot, handle_protocol) == 152);
    assert!(core::mem::offset_of!(Boot, load_image) == 200);
    assert!(core::mem::offset_of!(Boot, start_image) == 208);
    assert!(core::mem::offset_of!(LoadedImage, device) == 24);
    assert!(core::mem::offset_of!(File, flush) == 80);
};

#[repr(C)]
struct LoadedImage {
    revision: u32,
    parent: Handle,
    system: *mut SystemTable,
    device: Handle,
}

#[repr(C)]
struct FileSystem {
    revision: u64,
    open_volume: unsafe extern "efiapi" fn(*mut FileSystem, *mut *mut File) -> Status,
}

#[repr(C)]
struct File {
    revision: u64,
    open: unsafe extern "efiapi" fn(*mut File, *mut *mut File, *const u16, u64, u64) -> Status,
    close: unsafe extern "efiapi" fn(*mut File) -> Status,
    delete: usize,
    read: unsafe extern "efiapi" fn(*mut File, *mut usize, *mut u8) -> Status,
    write: unsafe extern "efiapi" fn(*mut File, *mut usize, *const u8) -> Status,
    position: [usize; 2],
    info: [usize; 2],
    flush: unsafe extern "efiapi" fn(*mut File) -> Status,
}

/// `text` as the firmware wants it: 16-bit characters with a zero at the end (all our texts are short ASCII).
fn wide(text: &str) -> [u16; 128] {
    let mut out = [0u16; 128];
    for (o, b) in out[..127].iter_mut().zip(text.bytes()) {
        *o = b as u16;
    }
    out
}

/// A file of the partition this program was started from; closed when dropped.
struct Open(*mut File);

impl Open {
    fn new(root: &Open, path: &str, mode: u64) -> Option<Open> {
        let mut f = null_mut();
        // SAFETY: `root.0` is an open directory of the firmware; the name ends with a zero; `f` outlives the call.
        let s = unsafe { ((*root.0).open)(root.0, &mut f, wide(path).as_ptr(), mode, 0) };
        (s == 0 && !f.is_null()).then(|| Open(f)) // lazy: an `Open` closes its file when dropped
    }

    /// The beginning of the file, as much as fits.
    fn read<'a>(&self, buf: &'a mut [u8]) -> Option<&'a [u8]> {
        let mut at = 0;
        while at < buf.len() {
            let mut n = buf.len() - at;
            // SAFETY: an open file; the firmware writes at most `n` bytes, all inside `buf`.
            if unsafe { ((*self.0).read)(self.0, &mut n, buf[at..].as_mut_ptr()) } != 0 {
                return None;
            }
            if n == 0 {
                break;
            }
            at += n;
        }
        Some(&buf[..at])
    }

    fn write(&self, data: &[u8]) -> bool {
        let mut n = data.len();
        // SAFETY: an open file; the firmware reads `n` bytes of `data`.
        unsafe { ((*self.0).write)(self.0, &mut n, data.as_ptr()) == 0 && n == data.len() && ((*self.0).flush)(self.0) == 0 }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: open until here, not used after.
        unsafe { ((*self.0).close)(self.0) };
    }
}

fn read<'a>(root: &Open, path: &str, buf: &'a mut [u8]) -> Option<&'a [u8]> {
    Open::new(root, path, READ)?.read(buf)
}

/// Every file of a copy is there and not empty.
fn whole(root: &Open, files: &[&str]) -> bool {
    files.iter().all(|f| read(root, f, &mut [0u8; 4]).is_some_and(|d| !d.is_empty()))
}

fn record(root: &Open, data: &[u8; RECORD]) -> bool {
    let written = Open::new(root, RECORD_FILE, READ | WRITE | CREATE).is_some_and(|f| f.write(data));
    written && read(root, RECORD_FILE, &mut [0u8; RECORD]) == Some(&data[..])
}

fn say(st: *mut SystemTable, text: &str) {
    // SAFETY: the firmware's console lives as long as its boot services; the text ends with a zero.
    unsafe {
        let out = (*st).con_out;
        if !out.is_null() {
            ((*out).output)(out, wide(text).as_ptr());
            ((*out).output)(out, wide("\r\n").as_ptr());
        }
    }
}

/// The clock ran out: the copy that was started never took over the machine.
unsafe extern "efiapi" fn restart(_event: Handle, st: *mut c_void) {
    let st = st as *mut SystemTable;
    say(st, "pornitor: versiunea pornita nu a preluat calculatorul; repornesc");
    // SAFETY: the timer only fires while the boot services exist, so the tables are there; a cold reset.
    unsafe { ((*(*st).runtime).reset)(0, 0, 0, core::ptr::null()) }
}

fn set_clock(st: *mut SystemTable) {
    let mut event = null_mut();
    // SAFETY: boot services are up; `restart` and the system table outlive this program's own code (it waits in
    // `start_image`, so it stays in memory). 1 = relative; the unit is 100 ns.
    unsafe {
        let b = (*st).boot;
        if ((*b).create_event)(EVT_TIMER_SIGNAL, TPL_CALLBACK, restart, st as *mut c_void, &mut event) == 0 {
            ((*b).set_timer)(event, 1, LIMIT_S * 10_000_000);
        }
    }
}

fn protocol<T>(st: *mut SystemTable, handle: Handle, id: &Guid) -> Option<*mut T> {
    let mut p = null_mut();
    // SAFETY: boot services are up; `p` receives an interface of the firmware, of the kind `id` names.
    let s = unsafe { ((*(*st).boot).handle_protocol)(handle, id, &mut p) };
    (s == 0 && !p.is_null()).then_some(p as *mut T)
}

/// Loads `path` from `device` and runs it; comes back only when that failed.
fn start(st: *mut SystemTable, me: Handle, device: Handle, path: &str) {
    let Some(dp) = protocol::<u8>(st, device, &DEVICE_PATH) else { return };
    // The device's path without its end node, then a file node (type 4, subtype 4), then the end node.
    let mut full = [0u8; 1024];
    let mut len = 0;
    // SAFETY: a device path is a row of nodes, each with its length in bytes 2..4, closed by one of type 0x7f.
    unsafe {
        while *dp.add(len) != 0x7f {
            let n = u16::from_le_bytes([*dp.add(len + 2), *dp.add(len + 3)]) as usize;
            if n < 4 || len + n > 700 {
                return;
            }
            core::ptr::copy_nonoverlapping(dp.add(len), full.as_mut_ptr().add(len), n);
            len += n;
        }
    }
    let node = 4 + 2 * (path.len() + 1);
    full[len..len + 4].copy_from_slice(&[4, 4, node as u8, (node >> 8) as u8]);
    for (i, b) in path.bytes().enumerate() {
        full[len + 4 + 2 * i] = b;
    }
    full[len + node..len + node + 4].copy_from_slice(&[0x7f, 0xff, 4, 0]);
    let mut image = null_mut();
    // SAFETY: boot services are up; the path above is well formed and outlives both calls.
    unsafe {
        let b = (*st).boot;
        if ((*b).load_image)(0, me, full.as_ptr(), core::ptr::null(), 0, &mut image) == 0 {
            ((*b).start_image)(image, null_mut(), null_mut());
        }
    }
}

#[unsafe(no_mangle)]
pub extern "efiapi" fn efi_main(me: Handle, st: *mut SystemTable) -> Status {
    const NOT_FOUND: Status = 1 << 63 | 14;
    let Some(image) = protocol::<LoadedImage>(st, me, &LOADED_IMAGE) else { return NOT_FOUND };
    // SAFETY: the firmware's description of this program, alive while it runs.
    let device = unsafe { (*image).device };
    let mut copy = Slot::Now;
    if let Some(root) = root(st, device) {
        let (mut m, mut r, mut c) = ([0u8; 256], [0u8; RECORD], [0u8; 1024]);
        let (choice, count) = choose(&Found {
            marker: read(&root, MARKER, &mut m),
            record: read(&root, RECORD_FILE, &mut r),
            old_whole: whole(&root, &OLD),
            now_whole: whole(&root, &NOW),
            os_default: read(&root, CONF, &mut c).is_none_or(starts_os),
        });
        copy = choice;
        if let Some(data) = count {
            // Without the record the next start would not know about this one: no clock either, else a loader that
            // stops would be started again and again.
            if record(&root, &data) {
                set_clock(st);
            } else {
                say(st, "pornitor: nu pot scrie boot/pornitor.txt");
            }
        }
        match (copy, count.is_some()) {
            (Slot::Old, _) => say(st, "pornitor: versiunea noua nu a pornit; pornesc versiunea veche"),
            (Slot::Now, true) => say(st, "pornitor: versiune noua, in incercare"),
            _ => {}
        }
    }
    let (first, second) = if copy == Slot::Old { (OLD[0], NOW[0]) } else { (NOW[0], OLD[0]) };
    start(st, me, device, first);
    start(st, me, device, second); // the first one is not a program the firmware can load
    say(st, "pornitor: niciun Limine nu porneste de pe disc");
    NOT_FOUND // the firmware goes on to the next thing it can start (the stick, Windows)
}

fn root(st: *mut SystemTable, device: Handle) -> Option<Open> {
    let fs = protocol::<FileSystem>(st, device, &FILE_SYSTEM)?;
    let mut f = null_mut();
    // SAFETY: the firmware's file system of the partition this program was read from.
    let s = unsafe { ((*fs).open_volume)(fs, &mut f) };
    (s == 0 && !f.is_null()).then(|| Open(f)) // lazy: an `Open` closes its file when dropped
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
