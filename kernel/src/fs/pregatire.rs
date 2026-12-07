//! P6-365 (C-184, Adrian 5 Dec 21:08, "varianta 2"): `pregateste-disc` — turns ONE new, empty partition of the
//! computer's own disk (the workstation's NVMe SSD) into the OS's data partition: FAT32 + the file `cyber.rw`.
//!
//! Only a GPT partition that is all of:
//! (a) of type "basic data" and holds no file system we recognise (no NTFS, FAT, exFAT, ReFS, BitLocker signature in its
//!     first sectors or NTFS's backup boot sector in its last one; no boot signature 55 AA in its first sector),
//! (b) at least 90 GiB (C-184, 6 Dec 05:54: the partition is "100 GB" = ~93 GiB; and below 2 TiB, the limit of FAT32 with 512-byte sectors),
//! (c) not EFI / recovery / Microsoft reserved (follows from (a)) and not marked "required by the platform",
//! (d) confirmed by a person with a code shown on screen (`pregateste-disc <disc> <partitie>` shows it,
//!     `pregateste-disc <disc> <partitie> <cod>` formats). The command is on none of the white lists (auto list, hub,
//!     panel), so only someone typing at the computer can run it.
//!
//! Nothing outside that partition is written (every write goes through `block::Partition`, which refuses sectors past its
//! end); the partition table is not touched. The layout follows Microsoft's public FAT specification ("Microsoft
//! Extensible Firmware Initiative FAT32 File System Specification", v1.03): 32 KiB clusters above 32 GiB, 32 reserved
//! sectors, 2 FATs, FSInfo in sector 1, the backup boot sector in sector 6. The boot sector is written LAST, so a format
//! cut by a power loss does not look like a valid file system.
//!
//! After it: at the next start `/disk` is this partition (the rule of P6-100: the first FAT partition marked `cyber.rw`).

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use crate::block::{BlockDevice, Partition, Shared, SECTOR};
use crate::fs::part;

/// (b): at least 90 GiB (a "100 GB" partition made by Windows is ~93 GiB).
pub const MIN_SECTORS: u64 = 90 * 1024 * 1024 * 1024 / SECTOR as u64;
/// FAT32 with 512-byte sectors: the total sector count is a 32-bit field.
pub const MAX_SECTORS: u64 = u32::MAX as u64;
/// 32 KiB clusters (Microsoft's table for volumes above 32 GiB).
const SEC_PER_CLUS: u64 = 64;
const RESERVED: u64 = 32;
const NUM_FATS: u64 = 2;
/// The label of the new volume (11 characters, padded with spaces).
const LABEL: &[u8; 11] = b"CYBERDATE  ";
/// How long a shown code stays valid.
const CODE_SECONDS: u64 = 300;
/// Sectors per write while clearing the FATs (64 KiB).
const CHUNK: u64 = 128;

/// One partition of an own disk and what the checks say about it.
pub struct Look {
    pub disk: usize,
    pub disk_name: &'static str,
    pub number: usize,
    pub start: u64,
    pub sectors: u64,
    pub kind: String,
    /// `Ok(())` = may be prepared; `Err(why)` in Romanian.
    pub verdict: Result<(), String>,
    /// Whether its first 16 sectors are all zero (shown, not required).
    pub zeros: bool,
}

/// A code shown by `pregateste-disc <disc> <partitie>`, waiting for its confirmation.
struct Pending {
    disk: usize,
    start: u64,
    sectors: u64,
    code: u32,
    until: u64,
}

