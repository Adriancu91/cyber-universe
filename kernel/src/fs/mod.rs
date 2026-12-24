//! Files: the VFS layer (vfs.rs), the in-memory root file system (ramfs.rs) and the initrd reader (tar.rs).
//! The functions here take absolute paths and work on whatever file system is mounted there.

pub mod bucati;
pub mod fat32;
pub mod part;
pub mod pregatire;
pub mod ramfs;
pub mod tar;
pub mod vfs;

pub use vfs::{FsError, Kind};
use alloc::{boxed::Box, format, string::String, vec, vec::Vec};

/// Mounts an empty ramfs at `/` and fills it from the `initrd.tar` boot file, if there is one.
pub fn init() {
    if vfs::mount("/", Box::new(ramfs::RamFs::new())).is_err() {
        crate::error!("fs: nu pot monta radacina");
        return;
    }
    let Some(archive) = crate::boot::file("initrd.tar") else {
        crate::warn!("fs: initrd.tar lipseste, radacina e goala");
        return;
    };
    let mut bytes = 0;
    let result = tar::for_each(archive, |e| {
        let path = format!("/{}", e.name);
        let ok = if e.is_dir {
            create_dirs(&path)
        } else {
            let parent = path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
            create_dirs(if parent.is_empty() { "/" } else { parent })
                .and_then(|_| create(&path, Kind::File))
                .and_then(|_| write(&path, 0, e.data).map(|_| ()))
        };
        match ok {
            Ok(()) => bytes += e.data.len(),
            Err(err) => crate::warn!("fs: {} din initrd: {}", path, err.message()),
        }
    });
    match result {
        Ok(n) => crate::info!("fs: radacina din initrd: {} intrari, {} KiB", n, bytes / 1024),
        Err(msg) => crate::error!("fs: initrd stricat: {}", msg),
    }
    if let Some(image) = crate::boot::file("disk.img") {
        mount_disk(alloc::boxed::Box::new(crate::block::MemDisk::new(image)), "/disk");
    }
}

/// Why mounting failed, per mount point (shown by `hw`): (mount point, reason).
static FAILURES: crate::sched::Mutex<alloc::vec::Vec<(String, String)>> = crate::sched::Mutex::new(alloc::vec::Vec::new());

/// Remembers why `at` could not be mounted.
pub fn note_failure(at: &str, why: &str) {
    let mut f = FAILURES.lock();
    f.retain(|(a, _)| a != at);
    f.push((String::from(at), String::from(why)));
}

/// The reason `at` is not mounted, if one was noted.
pub fn failure(at: &str) -> Option<String> {
    FAILURES.lock().iter().find(|(a, _)| a == at).map(|(_, w)| w.clone())
}

/// Finds the FAT partition of `dev` and mounts it at `at` (writable only if it has `fat32::WRITE_MARKER`).
pub fn mount_disk(dev: Box<dyn crate::block::BlockDevice>, at: &str) -> bool {
    match open_fat(dev, at) {
        Some((fat, p)) => mount_fat(fat, p, at),
        None => false,
    }
}

/// The FAT file system of `dev` (failures are logged and noted for `at`).
fn open_fat(dev: Box<dyn crate::block::BlockDevice>, at: &str) -> Option<(fat32::Fat32, part::Found)> {
    let Some(p) = part::find_fat(dev.as_ref()) else {
        crate::warn!("fs: disc fara partitie FAT ({})", at);
        note_failure(at, "nicio partitie FAT (nici GPT, nici MBR, nici fara tabela)");
        return None;
    };
    match fat32::Fat32::new(Box::new(crate::block::Partition::new(dev, p.start, p.sectors))) {
        Ok(f) => Some((f, p)),
        Err(msg) => {
            crate::warn!("fs: partitia {} de la sectorul {}: {}", p.table, p.start, msg);
            note_failure(at, &alloc::format!("partitia {} de la sectorul {}: {}", p.table, p.start, msg));
            None
        }
    }
}

