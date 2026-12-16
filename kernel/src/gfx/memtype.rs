//! P6-500 (PLAN-OS 2.4; note Cyber-GPU C-198_proba_16dec §2.1): how the processor writes the screen. The memory type of a
//! page comes from three places: the PAT index in its table entry, the PAT register (one per processor) and the MTRRs.
//! Only reads: page tables, CPUID and the MSRs below (Intel SDM vol. 3A, ch. 12: 12.11 MTRR, 12.12 PAT).

use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicU64, Ordering};

const IA32_PAT: u32 = 0x277;
const IA32_MTRRCAP: u32 = 0xFE;
const IA32_MTRR_DEF_TYPE: u32 = 0x2FF;
const IA32_MTRR_PHYSBASE0: u32 = 0x200;
const MAX: usize = crate::arch::x86_64::percpu::MAX_CPUS;

/// The PAT register of every processor, as read by itself when it started (0 = not read).
static PATS: [AtomicU64; MAX] = [const { AtomicU64::new(0) }; MAX];

fn rdmsr(msr: u32) -> u64 {
    let (lo, hi): (u32, u32);
    // SAFETY: called only for the PAT and MTRR registers after CPUID said they exist; reading them has no side effects.
    unsafe { core::arch::asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags)) }
    (u64::from(hi) << 32) | u64::from(lo)
}

/// (MTRR, PAT) present, from CPUID leaf 1 (EDX bits 12 and 16).
fn has() -> (bool, bool) {
    let d = core::arch::x86_64::__cpuid(1).edx;
    (d & (1 << 12) != 0, d & (1 << 16) != 0)
}

/// P6-501: an additional processor takes the PAT register of processor 0. After its reset it has the reset value, while
/// processor 0 runs with the bootloader's, whose index 5 (the screen's pages) is write-combining; the SDM (12.12.4) asks
/// for the same PAT on every processor. Called by the processor itself right after it loads the kernel's page tables,
/// before it runs any thread.
pub fn adopt_boot_pat() {
    let want = PATS[0].load(Ordering::Relaxed);
    if want == 0 || !has().1 || rdmsr(IA32_PAT) == want {
        return;
    }
    // SAFETY: IA32_PAT exists (CPUID) and `want` is the value processor 0 already runs with. The two values differ only in
    // the indices no page but the screen's uses; the caches are written back and emptied and the TLB is flushed (CR3
    // loaded again; global pages are not used before CR4 is set by the caller), so no stale type stays.
    unsafe {
        core::arch::asm!("wbinvd", options(nostack, preserves_flags));
        core::arch::asm!("wrmsr", in("ecx") IA32_PAT, in("eax") want as u32, in("edx") (want >> 32) as u32, options(nostack, preserves_flags));
        core::arch::asm!("wbinvd", options(nostack, preserves_flags));
        core::arch::asm!("mov {r}, cr3", "mov cr3, {r}", r = out(reg) _, options(nostack, preserves_flags));
    }
}

/// Each processor calls this once on itself, at its start.
pub fn note_pat(cpu: usize) {
    if cpu < MAX && has().1 {
        PATS[cpu].store(rdmsr(IA32_PAT), Ordering::Relaxed);
    }
}

fn name(t: u8) -> &'static str {
    match t {
        0 => "UC",
        1 => "WC",
        4 => "WT",
        5 => "WP",
        6 => "WB",
        7 => "UC-",
        _ => "?",
    }
}

/// The PAT index of a leaf entry: PWT, PCD and the PAT bit (bit 7 of a 4 KiB entry, bit 12 of a large page).
fn pat_index(entry: u64, large: bool) -> u32 {
    let pat = if large { entry >> 12 } else { entry >> 7 } & 1;
    ((entry >> 3 & 1) | (entry >> 4 & 1) << 1 | pat << 2) as u32
}

fn pat_type(pat: u64, index: u32) -> u8 {
    (pat >> (index * 8) & 7) as u8
}

/// The type of `phys` in the variable MTRRs `(base, mask)`: UC wins, then WT over WB, else the first; without a match
/// the default. `def` = IA32_MTRR_DEF_TYPE (bit 11 = MTRRs on; off means UC everywhere).
fn mtrr_type(def: u64, ranges: &[(u64, u64)], phys: u64) -> u8 {
    if def & (1 << 11) == 0 {
        return 0;
    }
    let hit: Vec<u8> = ranges
        .iter()
        .filter(|(_, m)| m & (1 << 11) != 0)
        .filter(|(b, m)| (phys ^ b) & (m & !0xFFF) == 0)
        .map(|(b, _)| (b & 7) as u8)
        .collect();
    match hit.first() {
        None => (def & 7) as u8,
        Some(_) if hit.contains(&0) => 0,
        Some(_) if hit.contains(&4) => 4,
        Some(&t) => t,
    }
}