static PENDING: crate::sched::Mutex<Option<Pending>> = crate::sched::Mutex::new(None);

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// (a): the file system signature found at the start (or, for NTFS, at the end) of a partition; `None` = none we know.
pub fn signature(dev: &dyn BlockDevice, start: u64, sectors: u64) -> Result<Option<&'static str>, String> {
    let mut first = vec![0u8; 16 * SECTOR];
    dev.read(start, &mut first).map_err(|_| String::from("primele sectoare nu se pot citi"))?;
    let s0 = &first[..SECTOR];
    let oem = &s0[3..11];
    let found = if oem == b"NTFS    " {
        Some("NTFS")
    } else if oem == b"EXFAT   " {
        Some("exFAT")
    } else if oem == b"-FVE-FS-" {
        Some("BitLocker")
    } else if &s0[3..7] == b"ReFS" {
        Some("ReFS")
    } else if part::is_fat_boot_sector(s0) || &s0[82..90] == b"FAT32   " || &s0[54..59] == b"FAT12" || &s0[54..59] == b"FAT16" {
        Some("FAT")
    } else if &s0[0..8] == b"EFI PART" || &first[SECTOR..SECTOR + 8] == b"EFI PART" {
        Some("o tabela GPT in interior")
    } else if s0[510] == 0x55 && s0[511] == 0xAA {
        Some("un sector de pornire (55 AA)")
    } else {
        None
    };
    if found.is_some() {
        return Ok(found);
    }
    // NTFS keeps a copy of its boot sector in the partition's last sector.
    let mut last = [0u8; SECTOR];
    dev.read(start + sectors - 1, &mut last).map_err(|_| String::from("ultimul sector nu se poate citi"))?;
    if &last[3..11] == b"NTFS    " {
        return Ok(Some("NTFS (copia de la sfarsit)"));
    }
    Ok(None)
}

/// Whether the first 16 sectors of a partition are all zero.
fn zeros(dev: &dyn BlockDevice, start: u64) -> bool {
    let mut first = vec![0u8; 16 * SECTOR];
    dev.read(start, &mut first).is_ok() && first.iter().all(|&b| b == 0)
}

/// The GPT attribute "required by the platform" (bit 0) of partition `number` (1-based), from the table itself.
fn platform_required(dev: &dyn BlockDevice, number: usize) -> bool {
    let mut header = [0u8; SECTOR];
    if dev.read(1, &mut header).is_err() || &header[0..8] != b"EFI PART" {
        return true;
    }
    let lba = u64::from_le_bytes(header[72..80].try_into().unwrap_or([0; 8]));
    let size = u32_at(&header, 84) as u64;
    if !(128..=SECTOR as u64).contains(&size) || SECTOR as u64 % size != 0 || number == 0 {
        return true;
    }
    let i = number as u64 - 1;
    let per = SECTOR as u64 / size;
    let mut s = [0u8; SECTOR];
    if dev.read(lba + i / per, &mut s).is_err() {
        return true;
    }
    let e = &s[((i % per) * size) as usize..];
    e[48] & 1 != 0
}

/// Checks (a)–(c) for one partition table entry.
fn judge(dev: &dyn BlockDevice, e: &part::Entry) -> Result<(), String> {
    if e.table != "GPT" {
        return Err(format!("tabela {}, nu GPT", e.table));
    }
    if !e.kind.starts_with("date de baza") {
        return Err(format!("tipul e {} (doar \"date de baza\")", e.kind));
    }
    if e.start + e.sectors > dev.sectors() {
        return Err(String::from("trece de sfarsitul discului"));
    }
    if let Some(fs) = signature(dev, e.start, e.sectors)? {
        return Err(format!("are deja {} — NU o ating", fs));
    }
    if e.sectors < MIN_SECTORS {
        return Err(format!("{}, sub 90 GiB", size_text(e.sectors)));
    }
    if e.sectors > MAX_SECTORS {
        return Err(String::from("peste 2 TiB (FAT32 nu poate)"));
    }
    if platform_required(dev, e.number) {
        return Err(String::from("marcata \"ceruta de platforma\" in GPT"));
    }
    Ok(())
}

/// The own disks (NVMe, SATA) the OS registered at start-up; never sticks.
fn own_disks() -> Vec<(usize, &'static str, Arc<dyn BlockDevice>)> {
    crate::block::devices().into_iter().filter(|(_, n, _)| *n == "nvme" || *n == "sata").collect()
}