/// Mounts at `at` the disk the OS started from, out of `disks` (P6-15, the workstation has a card reader and
/// several sticks): the first one with both `cyber.rw` and `VERSIUNE` in its root (what a Release stick has),
/// otherwise the first one with a FAT file system.
pub fn mount_best(disks: Vec<Box<dyn crate::block::BlockDevice>>, at: &str) -> bool {
    use alloc::sync::Arc;
    use crate::block::{BlockDevice, Shared};
    let total = disks.len();
    // P6-TUF-29: every stick goes into the disk list of the Disks app, with the partition the OS opened.
    let mut opened: Vec<(fat32::Fat32, part::Found)> = Vec::new();
    let mut indexes: Vec<usize> = Vec::new();
    for d in disks {
        let dev: Arc<dyn BlockDevice> = Arc::from(d);
        let index = crate::block::register("usb", dev.clone(), Vec::new());
        let entries = part::list(dev.as_ref());
        match open_fat(Box::new(Shared(dev.clone())), at) {
            Some((f, p)) => {
                crate::block::set_parts(index, part_rows(dev.as_ref(), &entries, &[(p.start, f.writable())]));
                opened.push((f, p));
                indexes.push(index);
            }
            None => crate::block::set_parts(index, part_rows(dev.as_ref(), &entries, &[])),
        }
    }
    if opened.is_empty() {
        return false;
    }
    use vfs::FileSystem as _;
    let has = |f: &fat32::Fat32, name: &str| f.kind(&[name]).is_ok();
    let pick = opened.iter().position(|(f, _)| has(f, fat32::WRITE_MARKER) && has(f, "VERSIUNE"));
    if total > 1 {
        match pick {
            Some(i) => crate::info!("fs: {}: aleg discul {} din {} (are cyber.rw si VERSIUNE)", at, i + 1, total),
            None => crate::info!("fs: {}: niciun disc cu cyber.rw si VERSIUNE, aleg primul din {}", at, total),
        }
    }
    let (fat, p) = opened.swap_remove(pick.unwrap_or(0));
    let index = indexes.swap_remove(pick.unwrap_or(0));
    let start = p.start;
    let ok = mount_fat(fat, p, at);
    if ok {
        crate::block::set_mounted(index, start, at);
    }
    // C-74: the test stick (written as an image) has no room for the NVIDIA firmware, so Adrian keeps both sticks in:
    // the first other disk that has the firmware folder is mounted read-only at `<at>2` (e.g. /usb2).
    if let Some(i) = opened.iter().position(|(f, _)| f.kind(&FIRMWARE_DIR).is_ok_and(|k| k == Kind::Dir)) {
        let (mut fat, p) = opened.swap_remove(i);
        let index = indexes.swap_remove(i);
        let start = p.start;
        fat.set_read_only();
        let second = alloc::format!("{}2", at);
        if mount_fat(fat, p, &second) {
            crate::block::set_mounted(index, start, &second);
            crate::info!("fs: {}: al doilea stick, cu dosarul firmware/nvidia/ga102/gsp (doar citire)", second);
        }
    }
    ok
}

/// P6-100 (C-148 point 5): set when `/disk` is a partition of the computer's own disk (AHCI/NVMe) marked `cyber.rw`: the
/// gpu journal and the Kronos model then go there before the stick.
static OWN_RW: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Whether `/disk` is the computer's own disk with a partition marked `cyber.rw` (P6-100).
pub fn own_disk_writable() -> bool {
    OWN_RW.load(core::sync::atomic::Ordering::Relaxed)
}