/// The type the processor uses (SDM table 12-7, the rows that matter here): WC in the PAT wins over any MTRR, UC- gives
/// way only to a WC MTRR, and the cached types cannot make uncached memory cached.
fn effective(pat: u8, mtrr: u8) -> u8 {
    match (pat, mtrr) {
        (1, _) | (7, 1) => 1,
        (0 | 7, _) => 0,
        (6, m) => m,
        (_, 0 | 1) => 0,
        (p, _) => p,
    }
}

/// Where the screen's first page is and how each processor writes it; one row, for `hw` and the board report.
pub fn screen_row() -> String {
    let Some((phys, ..)) = super::framebuffer::boot_info() else {
        return String::from("ecran: tipul memoriei: fara framebuffer");
    };
    let virt = crate::mem::map::phys_to_virt(phys) as u64;
    let Some((entry, large)) = crate::mem::paging::leaf_of(virt) else {
        return format!("ecran: tipul memoriei: {:#x} nu e in tabelele nucleului", phys);
    };
    let (mtrr, pat) = has();
    if !mtrr || !pat {
        return format!("ecran: tipul memoriei: procesorul nu are MTRR ({}) sau PAT ({})", mtrr, pat);
    }
    let n = (rdmsr(IA32_MTRRCAP) & 0xFF) as u32;
    let ranges: Vec<(u64, u64)> = (0..n).map(|i| (rdmsr(IA32_MTRR_PHYSBASE0 + 2 * i), rdmsr(IA32_MTRR_PHYSBASE0 + 2 * i + 1))).collect();
    let m = mtrr_type(rdmsr(IA32_MTRR_DEF_TYPE), &ranges, phys);
    let index = pat_index(entry, large);
    // The processors grouped by their PAT register (normally all the same: the SDM asks for it).
    let mut groups: Vec<(u64, Vec<usize>)> = Vec::new();
    for (cpu, p) in PATS.iter().enumerate() {
        let v = p.load(Ordering::Relaxed);
        if v == 0 {
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == v) {
            Some(g) => g.1.push(cpu),
            None => groups.push((v, alloc::vec![cpu])),
        }
    }
    let per: Vec<String> = groups
        .iter()
        .map(|(v, cpus)| {
            let t = pat_type(*v, index);
            let who = if cpus.len() == 1 { format!("nucleul {}", cpus[0]) } else { format!("{} nuclee ({}..{})", cpus.len(), cpus[0], cpus[cpus.len() - 1]) };
            format!("{}: PAT {:#018x}, PAT[{}] = {} -> scrie {}", who, v, index, name(t), name(effective(t, m)))
        })
        .collect();
    format!(
        "ecran: tipul memoriei la {:#x} (P6-500, doar citire): pagina de {}, PWT {} PCD {} PAT {} = indicele {}; MTRR {}; {}; {}",
        phys,
        if large { "2 MiB / 1 GiB" } else { "4 KiB" },
        index & 1,
        index >> 1 & 1,
        index >> 2,
        index,
        name(m),
        per.join("; "),
        if groups.len() > 1 { "registrul PAT DIFERA intre nuclee" } else { "registrul PAT la fel pe toate" }
    )
}

/// The decoding on written values (the workstation's kind of layout), without touching a register.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    const RESET: u64 = 0x0007_0406_0007_0406; // the value after a processor reset (SDM 12.12.4)
    const LIMINE: u64 = 0x0000_0105_0007_0406; // index 4 = WP, 5 = WC
    assert!(pat_index(0x80 | 1 << 3, false) == 5 && pat_index(1 << 12 | 1 << 3 | 0x80, true) == 5 && pat_index(0x80, true) == 0);
    assert!(pat_index(3 << 3, false) == 3 && pat_type(RESET, 3) == 0 && pat_type(LIMINE, 3) == 0);
    assert!(pat_type(LIMINE, 5) == 1 && pat_type(RESET, 5) == 4 && pat_type(RESET, 0) == 6);
    let def = 1 << 11 | 6;
    let r = [(0xC000_0000u64, 0x3F_C000_0000u64 | 1 << 11), (0xE000_0001, 0x3F_FF00_0000 | 1 << 11), (0x8000_0000, 0x3F_8000_0000)];
    assert!(mtrr_type(def, &r, 0xE000_0000) == 0 && mtrr_type(def, &r, 0x1000) == 6 && mtrr_type(def, &r, 0x8000_0000) == 6);
    assert!(mtrr_type(def, &r[1..], 0xE000_1000) == 1 && mtrr_type(6, &r, 0x1000) == 0);
    assert!(effective(1, 0) == 1 && effective(4, 0) == 0 && effective(6, 0) == 0 && effective(7, 1) == 1 && effective(0, 6) == 0);
    crate::info!("test: tipul memoriei (PAT, MTRR) decodat OK");
}