/// Every partition of every own disk, judged.
pub fn look() -> Vec<Look> {
    let mut out = Vec::new();
    for (disk, name, dev) in own_disks() {
        for e in part::list(dev.as_ref()) {
            let verdict = judge(dev.as_ref(), &e);
            let z = zeros(dev.as_ref(), e.start);
            out.push(Look { disk, disk_name: name, number: e.number, start: e.start, sectors: e.sectors, kind: e.kind, verdict, zeros: z });
        }
    }
    out
}

fn size_text(sectors: u64) -> String {
    let mib = sectors / 2048;
    if mib >= 1024 {
        format!("{}.{} GiB", mib / 1024, (mib % 1024) * 10 / 1024)
    } else {
        format!("{} MiB", mib)
    }
}

fn find(disk: usize, number: usize) -> Result<(Arc<dyn BlockDevice>, Look), String> {
    let dev = own_disks().into_iter().find(|(d, _, _)| *d == disk).map(|(_, _, dev)| dev)
        .ok_or_else(|| format!("nu exista discul propriu {} (vezi `pregateste-disc`)", disk))?;
    let l = look().into_iter().find(|l| l.disk == disk && l.number == number)
        .ok_or_else(|| format!("discul {} nu are partitia {}", disk, number))?;
    Ok((dev, l))
}

/// `pregateste-disc [<disc> <partitie> [<cod>]]`; returns the rows to print.
pub fn command(args: &[&str]) -> Vec<String> {
    let mut rows = Vec::new();
    let parse = |s: &str| s.parse::<usize>().ok();
    match args {
        [] => {
            rows.push(String::from("pregateste-disc: partitiile discurilor proprii (nimic scris):"));
            let all = look();
            if all.is_empty() {
                rows.push(String::from("  niciun disc propriu cu tabela de partitii"));
            }
            for l in &all {
                let v = match &l.verdict {
                    Ok(()) => String::from("SE POATE PREGATI"),
                    Err(why) => format!("nu: {}", why),
                };
                rows.push(format!(
                    "  disc {} ({}) partitia {}: {}, {}, de la sectorul {}{} — {}",
                    l.disk, l.disk_name, l.number, l.kind, size_text(l.sectors), l.start,
                    if l.zeros { ", inceputul gol" } else { "" }, v
                ));
            }
            rows.push(String::from("  urmatorul pas: pregateste-disc <disc> <partitie>  (arata un cod; nimic scris)"));
        }
        [d, p] => match (parse(d), parse(p)) {
            (Some(d), Some(p)) => match find(d, p) {
                Err(why) => rows.push(format!("pregateste-disc: refuzat: {}", why)),
                Ok((_, l)) => match l.verdict {
                    Err(why) => rows.push(format!("pregateste-disc: refuzat: disc {} partitia {}: {}", d, p, why)),
                    Ok(()) => {
                        let mut b = [0u8; 4];
                        crate::random::fill(&mut b);
                        let code = 100_000 + u32::from_le_bytes(b) % 900_000;
                        let until = crate::arch::x86_64::apic::ticks() + CODE_SECONDS * crate::arch::x86_64::apic::HZ;
                        *PENDING.lock() = Some(Pending { disk: d, start: l.start, sectors: l.sectors, code, until });
                        rows.push(format!(
                            "pregateste-disc: disc {} ({}) partitia {}: {}, de la sectorul {} — TOT ce e pe ea se pierde.",
                            d, l.disk_name, p, size_text(l.sectors), l.start
                        ));
                        rows.push(format!("  ca sa confirmi, scrie in 5 minute:  pregateste-disc {} {} {}", d, p, code));
                        #[cfg(feature = "test-pregatire")]
                        crate::serial_println!("test: pregatire: codul {}", code);
                    }
                },
            },
            _ => rows.push(String::from(USAGE)),
        },
        [d, p, c] => match (parse(d), parse(p), c.parse::<u32>().ok()) {
            (Some(d), Some(p), Some(c)) => rows.extend(confirm(d, p, c)),
            _ => rows.push(String::from(USAGE)),
        },
        _ => rows.push(String::from(USAGE)),
    }
    rows
}