/// P6-100: the computer's own disks (`(name, disk)`, NVMe first, then SATA). Every partition goes into the disk inventory
/// (`block::inventory`, reads only). Unless something is already mounted at `at` (the test image), mounts there the first
/// FAT partition marked `cyber.rw` on any of them; without one, as before P6-100: the first FAT partition of the first
/// disk that has one (read only). Nothing is written to a disk here.
/// P6-551 (C-203, the OS on the SSD): of several marked partitions, one that holds an OS (`VERSIUNE` in its root, or the
/// one this boot came from) is `/disk` only when no marked partition without one exists: the data partition wins. The
/// partition this boot came from, if it is on one of these disks, is kept for `mount_boot`.
pub fn mount_own(disks: Vec<(&'static str, Box<dyn crate::block::BlockDevice>)>, at: &str) {
    use alloc::sync::Arc;
    use crate::block::{BlockDevice, Partition, Shared};
    let busy = kind(at).is_ok();
    use vfs::FileSystem as _;
    let boot = crate::boot::partition();
    let mut found: Vec<OwnPart> = Vec::new();
    for (name, dev) in disks {
        let dev: Arc<dyn BlockDevice> = Arc::from(dev);
        let index = crate::block::register(name, dev.clone(), Vec::new());
        let entries = part::list(dev.as_ref());
        let mut rw_at: Vec<(u64, bool)> = Vec::new();
        let boot_start = boot.and_then(|b| part::find_boot(dev.as_ref(), &b));
        for c in part::fat_candidates(dev.as_ref()) {
            let Ok(fat) = fat32::Fat32::new(Box::new(Partition::new(Box::new(Shared(dev.clone())), c.start, c.sectors))) else {
                continue;
            };
            rw_at.push((c.start, fat.writable()));
            let number = entries.iter().find(|e| e.start == c.start).map(|e| e.number).unwrap_or(0);
            let booted = boot_start == Some(c.start);
            let system = booted || fat.kind(&["VERSIUNE"]).is_ok();
            found.push(OwnPart { fat, at: c, name, number, index, booted, system });
        }
        crate::block::set_parts(index, part_rows(dev.as_ref(), &entries, &rw_at));
        if entries.is_empty() {
            let what = match rw_at.first() {
                Some((_, true)) => "FAT fara tabela de partitii, cu cyber.rw",
                Some((_, false)) => "FAT fara tabela de partitii, fara cyber.rw",
                None => "nicio tabela de partitii inteleasa",
            };
            crate::block::note(format!("  {}: {}", name, what));
        }
        for e in &entries {
            let content = part::content(dev.as_ref(), e.start);
            let marker = match rw_at.iter().find(|(s, _)| *s == e.start) {
                Some((_, true)) => ", are cyber.rw",
                Some((_, false)) => ", fara cyber.rw",
                None => "",
            };
            crate::block::note(format!(
                "  {} partitia {} ({}, {}): de la sectorul {}, {} MiB, {}{}",
                name,
                e.number,
                e.table,
                e.kind,
                e.start,
                e.sectors / 2048,
                content,
                marker
            ));
        }
    }
    let boot_at = found.iter().position(|p| p.booted);
    if busy {
        *BOOT.lock() = boot_at.map(|i| BootFrom::Apart(found.swap_remove(i)));
        return;
    }
    let pick = found
        .iter()
        .position(|p| p.fat.writable() && !p.system)
        .or_else(|| found.iter().position(|p| p.fat.writable() && p.booted))
        .or_else(|| found.iter().position(|p| p.fat.writable()))
        .or(if found.is_empty() { None } else { Some(0) });
    let Some(pick) = pick else {
        note_failure(at, "niciun disc propriu cu o partitie FAT");
        return;
    };
    if let Some(i) = boot_at.filter(|&i| i != pick) {
        let moved = found.len() - 1; // `swap_remove` puts the last one in the hole
        *BOOT.lock() = Some(BootFrom::Apart(found.swap_remove(i)));
        mount_data(found.swap_remove(if pick == moved { i } else { pick }), at);
        return;
    }
    let same = boot_at.is_some();
    if mount_data(found.swap_remove(pick), at) && same {
        *BOOT.lock() = Some(BootFrom::Same(String::from(at)));
    }
}

/// One FAT partition of an own disk, opened by `mount_own`.
struct OwnPart {
    fat: fat32::Fat32,
    at: part::Found,
    /// The controller ("nvme", "sata"), the partition's number, the disk's index in block's list.
    name: &'static str,
    number: usize,
    index: usize,
    /// The partition this boot came from.
    booted: bool,
    /// It holds an OS: `booted`, or `VERSIUNE` in its root.
    system: bool,
}

/// Mounts `p` as the computer's own disk.
fn mount_data(p: OwnPart, at: &str) -> bool {
    let own = p.fat.writable();
    if own {
        crate::info!("fs: {}: partitia {} ({}) de pe {} are cyber.rw: discul propriu, scriere permisa", at, p.number, p.at.table, p.name);
    }
    let start = p.at.start;
    if !mount_fat(p.fat, p.at, at) {
        return false;
    }
    crate::block::set_mounted(p.index, start, at);
    OWN_RW.store(own, core::sync::atomic::Ordering::Relaxed);
    crate::block::note(format!(
        "montat la {}: {} partitia {}{}",
        at,
        p.name,
        p.number,
        if own { " (cyber.rw: jurnalul gpu si modelul Kronos de aici)" } else { " (doar citire)" }
    ));
    true
}

/// P6-551: the partition of an own disk this boot came from, between `mount_own` and `mount_boot`.
enum BootFrom {
    /// It is already mounted there (one partition for the OS and the data).
    Same(String),
    /// Opened, not mounted yet.
    Apart(OwnPart),
}

static BOOT: crate::sched::Mutex<Option<BootFrom>> = crate::sched::Mutex::new(None);
static FROM_OWN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-551: whether the OS started from the computer's own disk (`/usb` is then that partition, not a stick).
pub fn started_from_own_disk() -> bool {
    FROM_OWN.load(core::sync::atomic::Ordering::Relaxed)
}

/// P6-569: where the stick's file or folder `path` (`/usb/…`) is now. Started from the own disk, `/usb` is that disk and
/// the stick is `/usb2`: what is missing on the disk is taken from the stick, as the board's firmware is.
pub fn on_stick(path: &str) -> String {
    if started_from_own_disk() && kind(path).is_err() {
        if let Some(rest) = path.strip_prefix("/usb/") {
            let other = alloc::format!("/usb2/{}", rest);
            if kind(&other).is_ok() {
                return other;
            }
        }
    }
    String::from(path)
}

/// P6-551 (C-203, PLAN-OS 3.6): the OS started from the computer's own disk: the partition it started from is `at`
/// (`/usb`), the place where the version, the update's marker, the settings, the keys and the lists are. False = it did
/// not (the stick is `/usb`, as before). `sticks`: a stick that carries the same partition identifier (one is a raw copy
/// of the other, so nobody can tell which one Limine read) keeps `/usb` for the stick.
pub fn mount_boot(sticks: &[Box<dyn crate::block::BlockDevice>], at: &str) -> bool {
    let Some(from) = BOOT.lock().take() else { return false };
    if crate::boot::partition().is_some_and(|b| sticks.iter().any(|s| part::find_boot(s.as_ref(), &b).is_some())) {
        crate::warn!("fs: stick-ul si discul propriu au aceeasi partitie de pornire (unul e copia celuilalt): {} ramane stick-ul", at);
        return false;
    }
    let ok = match from {
        BootFrom::Same(disk) => create_dirs(at).is_ok() && vfs::mount_again(&disk, at).is_ok(),
        BootFrom::Apart(p) => {
            let (start, index, rw) = (p.at.start, p.index, p.fat.writable());
            if !rw {
                crate::warn!("fs: partitia de pornire de pe {} nu are cyber.rw: actualizarea si revenirea nu pot scrie", p.name);
            }
            let ok = mount_fat(p.fat, p.at, at);
            if ok {
                crate::block::set_mounted(index, start, at);
            }
            ok
        }
    };
    if ok {
        FROM_OWN.store(true, core::sync::atomic::Ordering::Relaxed);
        crate::info!("fs: {}: OS-ul e pornit de pe discul propriu; versiunea, setarile si listele sunt de pe el, nu de pe stick", at);
    }
    ok
}

/// P6-551: the sticks found when the OS started from its own disk: one of them (the one with the firmware folder, else
/// the Release stick, else the first) at `at` (`/usb2`), only for reading: the rescue stick stays as it is.
pub fn mount_rescue(sticks: Vec<Box<dyn crate::block::BlockDevice>>, at: &str) {
    use vfs::FileSystem as _;
    let mut opened: Vec<(fat32::Fat32, part::Found, usize)> = Vec::new();
    for d in sticks {
        let dev: alloc::sync::Arc<dyn crate::block::BlockDevice> = alloc::sync::Arc::from(d);
        let index = crate::block::register("usb", dev.clone(), Vec::new());
        let entries = part::list(dev.as_ref());
        let fat = open_fat(Box::new(crate::block::Shared(dev.clone())), at);
        let rw: Vec<(u64, bool)> = fat.iter().map(|(f, p)| (p.start, f.writable())).collect();
        crate::block::set_parts(index, part_rows(dev.as_ref(), &entries, &rw));
        opened.extend(fat.map(|(f, p)| (f, p, index)));
    }
    let firmware = opened.iter().position(|(f, ..)| f.kind(&FIRMWARE_DIR).is_ok_and(|k| k == Kind::Dir));
    let release = || opened.iter().position(|(f, ..)| f.kind(&["VERSIUNE"]).is_ok());
    let Some(i) = firmware.or_else(release).or(if opened.is_empty() { None } else { Some(0) }) else { return };
    let (mut fat, p, index) = opened.swap_remove(i);
    let start = p.start;
    fat.set_read_only();
    if mount_fat(fat, p, at) {
        crate::block::set_mounted(index, start, at);
        crate::info!("fs: {}: stick-ul, doar citire (OS-ul merge de pe discul propriu)", at);
    }
}

/// P6-TUF-29: the partitions of a disk for the Disks app: every entry of its table, or (no table) the whole disk when the
/// OS opened a FAT file system on it. `rw_at`: (start, has cyber.rw) of the FAT partitions the OS opened.
fn part_rows(dev: &dyn crate::block::BlockDevice, entries: &[part::Entry], rw_at: &[(u64, bool)]) -> Vec<crate::block::PartRow> {
    use crate::block::PartRow;
    let writable = |start: u64| rw_at.iter().find(|(s, _)| *s == start).map(|(_, w)| *w);
    if entries.is_empty() {
        return rw_at
            .first()
            .map(|&(start, w)| PartRow {
                number: 0,
                table: "fara tabela",
                kind: String::from("tot discul"),
                start,
                sectors: dev.sectors().saturating_sub(start),
                content: "FAT",
                writable: Some(w),
                mounted: String::new(),
            })
            .into_iter()
            .collect();
    }
    entries
        .iter()
        .map(|e| PartRow {
            number: e.number,
            table: e.table,
            kind: e.kind.clone(),
            start: e.start,
            sectors: e.sectors,
            content: part::content(dev, e.start),
            writable: writable(e.start),
            mounted: String::new(),
        })
        .collect()
}

/// C-74: the folder of the NVIDIA GSP files on a stick (`nvidia_ga104::firmware::STICK_DIR` without `/usb/`).
const FIRMWARE_DIR: [&str; 4] = ["firmware", "nvidia", "ga102", "gsp"];

fn mount_fat(fat: fat32::Fat32, p: part::Found, at: &str) -> bool {
    let rw = match (fat.writable(), crate::acasa::guest()) {
        (true, false) => " (scriere permisa)",
        (true, true) => " (are cyber.rw, dar modul musafir nu scrie)",
        _ => "",
    };
    let ok = create_dirs(at).is_ok() && vfs::mount(at, Box::new(fat)).is_ok();
    if ok {
        crate::info!("fs: FAT32 ({}, {} MiB) montat la {}{}", p.table, p.sectors * 512 / (1024 * 1024), at, rw);
    }
    ok
}

/// Creates `path` and every missing directory above it.
pub fn create_dirs(path: &str) -> Result<(), FsError> {
    let mut current = String::new();
    for c in vfs::components(path)? {
        current.push('/');
        current.push_str(c);
        match create(&current, Kind::Dir) {
            Ok(()) | Err(FsError::AlreadyExists) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[allow(dead_code)] // used by the self-tests now, by the shell (P2-09)
pub fn kind(path: &str) -> Result<Kind, FsError> {
    vfs::with_fs(path, |fs, p| fs.kind(p))
}

#[allow(dead_code)] // used by the self-tests now, by the shell and file syscalls (P2-08, P2-09)
pub fn size(path: &str) -> Result<u64, FsError> {
    vfs::with_fs(path, |fs, p| fs.size(p))
}

#[allow(dead_code)] // used by file syscalls (P2-08)
pub fn read(path: &str, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
    vfs::with_fs(path, |fs, p| fs.read(p, offset, buf))
}

/// The whole content of the file at `path`.
#[allow(dead_code)] // used by the self-tests now, by the shell and the program loader (P2-08, P2-09)
pub fn read_all(path: &str) -> Result<Vec<u8>, FsError> {
    vfs::with_fs(path, |fs, p| {
        let mut data = vec![0u8; fs.size(p)? as usize];
        if fs.kind(p)? == Kind::Dir {
            return Err(FsError::IsADirectory);
        }
        let n = fs.read(p, 0, &mut data)?;
        data.truncate(n);
        Ok(data)
    })
}

pub fn write(path: &str, offset: u64, data: &[u8]) -> Result<usize, FsError> {
    crate::acasa::check(path)?;
    vfs::with_fs(path, |fs, p| fs.write(p, offset, data))
}

pub fn create(path: &str, kind: Kind) -> Result<(), FsError> {
    crate::acasa::check(path)?;
    vfs::with_fs(path, |fs, p| fs.create(p, kind))
}

#[allow(dead_code)] // used by the self-tests now, by the shell (P2-09)
pub fn list(path: &str) -> Result<Vec<(String, Kind)>, FsError> {
    vfs::with_fs(path, |fs, p| fs.list(p))
}

#[allow(dead_code)] // used by the self-tests now, by the shell (P2-09)
pub fn remove(path: &str) -> Result<(), FsError> {
    crate::acasa::check(path)?;
    vfs::with_fs(path, |fs, p| fs.remove(p))
}

/// P6-TUF-86: makes a file exactly `len` bytes long.
pub fn truncate(path: &str, len: u64) -> Result<(), FsError> {
    crate::acasa::check(path)?;
    vfs::with_fs(path, |fs, p| fs.truncate(p, len))
}

/// Renames a file (both paths on the same file system; used by /bin/actualizeaza, P6-08).
pub fn rename(from: &str, to: &str) -> Result<(), FsError> {
    crate::acasa::check(from)?;
    crate::acasa::check(to)?;
    vfs::with_fs2(from, to, |fs, a, b| fs.rename(a, b))
}

/// Z9-1 (e25-revizie-os): removes only the name `name` when it and `other` are one file under two names (a rename cut in
/// the middle); returns whether it did.
pub fn drop_name_if_shared(name: &str, other: &str) -> Result<bool, FsError> {
    crate::acasa::check(name)?;
    crate::acasa::check(other)?;
    vfs::with_fs2(name, other, |fs, a, b| fs.drop_name_if_shared(a, b))
}

/// P6-TUF-14: (total bytes, free bytes) of the volume that holds `path`; `None` when it has no fixed size.
pub fn space(path: &str) -> Result<Option<(u64, u64)>, FsError> {
    vfs::with_fs(path, |fs, _| Ok(fs.space()))
}

/// Writes out the cache of the disk that holds `path`.
pub fn flush(path: &str) -> Result<(), FsError> {
    vfs::with_fs(path, |fs, _| fs.flush())
}

/// P6-146 (C-158 point 7): flushes every mounted disk before a restart; returns one line for the log.
pub fn flush_all() -> String {
    match vfs::flush_all() {
        None => String::from("golirea discurilor: sarita (tabelul discurilor e ocupat)"),
        Some(r) => {
            let bad: Vec<String> = r
                .iter()
                .filter_map(|(at, x)| match x {
                    None => Some(format!("{} (o scriere sau o citire e in curs)", at)), // P6-512: only this one is skipped
                    Some(Ok(())) => None,
                    Some(Err(e)) => Some(format!("{} ({})", at, e.message())),
                })
                .collect();
            if bad.is_empty() {
                format!("golirea discurilor: {} sisteme de fisiere golite", r.len())
            } else {
                format!("golirea discurilor: {} golite, refuzate: {}", r.len() - bad.len(), bad.join(", "))
            }
        }
    }
}
