//! Limine boot protocol requests. Limine fills in the responses before jumping to `kmain`.

use limine::BaseRevision;
use limine::request::{
    ExecutableFileRequest, FramebufferRequest, HhdmRequest, MemoryMapRequest, ModuleRequest, RequestsEndMarker,
    RequestsStartMarker, RsdpRequest, SmbiosRequest,
};

/// Highest base revision supported by the `limine` crate (0.5.0).
#[used]
#[unsafe(link_section = ".requests")]
pub static BASE_REVISION: BaseRevision = BaseRevision::new();

/// Linear framebuffer set up by the firmware/bootloader.
#[used]
#[unsafe(link_section = ".requests")]
pub static FRAMEBUFFER: FramebufferRequest = FramebufferRequest::new();

/// Physical memory map.
#[used]
#[unsafe(link_section = ".requests")]
pub static MEMORY_MAP: MemoryMapRequest = MemoryMapRequest::new();

/// Offset of the higher-half direct map (all physical memory mapped at `phys + offset`).
#[used]
#[unsafe(link_section = ".requests")]
pub static HHDM: HhdmRequest = HhdmRequest::new();

/// ACPI root pointer.
#[used]
#[unsafe(link_section = ".requests")]
pub static RSDP: RsdpRequest = RsdpRequest::new();

/// SMBIOS entry points (P6-85, C-116: the computer's model in `hw`).
#[used]
#[unsafe(link_section = ".requests")]
pub static SMBIOS: SmbiosRequest = SmbiosRequest::new();

/// Files Limine loads next to the kernel (`module_path` in limine.conf): the user programs.
#[used]
#[unsafe(link_section = ".requests")]
pub static MODULES: ModuleRequest = ModuleRequest::new();

/// The kernel file itself: tells where the system was started from (CD, disk/USB stick, network).
#[used]
#[unsafe(link_section = ".requests")]
pub static EXECUTABLE_FILE: ExecutableFileRequest = ExecutableFileRequest::new();

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Medium {
    Unknown,
    Cd,
    Disk,
    Network,
}

static MEDIUM: crate::sched::Mutex<Medium> = crate::sched::Mutex::new(Medium::Unknown);

/// Where the kernel was loaded from (known after `collect_files`).
#[allow(dead_code)] // used by the self-tests now, by the shell later
pub fn medium() -> Medium {
    *MEDIUM.lock()
}

/// P6-551: the partition the kernel was loaded from, as Limine names it (identifiers of the partition table only).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BootPart {
    /// The unique GUID of a GPT partition, as stored in the table.
    Gpt([u8; 16]),
    /// The disk signature of an MBR and the partition's number (1, 2, ...).
    Mbr(u32, u32),
}

/// P6-553: the kernel is the one kept in `boot/vechi/` (the starter of the own disk chose it: `pornitor/`).
static KEPT_COPY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn from_kept_copy() -> bool {
    KEPT_COPY.load(core::sync::atomic::Ordering::Relaxed)
}

static PART: crate::sched::Mutex<Option<BootPart>> = crate::sched::Mutex::new(None);

/// The partition the OS was started from, when Limine could name it (known after `collect_files`).
pub fn partition() -> Option<BootPart> {
    *PART.lock()
}

/// One file loaded by Limine. The data stays valid forever (Limine's "executable and modules" memory is
/// never reclaimed); the name is copied, because the response itself is in reclaimable memory.
pub struct BootFile {
    pub name: alloc::string::String,
    pub data: &'static [u8],
}

static FILES: crate::sched::Mutex<alloc::vec::Vec<BootFile>> = crate::sched::Mutex::new(alloc::vec::Vec::new());

/// Copies the module list from Limine's response. Must run after the heap is ready and before
/// `mem::reclaim_bootloader`.
pub fn collect_files() {
    if let Some(r) = EXECUTABLE_FILE.get_response() {
        use limine::file::MediaType;
        let m = match r.file().media_type() {
            MediaType::OPTICAL => Medium::Cd,
            MediaType::TFTP => Medium::Network,
            _ => Medium::Disk, // "generic": a hard disk, an SSD or a USB stick
        };
        *MEDIUM.lock() = m;
        let name = match m {
            Medium::Cd => "CD",
            Medium::Network => "retea",
            _ => "disc (hard disk, SSD sau stick USB)",
        };
        crate::info!("boot: pornit de pe {}", name);
        if m == Medium::Disk {
            let f = r.file();
            if f.path().to_str().is_ok_and(|p| p.to_ascii_lowercase().contains("boot/vechi/")) {
                KEPT_COPY.store(true, core::sync::atomic::Ordering::Relaxed);
                crate::warn!("boot: pornita copia pastrata (boot/vechi/), nu versiunea din boot/");
            }
            *PART.lock() = match (f.gpt_partition_id(), f.mbr_disk_id(), f.partition_idx()) {
                (Some(u), _, _) => {
                    let mut g = [0u8; 16];
                    g[0..4].copy_from_slice(&u.a.to_le_bytes());
                    g[4..6].copy_from_slice(&u.b.to_le_bytes());
                    g[6..8].copy_from_slice(&u.c.to_le_bytes());
                    g[8..16].copy_from_slice(&u.d);
                    Some(BootPart::Gpt(g))
                }
                (None, Some(disk), Some(n)) => Some(BootPart::Mbr(disk.get(), n.get())),
                _ => None,
            };
        }
        // P6-TUF-81: `cyber.musafir` on the kernel command line = the guest mode, before any disk is mounted.
        if crate::acasa::asked_at_boot(r.file().string().to_str().unwrap_or("")) {
            crate::acasa::enter_guest("cyber.musafir la pornire");
        }
    }
    #[cfg(feature = "test-musafir")]
    crate::acasa::enter_guest("testul musafir");
    let Some(response) = MODULES.get_response() else {
        crate::info!("boot: niciun fisier incarcat de Limine");
        return;
    };
    let mut files = FILES.lock();
    for f in response.modules() {
        let path = f.path().to_str().unwrap_or("?");
        let name = path.rsplit('/').next().unwrap_or(path);
        // SAFETY: Limine loaded `size` bytes at `addr` (an HHDM address) in memory that is never reused.
        let data = unsafe { core::slice::from_raw_parts(f.addr(), f.size() as usize) };
        files.push(BootFile { name: alloc::string::String::from(name), data });
    }
    crate::info!("boot: {} fisiere de la Limine", files.len());
}

/// Data of the boot file called `name`.
#[allow(dead_code)] // used by the self-tests now, by ramfs (P2-07)
pub fn file(name: &str) -> Option<&'static [u8]> {
    FILES.lock().iter().find(|f| f.name == name).map(|f| f.data)
}

#[used]
#[unsafe(link_section = ".requests_start_marker")]
static _REQUESTS_START: RequestsStartMarker = RequestsStartMarker::new();

#[used]
#[unsafe(link_section = ".requests_end_marker")]
static _REQUESTS_END: RequestsEndMarker = RequestsEndMarker::new();