const USAGE: &str = "folosire: pregateste-disc  (lista) | pregateste-disc <disc> <partitie>  (arata codul) | pregateste-disc <disc> <partitie> <cod>  (formateaza FAT32 + cyber.rw)";

fn confirm(d: usize, p: usize, code: u32) -> Vec<String> {
    let mut rows = Vec::new();
    // The code is used once, right or wrong.
    let pending = PENDING.lock().take();
    let Some(w) = pending else {
        rows.push(String::from("pregateste-disc: refuzat: niciun cod cerut (intai `pregateste-disc <disc> <partitie>`); nimic scris"));
        return rows;
    };
    let now = crate::arch::x86_64::apic::ticks();
    let (dev, l) = match find(d, p) {
        Ok(x) => x,
        Err(why) => {
            rows.push(format!("pregateste-disc: refuzat: {}; nimic scris", why));
            return rows;
        }
    };
    if w.code != code || w.disk != d || w.start != l.start || w.sectors != l.sectors {
        rows.push(String::from("pregateste-disc: refuzat: codul nu se potriveste cu partitia; nimic scris (cere alt cod)"));
        return rows;
    }
    if now > w.until {
        rows.push(String::from("pregateste-disc: refuzat: codul a expirat (5 minute); nimic scris (cere alt cod)"));
        return rows;
    }
    // Checked again right before writing.
    if let Err(why) = &l.verdict {
        rows.push(format!("pregateste-disc: refuzat: {}; nimic scris", why));
        return rows;
    }
    rows.extend(write(d, p, dev, &l));
    rows
}

/// Formats the judged partition `l` (number `p`) of own disk `d`: FAT32 + `cyber.rw`, then opens it to check.
fn write(d: usize, p: usize, dev: Arc<dyn BlockDevice>, l: &Look) -> Vec<String> {
    let mut rows = Vec::new();
    let target = Partition::new(alloc::boxed::Box::new(Shared(dev.clone())), l.start, l.sectors);
    let mut serial = [0u8; 4];
    crate::random::fill(&mut serial);
    match format_fat32(&target, l.start, u32::from_le_bytes(serial)) {
        Err(why) => rows.push(format!("pregateste-disc: ESUAT la scriere: {} (partitia poate fi pe jumatate scrisa; doar ea)", why)),
        Ok(clusters) => {
            let check = crate::fs::fat32::Fat32::new(alloc::boxed::Box::new(Partition::new(
                alloc::boxed::Box::new(Shared(dev)), l.start, l.sectors,
            )));
            match check {
                Ok(f) if f.writable() => {
                    rows.push(format!(
                        "pregateste-disc: GATA: disc {} partitia {} = FAT32 \"CYBERDATE\", {} clustere de 32 KiB, cu cyber.rw.",
                        d, p, clusters
                    ));
                    rows.push(String::from("  reporneste calculatorul in OS: /disk va fi partitia noua (stick-ul ramane pentru pornire si versiuni)."));
                }
                Ok(_) => rows.push(String::from("pregateste-disc: ESUAT: FAT32 scris, dar cyber.rw nu se vede")),
                Err(why) => rows.push(format!("pregateste-disc: ESUAT: FAT32 scris, dar nu se deschide: {}", why)),
            }
        }
    }
    rows
}

/// P6-400 (C-188): the one own disk named by its size in sectors and its kind. Only `sata`: the NVMe disk (Windows on
/// the workstation) is never chosen from afar, whatever the line says. `disks` = (number, kind, sectors).
pub fn pick(disks: &[(usize, &str, u64)], sectors: u64, kind: &str) -> Result<usize, String> {
    match kind {
        "sata" => {}
        "nvme" => return Err(String::from("discul NVMe (cu Windows) nu se pregateste niciodata de la distanta")),
        other => return Err(format!("tipul discului `{}` nu e acceptat (doar `sata`)", other)),
    }
    let found: Vec<usize> = disks.iter().filter(|(_, n, s)| *n == "sata" && *s == sectors).map(|(d, _, _)| *d).collect();
    match found.as_slice() {
        [d] => Ok(*d),
        [] => {
            let seen: Vec<String> = disks.iter().map(|(d, n, s)| format!("disc {} {} {} sectoare", d, n, s)).collect();
            Err(format!(
                "niciun disc SATA cu {} sectoare (discurile proprii: {})",
                sectors,
                if seen.is_empty() { String::from("niciunul") } else { seen.join(", ") }
            ))
        }
        many => Err(format!("{} discuri SATA cu {} sectoare: nu aleg singur", many.len(), sectors)),
    }
}

/// The partition table of own disk `disk`, one row per partition (sizes and types only, no serials).
fn table_rows(disk: usize) -> Vec<String> {
    let mut rows: Vec<String> = look()
        .into_iter()
        .filter(|l| l.disk == disk)
        .map(|l| format!("    partitia {}: {}, {}, de la sectorul {}", l.number, l.kind, size_text(l.sectors), l.start))
        .collect();
    if rows.is_empty() {
        rows.push(String::from("    (nicio partitie)"));
    }
    rows
}

/// P6-400 (C-188): `pregateste-disc-semnat <sectoare> sata <partitie>`, AFTER its gate (signature, number, `permite-disc`)
/// passed in `shell/agentplaca.rs`. The same checks (a)–(c) as by hand, plus: exactly one SATA disk of that size, never
/// NVMe. The table before and after in the rows. `Ok` = formatted, `Err` = refused or failed (rows say why).
pub fn remote(sectors: u64, kind: &str, number: usize) -> Result<Vec<String>, Vec<String>> {
    let mut rows = Vec::new();
    let disks: Vec<(usize, &str, u64)> = own_disks().into_iter().map(|(d, n, dev)| (d, n, dev.sectors())).collect();
    let d = match pick(&disks, sectors, kind) {
        Ok(d) => d,
        Err(why) => {
            rows.push(format!("pregateste-disc-semnat: refuzat: {}; nimic scris", why));
            return Err(rows);
        }
    };
    let (dev, l) = match find(d, number) {
        Ok(x) => x,
        Err(why) => {
            rows.push(format!("pregateste-disc-semnat: refuzat: {}; nimic scris", why));
            return Err(rows);
        }
    };
    rows.push(format!("pregateste-disc-semnat: disc {} ({}, {} sectoare), tabela INAINTE:", d, l.disk_name, sectors));
    rows.extend(table_rows(d));
    if let Err(why) = &l.verdict {
        rows.push(format!("pregateste-disc-semnat: refuzat: partitia {}: {}; nimic scris", number, why));
        return Err(rows);
    }
    rows.push(format!(
        "pregateste-disc-semnat: partitia {}: {}, de la sectorul {} — se formateaza FAT32 + cyber.rw",
        number, size_text(l.sectors), l.start
    ));
    let done = write(d, number, dev, &l);
    let ok = done.iter().any(|r| r.starts_with("pregateste-disc: GATA"));
    rows.extend(done);
    rows.push(format!("pregateste-disc-semnat: tabela DUPA (disc {}):", d));
    rows.extend(table_rows(d));
    if ok {
        Ok(rows)
    } else {
        Err(rows)
    }
}

#[cfg(feature = "test-pregatire-semnat")]
pub fn pick_self_test() -> bool {
    let k = 468_862_128u64;
    let one = [(0usize, "nvme", 1_000_215_216u64), (1, "sata", k)];
    let two = [(0usize, "sata", k), (1, "sata", k)];
    let ok = pick(&one, k, "sata") == Ok(1)
        && pick(&one, 1_000_215_216, "nvme").is_err_and(|w| w.contains("NVMe"))
        && pick(&one, 1_000_215_216, "sata").is_err_and(|w| w.contains("niciun disc SATA"))
        && pick(&one, k + 1, "sata").is_err_and(|w| w.contains("niciun disc SATA"))
        && pick(&two, k, "sata").is_err_and(|w| w.contains("2 discuri SATA"))
        && pick(&one, k, "usb").is_err_and(|w| w.contains("nu e acceptat"));
    crate::serial_println!("test: pregatire-semnat: alegerea discului (unul, NVMe, marime gresita, doua potriviri, alt tip): {}", ok);
    ok
}

/// Microsoft FAT specification §3.5: the FAT size in sectors for FAT32.
pub fn fat_size(total: u64) -> u64 {
    let tmp1 = total - RESERVED;
    let tmp2 = (256 * SEC_PER_CLUS + NUM_FATS) / 2;
    tmp1.div_ceil(tmp2)
}

/// The boot sector (also written as the backup at sector 6).
fn boot_sector(total: u64, hidden: u64, fat_sz: u64, serial: u32) -> [u8; SECTOR] {
    let mut b = [0u8; SECTOR];
    b[0..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    b[3..11].copy_from_slice(b"MSWIN4.1");
    b[11..13].copy_from_slice(&(SECTOR as u16).to_le_bytes());
    b[13] = SEC_PER_CLUS as u8;
    b[14..16].copy_from_slice(&(RESERVED as u16).to_le_bytes());
    b[16] = NUM_FATS as u8;
    // root entries 0, total16 0 (FAT32)
    b[21] = 0xF8; // fixed disk
    b[24..26].copy_from_slice(&63u16.to_le_bytes()); // sectors per track (unused)
    b[26..28].copy_from_slice(&255u16.to_le_bytes()); // heads (unused)
    b[28..32].copy_from_slice(&(hidden.min(u32::MAX as u64) as u32).to_le_bytes());
    b[32..36].copy_from_slice(&(total as u32).to_le_bytes());
    b[36..40].copy_from_slice(&(fat_sz as u32).to_le_bytes());
    // ext flags 0 (both FATs mirrored), version 0
    b[44..48].copy_from_slice(&2u32.to_le_bytes()); // root cluster
    b[48..50].copy_from_slice(&1u16.to_le_bytes()); // FSInfo
    b[50..52].copy_from_slice(&6u16.to_le_bytes()); // backup boot sector
    b[64] = 0x80; // drive number
    b[66] = 0x29; // extended boot signature
    b[67..71].copy_from_slice(&serial.to_le_bytes());
    b[71..82].copy_from_slice(LABEL);
    b[82..90].copy_from_slice(b"FAT32   ");
    b[510] = 0x55;
    b[511] = 0xAA;
    b
}

fn fsinfo(free: u32, next: u32) -> [u8; SECTOR] {
    let mut s = [0u8; SECTOR];
    s[0..4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
    s[484..488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
    s[488..492].copy_from_slice(&free.to_le_bytes());
    s[492..496].copy_from_slice(&next.to_le_bytes());
    s[508..512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    s
}

/// A short directory entry (name 8.3, attributes, first cluster, size).
fn dir_entry(name: &[u8; 11], attr: u8, cluster: u32, size: u32) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[0..11].copy_from_slice(name);
    e[11] = attr;
    e[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
    e[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    e[28..32].copy_from_slice(&size.to_le_bytes());
    // 1 Jan 2026 00:00 as creation / write date (the OS has no clock source it trusts here).
    let date: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;
    e[16..18].copy_from_slice(&date.to_le_bytes());
    e[18..20].copy_from_slice(&date.to_le_bytes());
    e[24..26].copy_from_slice(&date.to_le_bytes());
    e
}

/// What `cyber.rw` holds.
const MARKER_TEXT: &[u8] = b"scriere permisa (pregateste-disc, C-184)\n";

/// Writes an empty FAT32 file system with the volume label and `cyber.rw` over the whole of `dev` (a partition starting
/// at sector `hidden` of its disk). Returns the number of data clusters.
pub fn format_fat32(dev: &dyn BlockDevice, hidden: u64, serial: u32) -> Result<u64, String> {
    let total = dev.sectors();
    if !(MIN_SECTORS..=MAX_SECTORS).contains(&total) {
        return Err(String::from("marime in afara limitelor (90 GiB ... 2 TiB)"));
    }
    format_fat32_any(dev, hidden, serial)
}

fn format_fat32_any(dev: &dyn BlockDevice, hidden: u64, serial: u32) -> Result<u64, String> {
    let w = |lba: u64, buf: &[u8]| dev.write(lba, buf).map_err(|_| format!("scrierea sectorului {} a esuat", lba));
    let total = dev.sectors();
    let fat_sz = fat_size(total);
    let data_start = RESERVED + NUM_FATS * fat_sz;
    let clusters = (total - data_start) / SEC_PER_CLUS;
    if clusters < 65_525 || clusters > 0x0FFF_FFF5 {
        return Err(format!("{} clustere: nu e un volum FAT32 valid", clusters));
    }
    // 1. The old boot sector away first (so nothing half-written looks valid), then the reserved area cleared.
    let zero = vec![0u8; (CHUNK as usize) * SECTOR];
    w(0, &zero[..RESERVED as usize * SECTOR])?;
    // 2. Both FATs cleared, then their first sector: media, end-of-chain marks, root dir (cluster 2), cyber.rw (cluster 3).
    let mut lba = RESERVED;
    while lba < data_start {
        let n = (data_start - lba).min(CHUNK);
        w(lba, &zero[..n as usize * SECTOR])?;
        lba += n;
    }
    let mut first = [0u8; SECTOR];
    for (i, v) in [0x0FFF_FFF8u32, 0x0FFF_FFFF, 0x0FFF_FFFF, 0x0FFF_FFFF].iter().enumerate() {
        first[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for f in 0..NUM_FATS {
        w(RESERVED + f * fat_sz, &first)?;
    }
    // 3. The root directory (cluster 2): the volume label and cyber.rw; cluster 3: cyber.rw's text.
    let mut root = vec![0u8; SEC_PER_CLUS as usize * SECTOR];
    root[0..32].copy_from_slice(&dir_entry(LABEL, 0x08, 0, 0));
    let mut marker = dir_entry(b"CYBER   RW ", 0x20, 3, MARKER_TEXT.len() as u32);
    marker[12] = 0x18; // lower-case name and extension: shown as `cyber.rw` (Windows NT and later)
    root[32..64].copy_from_slice(&marker);
    w(data_start, &root)?;
    let mut text = vec![0u8; SEC_PER_CLUS as usize * SECTOR];
    text[..MARKER_TEXT.len()].copy_from_slice(MARKER_TEXT);
    w(data_start + SEC_PER_CLUS, &text)?;
    // 4. FSInfo (+ backup at 7), the backup boot sector (6), and LAST the boot sector itself.
    let info = fsinfo((clusters - 2) as u32, 4);
    w(1, &info)?;
    w(7, &info)?;
    let boot = boot_sector(total, hidden, fat_sz, serial);
    w(6, &boot)?;
    w(0, &boot)?;
    dev.flush().map_err(|_| String::from("golirea discului (Flush) a esuat"))?;
    Ok(clusters)
}

/// The FAT size computation checked for a 150 GiB partition (scenario `pregateste-disc`): every cluster has its FAT
/// entry and the FATs are not bigger than needed.
#[cfg(feature = "test-pregatire")]
pub fn self_test() -> bool {
    // Spec example shapes: a 150 GiB partition -> 32 KiB clusters, FAT size so that every cluster fits.
    let total = 150u64 * 1024 * 1024 * 2;
    let fz = fat_size(total);
    let clusters = (total - RESERVED - NUM_FATS * fz) / SEC_PER_CLUS;
    let fits = (clusters + 2) * 4 <= fz * SECTOR as u64;
    // The specification's formula may give a few sectors more than needed (its §3.5 says so); at most 16 here.
    let not_wasteful = fz * SECTOR as u64 - (clusters + 2) * 4 < 16 * SECTOR as u64;
    crate::serial_println!("test: pregatire: 150 GiB -> FAT {} sectoare, {} clustere, incap {}, fara risipa {}", fz, clusters, fits, not_wasteful);
    fits && not_wasteful
}
