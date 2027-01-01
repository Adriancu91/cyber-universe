//! P6-42 (command C-55): `gpu tur` and `gpu lant`, the OS side of Cyber-GPU's C-54
//! (`integration/cyber-universe/C-54_gpu-tur-si-lant.md`, hub proposal `idei/2026-11-01_cyber-gpu-tur-si-lant.md`).
//!
//! - `gpu tur`: READ ONLY. `nvidia_ga104::read_tour::run_tour` through the read-only configuration adapter and the
//!   read-only 16 MiB BAR0 window: PCI identity, BOOT_0/42, GFW, the VBIOS layout, FWSEC, the I6 preparation. One line
//!   `fapt <key> = <value>` per fact (the format `compara_raport` of Cyber-GPU reads back), then the write count, which
//!   must be 0. On the allow-list of the automatic loop (C-53).
//! - `gpu lant`: the window steps one after the other. P6-55 (C-71): the whole window chain of Cyber-GPU
//!   (`run_chain_ready(WINDOW_CHAIN_C83, READY_IN_OS, ..)`, I6 to the first computation). The OS has the I6
//!   preparation, Bus Master on, FWSEC-FRTS, the WPR2 read after I6 (`i6-wpr2-citit`, reads only), Bus Master back and
//!   the tour after; P6-56 (C-72): I7 (Booter on SEC2, `gpu_i7.rs`) and `i7-citit`; step 2: I8 (`gpu_i8.rs`: SetSystemInfo + SetRegistry, the doorbell, the wait for GSP_INIT_DONE); step 2b: golden + I9 (`gpu_golden.rs`: RM messages with the GSP doorbell each, page tables in VRAM through the VRAM window); step 3: I10 (`gpu_i10.rs`: `add64` on the work channel, the TLB invalidate, the work-channel doorbell, the result bit for bit; the launch cost). The driver owns the order and the stop rules; this file only does each step. Writes are allowed
//!   only in the test-stick build (`gpu-scrie`) and only after `DA` (asked by the shell); in every other build the
//!   chain runs read only (it stops before the first writing step, then the tour). Refused by the automatic loop.
//!
//! In test builds both run on the gpu-sim models (`--sim`): the tour on `gpu_sim::observed` (the model built from the
//! values the workstation board gave), the chain with the falcon model reading the OS's real DMA area (as in P6-40).
//!
//! Sources: Cyber-GPU (our library, pinned in kernel/Cargo.toml).

#![cfg_attr(all(feature = "qemu-test", not(feature = "test-shell")), allow(dead_code))] // used by the shell

use super::gpu::{self, ReadOnlyBar0Window, ReadOnlyConfig, TscClock, WINDOW_LOCK};
use super::gpu_i6::{self, finish};
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
use super::gpu_i7;
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
use super::gpu_i8;
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
use super::gpu_golden;
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
use super::gpu_i10;
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
use super::gpu_i11;
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
use super::gpu_i14;
use alloc::{format, string::String, vec, vec::Vec};
use gpu_core::diag::Journal;
use gpu_core::error::{GpuError, GpuResult};
use gpu_core::hal::{Clock, ConfigSpace, Mmio};
use gpu_core::PciAddress;
use nvidia_ga104::chain::{run_chain_ready, ChainReport, WINDOW_CHAIN_C83};

/// P6-62 (C-83): the plan steps the OS runs in the window chain: I5 to I14 (I14 with Kronos's tiny control model first,
/// `gpu_i14`; #513 comes with P6-60).
const READY_IN_OS: &[&str] = &["I5", "I6", "I7", "I8", "I9", "I10", "I11", "I12", "I13", "I14"];
use nvidia_ga104::gsp::falcon;
use nvidia_ga104::read_tour::run_tour;

/// The tour on any board (real or model): one line per fact, then a summary. Errors are returned as they are.
fn tour_on<C: ConfigSpace + ?Sized, M: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    cfg: &mut C,
    addr: Option<PciAddress>,
    bar0: &mut M,
    clock: &mut K,
    journal: &mut Journal,
    lines: &mut Vec<String>,
) -> GpuResult<()> {
    let mut t = run_tour(cfg, addr, bar0, clock, journal)?;
    i6_result_fact(&mut t.facts, bar0, journal);
    link_port_facts(&mut t.facts, cfg, addr);
    for f in &t.facts {
        lines.push(format!("{}", f));
    }
    lines.push(format!("{}: tur de citire (C-54): {} fapte, {} citiri jurnalizate", p, t.facts.len(), t.reads));
    Ok(())
}

/// P6-165 (Adrian's decision of 23 Nov 20:11, the PCIe speed; cyber-gpu note `C-157_P2r_legatura-port.md`, `408c69c`):
/// right after the fact `pci.legatura`, the link of the port above the board (`pci.legatura.port`) and why the link is
/// narrow (`pci.legatura.cauza`: `gpu_pci::link::diagnose`). The port = the PCI bridge whose secondary bus is the
/// board's bus and which is a root / downstream port. Configuration READS only (as `lspci`), through [`ReadOnlyConfig`];
/// nothing new for the board. Only on a real board (`addr`); a model tour has no port.
fn link_port_facts<C: ConfigSpace + ?Sized>(facts: &mut Vec<nvidia_ga104::read_tour::Fact>, cfg: &mut C, addr: Option<PciAddress>) {
    use gpu_pci::link;
    use nvidia_ga104::read_tour::Fact;
    let Some(a) = addr else { return };
    let Some(at) = facts.iter().position(|f| f.key == "pci.legatura") else { return };
    let Some(board) = gpu_pci::caps::pcie_link(cfg) else { return };
    let devs: Vec<crate::pci::Device> = crate::pci::devices().into_iter().filter(|d| d.class == 0x06 && d.subclass == 0x04).collect();
    let mut bridges: Vec<super::gpu::ReadOnlyConfig<'_>> = devs.iter().map(|d| super::gpu::ReadOnlyConfig { dev: d, refused: 0 }).collect();
    let found = link::find_upstream_port(&mut bridges, a.bus);
    let port = found.and_then(|i| gpu_pci::caps::pcie_link(&mut bridges[i]).map(|l| (i, l)));
    let port_value = match port {
        Some((i, l)) => format!(
            "gen{} x{} (max gen{} x{}) la {:02x}:{:02x}.{} {:04x}:{:04x}",
            l.speed, l.width, l.max_speed, l.max_width, devs[i].bus, devs[i].dev, devs[i].func, devs[i].vendor, devs[i].device
        ),
        None => String::from("negasit"),
    };
    let d = link::diagnose(&board, port.as_ref().map(|(_, l)| l));
    let cause = format!("{:?}: {}; plafon azi {} GB/s, cel mai bun comun {} GB/s", d.verdict, d.verdict.text(), gbps(d.now_gbps), gbps(d.best_gbps));
    facts.insert(at + 1, Fact::new("pci.legatura.port", port_value));
    facts.insert(at + 2, Fact::new("pci.legatura.cauza", cause));
    // P6-745 (C-221 D, P-1): the packet sizes of the board and of the same port, reads only.
    let board_sizes = gpu_pci::payload::pcie_sizes(cfg);
    let port_sizes = port.and_then(|(i, _)| gpu_pci::payload::pcie_sizes(&mut bridges[i]));
    for (k, f) in payload_facts(board_sizes.as_ref(), port_sizes.as_ref(), board.speed, board.width).into_iter().enumerate() {
        facts.insert(at + 3 + k, f);
    }
}

/// GB/s with two decimals, rounded (13.6296 -> 13.63, as the study writes it; no float formatting in the tour lines).
fn gbps(x: Option<f64>) -> String {
    x.map_or(String::from("?"), |g| {
        let c = (g * 100.0 + 0.5) as u64;
        format!("{}.{:02}", c / 100, c % 100)
    })
}

/// P6-745 (C-221 D, P-1; cyber-gpu `9478559`, note `integrare/cyber-gpu/C-221/raspuns_C-221_D_studiul_adrian.md` §4):
/// the facts `pci.pachet` (board), `pci.pachet.port` and `pci.pachet.cauza` from the sizes already read (no board here,
/// so the QEMU test runs the same code). `speed` / `width` = the board's current link (for the ceilings).
fn payload_facts(
    board: Option<&gpu_pci::payload::PcieSizes>,
    port: Option<&gpu_pci::payload::PcieSizes>,
    speed: u8,
    width: u8,
) -> Vec<nvidia_ga104::read_tour::Fact> {
    use nvidia_ga104::read_tour::Fact;
    let sizes = |s: &gpu_pci::payload::PcieSizes| {
        format!("stie {} o., setat {} o., cerere de citire {} o., RCB {} o.", s.mps_supported, s.mps_set, s.read_request, s.rcb)
    };
    let Some(b) = board else { return vec![Fact::new("pci.pachet", "necitit (fara capabilitatea PCIe)")] };
    let d = gpu_pci::payload::diagnose(b, port, speed, width);
    vec![
        Fact::new("pci.pachet", sizes(b)),
        Fact::new("pci.pachet.port", port.map_or(String::from("necitit"), sizes)),
        Fact::new(
            "pci.pachet.cauza",
            format!(
                "{:?}: {}; cel mai mare comun {} o.; plafon azi {} GB/s, cu cel mai mare comun {} GB/s (plafoane, nu viteze masurate)",
                d.verdict,
                d.verdict.text(),
                d.best_common,
                gbps(d.now_gbps),
                gbps(d.best_gbps)
            ),
        ),
    ]
}

/// P6-745: a configuration model with only a PCIe capability at 0x40 (Gen3 x16 link), for `gpu tur --sim`. Counts writes.
#[cfg(feature = "test-gpu-sim")]
struct PayloadCfg {
    regs: [u32; 32],
    writes: usize,
}

#[cfg(feature = "test-gpu-sim")]
impl PayloadCfg {
    /// `sup` / `set` = the size codes (0 = 128 B, 1 = 256 B, ...); read request 512 B (code 2).
    fn new(sup: u32, set: u32, rcb128: bool) -> Self {
        let mut regs = [0u32; 32];
        regs[0] = 0x2482_10de;
        regs[1] = 0x0010_0000; // status: capability list
        regs[0x34 / 4] = 0x40;
        regs[0x40 / 4] = 0x0002_0010; // PCIe capability, version 2, endpoint
        regs[0x44 / 4] = sup;
        regs[0x48 / 4] = set << 5 | 2 << 12;
        regs[0x4c / 4] = 0x0000_0103; // link capabilities: gen3, x16
        regs[0x50 / 4] = (if rcb128 { 0x8 } else { 0 }) | 0x0103 << 16; // link control RCB; link status gen3 x16
        PayloadCfg { regs, writes: 0 }
    }
}

#[cfg(feature = "test-gpu-sim")]
impl ConfigSpace for PayloadCfg {
    fn read32(&mut self, offset: u16) -> u32 {
        self.regs.get(offset as usize / 4).copied().unwrap_or(0)
    }
    fn write32(&mut self, _offset: u16, _value: u32) {
        self.writes += 1;
    }
}

/// P6-745: the three P-1 verdicts on throw-away models (reads only), for `gpu tur --sim`.
#[cfg(feature = "test-gpu-sim")]
fn payload_sim_lines(lines: &mut Vec<String>) {
    for (what, board, port) in [
        ("model P-1 placa 256 / setat 128, port 256", (1, 0, false), Some((1, 1, true))),
        ("model P-1 port doar 128", (1, 0, false), Some((0, 0, true))),
        ("model P-1 fara port", (1, 1, false), None),
    ] {
        let mut b = PayloadCfg::new(board.0, board.1, board.2);
        let mut p = port.map(|(s, t, r)| PayloadCfg::new(s, t, r));
        let link = gpu_pci::caps::pcie_link(&mut b);
        let bs = gpu_pci::payload::pcie_sizes(&mut b);
        let ps = p.as_mut().and_then(|c| gpu_pci::payload::pcie_sizes(c));
        let (speed, width) = link.map_or((0, 0), |l| (l.speed, l.width));
        for f in payload_facts(bs.as_ref(), ps.as_ref(), speed, width) {
            lines.push(format!("{}: {}", what, f));
        }
        lines.push(format!("{}: {} scrieri in configuratie", what, b.writes + p.map_or(0, |c| c.writes)));
    }
}

/// C-72 (Adrian, 5 nov): the library's fact `i6.trece` is the I6 *pre-check* ("WPR2 down, I6 may run"), so after a
/// successful I6 on the board it said `nu`. In the OS tour it now means the I6 *result*: with WPR2 raised, the three
/// status reads of `read_frts_after_i6` against the FRTS region of the same layout `i6_check` uses (VRAM from the fact
/// `i6.vram`, sizes of the official files) decide `da`/`nu`; with WPR2 down it is `nu (inca nefacut ...)`. The
/// pre-check keeps its own fact, `i6.pregatire`. Reads only.
fn i6_result_fact<M: Mmio + ?Sized>(facts: &mut Vec<nvidia_ga104::read_tour::Fact>, bar0: &mut M, journal: &mut Journal) {
    use nvidia_ga104::fb_layout::{FbLayout, FbParams};
    use nvidia_ga104::firmware::{GspRole, GSP_570_144};
    let get = |facts: &[nvidia_ga104::read_tour::Fact], k: &str| facts.iter().find(|f| f.key == k).map(|f| f.value.clone());
    let (Some(wpr2), Some(vram)) = (get(facts, "i6.wpr2"), get(facts, "i6.vram")) else { return };
    let value = if !wpr2.starts_with("RIDICAT") {
        String::from("nu (inca nefacut: WPR2 coborat)")
    } else {
        let size = |r: GspRole| GSP_570_144.iter().find(|f| f.role == r).map(|f| f.size).unwrap_or(0);
        let mib: u64 = vram.trim_end_matches(" MiB").parse().unwrap_or(0);
        let frts = FbLayout::compute(&FbParams {
            fb_size: mib << 20,
            vga_workspace_reg: None,
            bootloader_size: size(GspRole::Bootloader),
            gsp_elf_size: size(GspRole::GspRm),
        })
        .map(|l| (l.frts.start, l.frts.end));
        // C-75: after I7, Booter widens WPR2 for GSP-RM (board, 5 nov: 0x1f4100000..0x1ffee0000); the library's
        // fact `i6.wpr2.etapa` names that stage, and it means I6 had passed before.
        let stage = get(facts, "i6.wpr2.etapa").unwrap_or_default();
        match frts.and_then(|f| falcon::read_frts_after_i6(bar0, journal, f)) {
            Ok(c) => format!("da (WPR2 = regiunea FRTS ceruta, capat: {})", c.form.label()),
            Err(_) if stage.starts_with("largit") => String::from("da (WPR2 largit de Booter pentru GSP-RM dupa I7: I6 trecuse)"),
            Err(e) => format!("nu (WPR2 ridicat, dar: {})", e),
        }
    };
    if let Some(i) = facts.iter().position(|f| f.key == "i6.trece") {
        let pre = core::mem::replace(&mut facts[i].value, value);
        facts.insert(i, nvidia_ga104::read_tour::Fact::new("i6.pregatire", pre));
    }
}

/// The chain report, one line per step, with the board name in front.
fn report_lines(p: &str, r: &ChainReport, lines: &mut Vec<String>) {
    lines.push(format!("{}: lantul pasilor (C-54):", p));
    for l in format!("{}", r).lines() {
        lines.push(format!("{}: {}", p, l.trim_start()));
    }
}

/// P6-55: the error of a step of the full chain that the OS does not have yet (I7-I10).
const NOT_IN_OS: &str = "pas fara implementare in OS";

/// P6-56 step 3 (I10): one write of the work-channel doorbell through its fence, journaled. The register is not read
/// (before/after in the journal are 0, with a note): RM only writes it.
#[cfg(feature = "gpu-scrie")]
fn ring_work_doorbell(db: &mut gpu_i6::hw::DoorbellFence, j: &mut Journal, off: u64, v: u32) -> GpuResult<()> {
    let before = db.rung;
    gpu_core::hal::checked_write32(db, off, v)?;
    if db.rung != before + 1 {
        return Err(GpuError::NotPermitted("soneria canalului refuzata de gard"));
    }
    j.push(gpu_core::diag::Event::Note("soneria canalului de lucru (I10): scriere fara recitire"));
    j.push(gpu_core::diag::Event::MmioWrite { bar: 0, offset: off, before: 0, written: v, after: 0 });
    Ok(())
}

/// P6-55 (C-71): step `i6-wpr2-citit` — WPR2 read after I6 with reads only (`falcon::read_frts_after_i6`, no permit)
/// and checked against the FRTS region asked for; the line names the form of the end the board wrote.
#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
fn wpr2_step<M: Mmio + ?Sized>(
    p: &str,
    mmio: &mut M,
    j: &mut Journal,
    frts: (u64, u64),
    lines: &mut Vec<String>,
) -> GpuResult<()> {
    let c = falcon::read_frts_after_i6(mmio, j, frts)?;
    lines.push(format!(
        "{}: pas i6-wpr2-citit: WPR2 {:#x}..{:#x} = regiunea FRTS ceruta (capat: {})",
        p,
        c.wpr2.start,
        c.wpr2.end,
        c.form.label()
    ));
    Ok(())
}

/// The chain's error for a step whose detail is already in `lines` (the library's errors carry only static text).
fn step_failed(what: &'static str) -> GpuError {
    GpuError::Blocked(what)
}

// ---------------------------------------------------------------------------------------------------------------
// The real board.
// ---------------------------------------------------------------------------------------------------------------

/// `gpu tur`: read only, on the real board. The journal goes live to the stick when one is writable.
pub fn tour() -> Vec<String> {
    let p = "gpu0";
    let mut lines = Vec::new();
    // P6-85 (C-116): the laptop's GA106 has its own read-only path (`run_tour_ampere`); GA104 is unchanged.
    if let Some(d) = ga106_board() {
        return tour_ampere_board(p, d, false, lines);
    }
    let Some((d, bar0)) = gpu_i6::board(&mut lines) else { return finish(lines) };
    let live = match gpu_i6::live_open("gpu tur") {
        Ok(_) => true,
        Err(why) => {
            lines.push(format!("{}: jurnalul pe loc: nu (stick: {}); doar in log", p, why));
            false
        }
    };
    let mut j = gpu_i6::journal(live);
    let addr = PciAddress { segment: 0, bus: d.bus, dev: d.dev, func: d.func };
    let (refused, remaps, map_failed) = {
        let _guard = WINDOW_LOCK.lock();
        let mut cfg = ReadOnlyConfig { dev: &d, refused: 0 };
        let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
        if let Err(e) = tour_on(p, &mut cfg, Some(addr), &mut win, &mut TscClock, &mut j, &mut lines) {
            lines.push(format!("{}: tur de citire: {}", p, e));
        }
        (cfg.refused + win.refused + gpu::journal_writes(&j), win.remaps, win.map_failed)
    };
    gpu_i6::close_and_check(p, false, &mut lines);
    if map_failed {
        lines.push(format!("{}: maparea ferestrei a esuat (citirile au dat FFFFFFFF)", p));
    }
    lines.push(format!("{}: {} pagini mapate pe rand (doar citire, fereastra de 16 MiB)", p, remaps));
    lines.push(gpu::writes_line(refused));
    finish(lines)
}

/// The line naming the chosen I8 variant (P6-78, C-108), for the screen and the result lines.
pub fn variant_line(nr: Option<u8>) -> String {
    match nr.and_then(nvidia_ga104::gsp::variants::get) {
        Some(v) => format!("varianta I8 {}: {} — {} (sursa: {})", v.nr, v.name, v.changes, v.source),
        // cyber-gpu e49ca76: without `--varianta` the library uses its default variant (1, the one that passed I8 on the board).
        None => {
            let d = nvidia_ga104::gsp::variants::default_variant();
            format!("varianta I8 implicita: {} ({})", d.nr, d.name)
        }
    }
}

/// `gpu variante` (P6-78, C-108): the numbered I8 variants from Cyber-GPU. No card access.
pub fn variants_list() -> Vec<String> {
    let mut l = Vec::new();
    l.push(format!(
        "variantele I8 (C-108, cyber-gpu {}): una pe pornire rece, cu `gpu lant --varianta N`; fara --varianta = varianta {} (implicita)",
        gpu::CYBER_GPU_REV,
        nvidia_ga104::gsp::variants::DEFAULT
    ));
    for v in nvidia_ga104::gsp::variants::list() {
        l.push(format!("{}. {} — {} (sursa: {})", v.nr, v.name, v.changes, v.source));
    }
    l.push(String::from("(nicio placa atinsa)"));
    l
}

/// `gpu lant` on the real board (the shell asked for `DA` first). Writes only in the `gpu-scrie` build.
/// P6-78 (C-108): `variant` = `--varianta N` (already checked by the shell); `None` = the library's default variant (1 since cyber-gpu e49ca76).
/// P6-106 (C-148 completion 1): set by the cycle (`ciclu::board_test`) around its chains — only then is the board asked for
/// its maximum speed (C-147 point 4). Off everywhere else: `gpu lant` and `kronos --gpu` by hand behave as before.
pub static BOOST_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-107 (C-154, cyber-gpu C-147 point 7): the driver's diet (the pushbuffer through a shadow, the records not zeroed)
/// for `kronos --gpu`. Set only by the cycle (`ciclu::board_test`) around its ordinary test (not the FLR trial's second
/// chain) and, in the test build, by `gpu dieta-sim on`. Off everywhere else: `kronos --gpu` by hand is as in os-323.
pub static DIET_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-110 (C-155 point 1, cyber-gpu `6f0fdbf`): P3, the glued launch list (88 launches per token at #513 instead of 196,
/// the new program `q8_fused`) for `kronos --gpu`. Set only by the cycle when the list asks for it (`test-placa … --lipit`)
/// and, in the test build, by `gpu lipit-sim on`. Then the same text runs twice: first the plain list (as in os-324), then
/// the glued one, and their logits are compared bit for bit. Off by default: every other run is exactly as in os-324.
pub static FUSED_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-112 (center's note 21 Nov 13:00, after os-328 passed): the cycle's ordinary test sends #513 with the glued list
/// alone (no comparison). Set by `ciclu::board_test` unless the list says `--lipit` (both, compared) or `--simplu` (the
/// plain list alone, as in os-324), and in the test build by `gpu lipit-sim singur`. Off by hand.
pub static FUSED_ONLY_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-114 (C-155 point 2, cyber-gpu `139b145`): the new LayerNorm (`layernorm256`: 256 threads, one read, `shfl` +
/// barrier) in the glued list (`TokenList::FusedLn`). Set only by the cycle when the list asks for it (`test-placa …
/// --ln-nou`) and, in the test build, by `gpu lipit-sim ln`. Then the same text runs twice: first the glued list with the
/// old LayerNorm (as in os-329), then with the new one, compared (the note's threshold: the same tokens and every logit
/// within 1e-4; not bit for bit, the sums run in another order). Off by default.
pub static LN_NEW_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-120 (center's proposal 21 Nov 19:25; cyber-gpu note `C-157_P2d_os-331.md`): the new LayerNorm alone
/// (`TokenList::FusedLn`, no comparison) — the cycle's default from os-336 on (it passed on the board twice, os-331 and
/// os-332). Set by `ciclu::board_test` unless the list picks another list (`--lipit`, `--simplu`, `--ln-nou`, `--ln-vechi`)
/// and, in the test build, by `gpu lipit-sim ln-singur`. Off by hand.
pub static LN_ONLY_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-124 (C-155 point 4, cyber-gpu `9d256ca`, note `C-155_cursa-pe-sferturi.md`): the race of the products in the token
/// list: the same text twice, the glued list (`TokenList::Fused`, old LayerNorm, as in os-329) then the glued list on
/// quarters (`TokenList::Fused32`: the 4 glued products per layer on `q8_fused32`, the logits on `q8_matvec32`; the same
/// 88 launches and cbufs). Compared: the same tokens and every logit within 1e-4 (not bit for bit), then the time per kind
/// of launch of both runs (a kind passes on quarters only if faster by at least 50 per mille). Set only by the cycle when
/// the list asks for it (`test-placa … --sferturi`) and, in the test build, by `gpu lipit-sim sferturi`. Off by default.
pub static QUARTERS_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-128 (C-157 point 2, cyber-gpu `feb0819`, note `C-157_P2g_sferturi.md`): the list Cyber-GPU chose after the race on
/// quarters passed on the board (cycle 22 Nov 05:06): the same text twice, `lipita-ln` (`TokenList::FusedLn`, the cycle's
/// default) then `lipita-ln-32` (`TokenList::FusedLn32`: the new LayerNorm and every product on quarters; the same 88
/// launches and cbufs, programs that all ran on the board already). Compared like `QUARTERS_IN_CYCLE` (the same tokens,
/// every logit within 1e-4, then the kinds of launch at 50 per mille). Set only by the cycle (`test-placa … --ln-32`)
/// and, in the test build, by `gpu lipit-sim ln-32`. Off by default.
pub static LN32_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-135 (cyber-gpu note `C-157_P2i_os-346_ln-32.md`, center's proposal 22 Nov 10:30): `lipita-ln-32` alone
/// (`TokenList::FusedLn32`, no comparison) — the cycle's default from this Release on (it passed on the board twice, 05:06
/// and 10:06). Set by `ciclu::board_test` unless the list picks another list (`--lipita-ln` = the default until now) and,
/// in the test build, by `gpu lipit-sim ln-32-singur`. Off by hand.
pub static LN32_ONLY_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-119 (C-157 point 3, cyber-gpu `367edf4`): the driver's second diet for `kronos --gpu` (two records read on most
/// positions, the planned wait, the logits' fingerprint after the token's clock, the argmax on bits). Nothing new for
/// the board. Set only by the cycle when the list asks for it (`test-placa … --dieta2`) and, in the test build, by
/// `gpu dieta-sim 2`. Off by default: every other run is as in os-332.
pub static DIET2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-123 (C-155 point 3, cyber-gpu `3683ef4`): the argmax on the board, the trial (the note's point 3): every token of
/// `kronos --gpu` ends with the copy of the logits AND the `argmax` program (one launch more, its 16-byte result in the
/// logits' RAM arena); at every position the 4 words must equal `argmax_result` of the copied logits (threshold 0). The
/// token is still chosen on the processor, as before. Set only by the cycle when the list asks for it (`test-placa …
/// --argmax-placa`) and, in the test build, by `gpu argmax-sim on`. Off by default: every other run is as in os-339.
pub static ARGMAX_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-126 (C-155 point 4, cyber-gpu note C-157_P2f `dc4edf0`): the argmax on the board WITHOUT the copy of the logits:
/// every token of `kronos --gpu` ends with the `argmax` program only, the OS reads its 16 bytes and takes the token
/// from them (`kronos_gen::TopRunner`); after the board, the processor computes every position's token (the check after
/// the board, as today) and they must be the same. No logits are read (no print, no deviation). Set only by the cycle
/// when the list asks for it (`test-placa … --argmax-fara-copie`) and, in the test build, by `gpu argmax-sim fara-copie`.
pub static ARGMAX_TOP_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-145 (C-157 point 7, cyber-gpu `0d22357`): after the texts of `kronos --gpu` with the argmax without the copy, the
/// same generation again in batches (`kronos_batch`): the token stays on the board (`embed_dev`), several positions on ONE
/// doorbell — first batches of 4, then the whole text (or as many positions as the pushbuffer area holds). Set only by the
/// cycle when the list asks for it (`test-placa … --argmax-fara-copie --dieta2 --lot`) and, in the test build, by
/// `gpu lot-sim on`. Off by default.
pub static BATCH_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-240 (cyber-gpu `ce8324a`, note `C-157_P2zz_token32-pe-placa.md`): after `kronos --gpu`'s texts, the same texts
/// again with `token32` — the whole token in ONE launch (G workgroups meeting at a grid barrier between operations):
/// G = SMs × 8 (384), then × 16 (768) only if 384 passed; judged against the texts' own run (same tokens, same print).
/// Set only by the cycle when the list asks for it (`test-placa … --token32`) and, in the test build, by
/// `gpu token32-sim on`. Off by default.
pub static TOKEN32_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-243 (cyber-gpu `16a0cf5`, note `C-157_P2zzd_token32-v2.md`): after `token32`, the same texts with `token32_v2`
/// (the same code with the reads through L1; only the changed words of the work list written before every token).
/// Set only by the cycle (`test-placa … --token32 --token32-v2`) and, in the test build, by `gpu token32-sim v2`.
/// Off by default.
pub static TOKEN32_V2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-255 (cyber-gpu `e117394`, note `C-157_P2zzq_token32-v2c-ceas.md`): after a `token32_v2` that passed, the same
/// texts with `token32_v2c` (v2 + the SM clock read around every operation, a program to measure with), only at
/// G = SMs x 16. Set only by the cycle (`test-placa … --token32 --token32-v2 --token32-v2c`) and, in the test build,
/// by `gpu token32-sim v2c`. Off by default.
pub static TOKEN32_V2C_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-257 (cyber-gpu `b93e876`, note `C-157_P2zzt_token32-v3-ln-lipit.md`): after a `token32_v2` that passed, the same
/// texts with `token32_v3` (v2 with the 25 layernorms folded into the product that reads them, 88 -> 63 operations at
/// #513), G = SMs x 8 then x 16. Set only by the cycle (`test-placa … --token32 --token32-v2 --token32-v3`) and, in the
/// test build, by `gpu token32-sim v3`. Off by default.
pub static TOKEN32_V3_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-117 (C-161 point 2, cyber-gpu `3199fa2`): P8, the first tensor-core computation (`mma16_f16`, 6 sets), after
/// `kronos --gpu`'s texts. Set only by the cycle when the list asks for it (`test-placa … --p8`) and, in the test
/// build, by `gpu p8-sim on`. Off by default: every other run sends exactly what os-332 sent.
pub static P8_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-200 (pista B1, cyber-gpu `ebbb3af`): after P8's 6 sets, the int8 tensor-core probe `mma16_s8` (11 fixed sets,
/// judged bit for bit on the CPU) — `test-placa … --p8 --p8-s8`; in the test build `gpu p8-sim s8`. Off by default;
/// meaningful only with [`P8_IN_CYCLE`].
pub static P8_S8_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-218 (cyber-gpu `adc783c`, note `C-157_P2zh_proba-barierei.md`): after P8, the grid-barrier probe (`grid_barrier`,
/// G = SMs × 1, then × 2 if it held) — `test-placa … --bariera`; in the test build `gpu bariera-sim on`. Off by default.
pub static BARRIER_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-232 (cyber-gpu `6e69f1a`, note `C-157_P2zr_bariera-larga.md`): the wide grid-barrier probe — the same program,
/// buffers and limit as [`BARRIER_IN_CYCLE`], only G = SMs × 8 (384), then × 16 (768) if it held —
/// `test-placa … --bariera-larga`; in the test build `gpu bariera-sim on larg`. Off by default.
pub static BARRIER_WIDE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-134 (C-161 point 4, cyber-gpu `3b4ca77`): the first backward program of the training on the board, the `colsum`
/// probe (5 fixed sets), after `kronos --gpu`'s texts (and after P8 when asked). Set only by the cycle when the list
/// asks for it (`test-placa … --colsum`) and, in the test build, by `gpu colsum-sim on`. Off by default.
pub static COLSUM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-136 (C-161 point 4, cyber-gpu `dd67483`): the small golden step, whole, on the board (13 programs, 10 steps of
/// `sgd` and of `adamw_513`, judged against PyTorch), after `kronos --gpu`'s texts (and after P8 / `colsum` when asked).
/// Set only by the cycle when the list asks for it (`test-placa … --pas-aur`) and, in the test build, by
/// `gpu pas-aur-sim on`. Off by default.
pub static GOLDEN_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-137 (C-161 point 4, cyber-gpu `54563a5`): the `mm_tc` probe (the training matmul on the tensor cores: 5 fixed sets
/// for correctness + `qkv-513` for the first time of a fast training matmul), after `kronos --gpu`'s texts (and after
/// P8 / `colsum` / the golden step when asked). Set only by the cycle when the list asks for it (`test-placa … --mm-tc`)
/// and, in the test build, by `gpu mm-tc-sim on`. Off by default.
pub static MM_TC_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-197 (C-165, cyber-gpu `49efcbb`): inside the `mm_tc` probe, `mm_tc128` (the same job on 128×128 tiles) right after
/// `mm_tc` on every set, compared bit for bit (`test-placa … --mm-tc --mm-tc128`; in the test build `gpu mm-tc-sim on128`).
/// Off by default; meaningful only with [`MM_TC_IN_CYCLE`].
pub static MM_TC128_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-207 (C-157 p.2, cyber-gpu `835c6c9`): inside the `mm_tc` probe, `mm_tc_pf` (the same job, the reads asked in
/// advance, 248 registers) right after `mm_tc` on every set, compared bit for bit (`test-placa … --mm-tc --mm-tc-pf`; in
/// the test build `gpu mm-tc-sim onpf`). Off by default; meaningful only with [`MM_TC_IN_CYCLE`]; never with
/// [`MM_TC128_IN_CYCLE`] (the cycle refuses both, `mm_tc128` wins if set by hand).
pub static MM_TC_PF_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-210 (C-157 p.2, cyber-gpu `273a42b`): inside the `mm_tc` probe, `mm_tc_v4` (`mm_tc_pf` with 128-bit reads, 128
/// registers) on every set it fits (aligned products only), after `mm_tc_pf` when both are asked, compared bit for bit with
/// `mm_tc` (`test-placa … --mm-tc [--mm-tc-pf] --mm-tc-v4`; in the test build `gpu mm-tc-sim onv4`). Off by default.
pub static MM_TC_V4_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-242 (C-157 p.2, cyber-gpu `2b24cc7`, note P2zzb): inside the `mm_tc` probe, `mm_tc_v5` (`mm_tc_v4` with a 12 KiB
/// block, 4 blocks per SM at the 64 KiB step) right after `mm_tc_v4`, on the aligned sets, compared bit for bit with
/// `mm_tc` (`test-placa … --mm-tc … --mm-tc-v4 --mm-tc-v5`; in the test build `gpu mm-tc-sim onv5`). Off by default.
pub static MM_TC_V5_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-246 (C-157 p.2, cyber-gpu `7f4eca5`, note P2zzg): inside the `mm_tc` probe, `mm_tc_v6` (`mm_tc_v5` with the f16
/// writes of the loop paired into one 64-bit store) right after `mm_tc_v5`, on the aligned sets, compared bit for bit with
/// `mm_tc` (`test-placa … --mm-tc … --mm-tc-v4 --mm-tc-v5 --mm-tc-v6`; in the test build `gpu mm-tc-sim onv6`). Off by default.
pub static MM_TC_V6_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-248 (C-157 p.2, cyber-gpu `8b6c068`, note P2zzi): inside the `mm_tc` probe, `mm_tc_v7` (`mm_tc_v6` with 16 bytes of
/// padding per shared-memory row, 14 336 B) right after `mm_tc_v6`, on the aligned sets, compared bit for bit with `mm_tc`
/// (`test-placa … --mm-tc … --mm-tc-v5 --mm-tc-v6 --mm-tc-v7`; in the test build `gpu mm-tc-sim onv7`). Off by default.
pub static MM_TC_V7_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-258 (C-168 p.3, cyber-gpu `72ac8eb`, note P3a): inside the `mm_tc` probe, `mm_tc_v8` (128×128 tiles, 256 threads) and
/// `mm_tc_v8n` (128×64 tiles, 128 threads) right after `mm_tc_v7`, on the aligned sets, compared bit for bit with `mm_tc`
/// (`test-placa … --mm-tc … --mm-tc-v6 --mm-tc-v7 --mm-tc-v8`; in the test build `gpu mm-tc-sim onv8`). Off by default.
pub static MM_TC_V8_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-263 (C-168 p.3 follow-up, cyber-gpu `35cdbd3`, note P3d): inside the `mm_tc` probe, `mm_tc_v8r` (v8 with B read first
/// in each slice, 120 registers) right after `mm_tc_v8` / `mm_tc_v8n`, on the aligned sets, compared bit for bit with `mm_tc`
/// (`test-placa … --mm-tc-v7 --mm-tc-v8 --mm-tc-v8r`; in the test build `gpu mm-tc-sim onv8r`). Off by default.
pub static MM_TC_V8R_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-274 (C-168 p.3, cyber-gpu `5439742`, note P3h): inside the `mm_tc` probe, the six `mm_tc_v9` programs (the transposes
/// fixed in each; 128×128 / 128×64) right after `mm_tc_v8r`, each only on the sets of its own shape, compared bit for bit with
/// `mm_tc` (`test-placa … --mm-tc-v8 --mm-tc-v8r --mm-tc-v9`; in the test build `gpu mm-tc-sim onv9`). Off by default.
pub static MM_TC_V9_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-212 (C-157 p.2, cyber-gpu `abb4f73`): inside the `mm_tc` probe, `mm_tc128_v4` (`mm_tc128` with 128-bit reads in
/// advance, 168 registers) on every set it fits (aligned products only), last after `mm_tc_pf` / `mm_tc_v4`, compared bit
/// for bit with `mm_tc` (`test-placa … --mm-tc … --mm-tc128-v4`; in the test build `gpu mm-tc-sim on128v4`). Off by default.
pub static MM_TC128_V4_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-214 (C-157 p.2, cyber-gpu note `C-157_P2ze_os436.md` point 1, commit `2139892`): inside the `mm_tc` probe, `mm_tc`
/// and every companion asked run once more with the shared-memory step at 64 KiB (two blocks per unit), each compared bit
/// for bit with `mm_tc` at today's step (`test-placa … --mm-tc … --mm-tc-64k`; in the test build `gpu mm-tc-sim on64k`).
/// Nothing new for the board (the same programs, the step fields of os-431). Off by default.
pub static MM_TC_64K_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-247 (C-157 p.2, cyber-gpu `1cb1846`, note P2zzh): with [`MM_TC_64K_IN_CYCLE`], the probe also runs the two backward
/// products of the same qkv (`qkv-513-dx`, `qkv-513-dw`; `mm_tc_probe::set(6 / 7)`) after `qkv-513`, with `mm_tc` and every
/// companion, 5 launches each. Set only by the cycle (`test-placa … --mm-tc-64k --mm-tc-dxdw`) and, in the test build, by
/// `gpu mm-tc-sim onv6dxdw`. Off by default.
pub static MM_TC_DXDW_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-270 (C-168 p.3, cyber-gpu `92b0017`, note P3f): with [`MM_TC_64K_IN_CYCLE`], every companion of `mm_tc` runs only at
/// the 64 KiB step (no plain run), so the long chain (os-505: 2 429 s) fits the 1 800 s max-speed window; `mm_tc` itself
/// keeps both runs (the reference for the bits). Set only by the cycle (`test-placa … --mm-tc-64k [--mm-tc-dxdw]
/// --mm-tc-doar-64k`) and, in the test build, by `gpu mm-tc-sim onv8r64`. Off by default.
pub static MM_TC_ONLY_64K_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-277 (C-168 p.3, cyber-gpu `b1dba96`, note P3j): with [`MM_TC_64K_IN_CYCLE`] and the `mm_tc_v9` companions, v8n, v8r
/// and the six `mm_tc_v9` programs run once more at the 100 KiB shared-memory step (QMD MIN = TARGET = MAX = 26), right
/// after their 64 KiB run, in the same cycle. Off by default.
pub static MM_TC_100K_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-279 (C-168 p.3, cyber-gpu `0665360`, `docs/C-168_OS521_100K.md` §3.2): the short dW row — among the big sets only
/// `qkv-513-dw`, among the companions only v8n, v8r, `mm_tc_v9_tn`, `mm_tc_v9n_tn`. Set only by the cycle
/// (`test-placa … --mm-tc-dxdw --mm-tc-doar-64k --mm-tc-doar-dw`) and, in the test build, by `gpu mm-tc-sim doardw`. Off by default.
pub static MM_TC_ONLY_DW_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-284 (C-169 I2, cyber-gpu note `B1_mm-s8.md`): the int8 matmul `mm_s8` (50 small sets, then qkv-513 / -dx / -dw,
/// bit for bit against `mm_s8_ref`) right before the `mm_tc` probe. Set only by the cycle (`test-placa … --mm-tc …
/// --mm-tc-s8`) and, in the test build, by `gpu mm-tc-sim s8`. Off by default.
pub static MM_TC_S8_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-286 (C-169 I3, cyber-gpu note `C-169_I3_mm-s8-v9.md`, `a66d508`): the int8 matmul on the v9 skeleton
/// (`mm_s8_v9n_nt`, then `mm_s8_v9_nt` for comparison; small sets, then qkv / dX / dW whole, bit for bit against
/// `mm_s8_ref`) right before the `mm_tc` probe (after `mm_s8` when that is asked too). Set only by the cycle
/// (`test-placa … --mm-tc … --mm-tc-s8-v9`) and, in the test build, by `gpu mm-tc-sim s8v9`. Off by default.
pub static MM_TC_S8V9_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-290 (C-168 v10 F2, cyber-gpu note `C-168_V10_F1_mm-tc-f16.md`, `2a20086`): `mm_tc_v10n_nt` / `mm_tc_v10_nt` (A and B
/// read as f16 copies) on the note's small sets bit for bit against `mm_tc`, then qkv-513 @100k beside `mm_tc_v9n_nt` /
/// `mm_tc_v9_nt`, right before the `mm_tc` probe (after `mm_s8` / `mm_s8_v9` when those are asked too). Set only by the
/// cycle (`test-placa … --mm-tc … --mm-tc-f16`) and, in the test build, by `gpu mm-tc-sim f16`. Off by default.
pub static MM_TC_F16_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-294 (C-168 v10 F4a, cyber-gpu note `C-168_V10_F4a_dxdw.md`, `34ef008`): dX `mm_tc_v10_nn` / `mm_tc_v10n_nn_t2` and dW
/// `mm_tc_v10_tn` / `mm_tc_v10n_tn_t2` (A and B read as f16 copies) on the note's 24 small sets bit for bit against `mm_tc`,
/// then `qkv-513-dx` / `qkv-513-dw` @100k beside the v9 martors, right before the `mm_tc` probe (after the `_nt` one when
/// asked too). Set only by the cycle (`test-placa … --mm-tc … --mm-tc-f16-dxdw`) and, in the test build, by
/// `gpu mm-tc-sim f16dxdw`. Off by default.
pub static MM_TC_F16_DXDW_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-297 (C-169 S2, cyber-gpu note `C-169_S2_rand-8biti.md`, `997b1cc`): the short 8-bit row — the launch lists of
/// `q8_linear` (`q8_rows`, `q8_colmax`, `q8_cols_t`, `q8_rescale`, `mm_s8_v9n_nt` / `mm_s8_v9n_nt_rs`) on the note's small sets
/// bit for bit against the oracle, then qkv / fc / proj at lot 6 (fused = chain, the time of every launch), right before
/// the `mm_tc` probe. Set only by the cycle (`test-placa … --mm-tc … --q8-s2`) and, in the test build, by
/// `gpu mm-tc-sim q8s2`. Off by default.
pub static Q8_S2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-336 (C-169 §63, cyber-gpu note `C-169_S63_mm-s8-desparte.md`, `42ea226`): the split probe of `mm_s8_v9n_nt_rs` —
/// D0 (the step's program, whole shape), D1 (the same with k = 64) and D2 (`mm_s8_v9n_nt_rs_ns`, k = 64, the probe
/// sentinel: nothing written) on the 8 shapes of the 8-bit step at lot 6, @100k, the median of 20 launches each; first the
/// small sets of D0 bit for bit and D2's "C untouched" in RAM. Right before the `mm_tc` probe. Never in the step. Set only
/// by the cycle (`test-placa … --mm-tc … --mm-s8-desparte`) and, in the test build, by `gpu mm-tc-sim s8desparte`. Off by
/// default.
pub static MM_S8_SPLIT_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-340 (C-169 §70, cyber-gpu note `C-169_S70_mm-s8-pp.md`, `f6c6318`): with [`MM_S8_SPLIT_IN_CYCLE`], D3 too — the
/// persistent `mm_s8_v9n_nt_rs_pp` (`grid_pp`, `cbuf_rs_pp`) bit for bit on the small sets (plus one of 216 tiles), then on
/// the 8 shapes beside D0. Set only by the cycle (`… --mm-s8-desparte --mm-s8-d3`) and, in the test build, by
/// `gpu mm-tc-sim s8d3`. Off by default.
pub static MM_S8_D3_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-338 (C-173 3a, cyber-gpu note `C-173_3a_proba-gol.md`, `69c93fe`): the gap probe right after `i10-cost-lansare` —
/// the same `add64` QMD, four series of 64 launches in one submission (nothing / the step's full cache invalidation /
/// global data only / nothing), `kl gol …` rows. Nothing new for the board; never in the step. Set only by the cycle
/// (`test-placa … --proba-gol-lansari`) and, in the test build, by `gpu proba-gol-sim on`. Off by default.
pub static GAP_PROBE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-298 (after os-542: fc / proj ran after the max-speed request had expired): the max-speed request sent again before
/// each large shape of `--q8-s2` (the same command as `--viteza-513`, through the same lent GSP-RM queues). Set only by
/// the cycle (`test-placa --tablou-viteza … --mm-tc … --q8-s2 --q8-s2-viteza`) when DECIZII.md holds Adrian's decision.
pub static Q8_S2_BOOST_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-299 (centre 1 Dec 11:30, after the second `--q8-s2` was identical to the microsecond): the three large shapes of
/// `--q8-s2` in the reverse order (proj -> fc -> qkv), so one row tells whether the slowness of fc / proj follows the
/// shape (qkv stays ~1 ms) or the order / the VRAM blocks taken later (qkv becomes slow). Set only by the cycle
/// (`test-placa … --mm-tc … --q8-s2 [--q8-s2-viteza] --q8-s2-invers`) and, in the test build, by
/// `gpu mm-tc-sim q8s2invers`. Off by default.
pub static Q8_S2_REVERSE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-279 (C-168 p.3, cyber-gpu `0665360`, note P3l): the three diagnostic programs and their martor `mm_tc_v9n_nt` on
/// qkv-513 with the tiled operands, after the probe's sets, at 64 KiB (and 100 KiB with [`MM_TC_100K_IN_CYCLE`]). Set only by
/// the cycle (`test-placa … --mm-tc --mm-tc-diag --mm-tc-64k`) and, in the test build, by `gpu mm-tc-sim diag`. Off by default.
pub static MM_TC_DIAG_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-347 (C-180 step 1, cyber-gpu `df25557`, note `C-180_d3h_proba`): `mm_tc_d3h` / `mm_tc_d3p` (f16 sums, time only) in the
/// diagnostic part, right after their baseline `mm_tc_d3_noldg`, at 64 KiB (and 100 KiB), on the tiled operands moved into
/// [0, 1]; judged by `mm_tc_diag::loop_ran`, not by bits. Set only by the cycle (`… --mm-tc-diag --mm-tc-64k --mm-tc-100k
/// --proba-d3h`) and, in the test build, by `gpu mm-tc-sim d3h`. Off by default.
pub static PROBA_D3H_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-141 (C-161 point 4, cyber-gpu `44a4d16`): the tiled training attention probe (`attn_fwd_tile` → `attn_back_tile0`
/// → `attn_back_tile` on 5 small sets + `atentie-513-b4` for the time), after `kronos --gpu`'s texts (and after the other
/// probes when asked). Set only by the cycle when the list asks for it (`test-placa … --atentie-placi`) and, in the test
/// build, by `gpu atentie-placi-sim on`. Off by default.
pub static ATTN_TILE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-149 (cyber-gpu note C-157_P2m): with the tiled attention probe, after the old chain on every set, the second
/// generation (`attn_fwd_tile2` → `attn_back_tile0_2` → `attn_back_tile_2`) on the same buffer, judged with the same
/// margins and compared word for word with the old. Set only by the cycle (`test-placa … --atentie-placi --atentie2`)
/// and, in the test build, by `gpu atentie2-sim on`. Off by default.
pub static ATTN_TILE2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-160 (cyber-gpu note C-157_P2n, `d885efd`): after the second generation, the third (`attn_fwd_tile3` →
/// `attn_back_tile0_3` → `attn_back_tile_3`, branch-free global loads) on the same buffer, judged with the same margins,
/// compared word for word with the first and timed beside the second. Only with [`ATTN_TILE2_IN_CYCLE`]. Set only by the
/// cycle (`test-placa … --atentie-placi --atentie2 --atentie3`) and, in the test build, by `gpu atentie3-sim on`.
pub static ATTN_TILE3_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-168 (cyber-gpu note C-157_P2q, commit `c5645e9`): the fourth generation (`attn_fwd_tile3` → `attn_back_tile0_3` →
/// `attn_back_tile_4`, only the last program new) after the third, in the same probe, on the same buffer. Set only by
/// the cycle (`test-placa … --atentie-placi --atentie2 --atentie3 --atentie4`) and, in the test build, by
/// `gpu atentie4-sim on`. Off by default.
pub static ATTN_TILE4_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-227 (cyber-gpu note C-157_P2zm, commit `3c6fa3b`): `attn_back_tile_tc` and `attn_back_tile_tc16` (dQ, dK, dV on
/// the tensor cores, f16 inputs) after the newest tiled chain (`_3` or `_4`), in the same probe, on the same P / dS.
/// Set only by the cycle (`test-placa … --atentie-placi --atentie2 --atentie3 [--atentie4] --atentie-tc`) and, in the
/// test build, by `gpu atentie-tc-sim on`. Off by default.
pub static ATTN_TC_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-233 (cyber-gpu note C-157_P2zq, commit `4293b5c`): with [`ATTN_TC_IN_CYCLE`], `attn_back_tile_tc16_v4` and
/// `attn_back_tile_tc16_v4pf` after tc16, on the same P / dS, only on the aligned sets, compared word for word with tc16
/// (`test-placa … --atentie-tc --atentie-tc16-v4`; in the test build `gpu atentie-tc-sim on v4`). Off by default.
pub static ATTN_TC_V4_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-234 (cyber-gpu note C-157_P2zs, commit `f6ce737`): with [`ATTN_TC_IN_CYCLE`], `attn_back_tile0_tc` (dS of the
/// attention with dP = dO·Vᵀ on the tensor cores) after the tensor-core dQ / dK / dV programs, on the same P / dO / V,
/// beside the newest chain's `attn_back_tile0_*` (F32): exact words against `gpu_compute::attn_tc::back0_model`, the
/// distance from the F32 dS, NaN left under the diagonal, the times (`test-placa … --atentie-tc [--atentie-tc16-v4]
/// --atentie-tc0`; in the test build `gpu atentie-tc-sim on tc0`). Off by default.
pub static ATTN_TC0_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-235 (cyber-gpu note C-157_P2zt, commit `62197c0`): with [`ATTN_TC0_IN_CYCLE`], `attn_back_tile0_tc_v4` (the same dS
/// with 128-bit loads / stores) after `attn_back_tile0_tc`, on the same inputs, only on the aligned sets, word for word
/// against tc (`test-placa … --atentie-tc0 --atentie-tc0-v4`; in the test build `gpu atentie-tc-sim on tc0-v4`). Off by default.
pub static ATTN_TC0_V4_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-238 (cyber-gpu note C-157_P2zw, point 3, commit `8125211`): with [`ATTN_TC_IN_CYCLE`], every tensor-core dQ / dK /
/// dV program of the probe once more with the shared-memory step at 64 KiB (the step the mixed #513 step runs them at),
/// word for word against today's run, with the times (`test-placa … --atentie-tc … --atentie-tc-64k`; in the test build
/// `gpu atentie-tc-sim on 64k` / `v4-64k`). Off by default.
pub static ATTN_TC_64K_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-262 (C-168 point 4, cyber-gpu note C-168_P4a, commit `b060477`): after the tiled attention probe, `attn_fwd_tc`
/// (the attention forward on the tensor cores) beside `attn_fwd_tile3` on its own aligned sets + `atentie-513-b4`. Set
/// only by the cycle (`test-placa … --atentie-placi --atentie2 --atentie3 … --atentie-fwd-tc`) and, in the test build,
/// by `gpu atentie-fwd-tc-sim on`. Off by default.
pub static ATTN_FWD_TC_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-161 (C-157, cyber-gpu `9359f21`): the RAM ↔ VRAM probe with the copy engine — the copy object allocated on the
/// work channel right after I9 (one RM message), then, after `kronos --gpu`'s texts, one submission of copies host RAM ↔
/// VRAM timed and checked byte for byte (`kt ramvram …`). Set only by the cycle (`test-placa … --ram-vram`) and, in the
/// test build, by `gpu ram-vram-sim on`. Off by default.
pub static RAM_VRAM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-163 (C-157, cyber-gpu `ab9b537`, note C-157_ADAM_RAM): the small golden step with AdamW's m and v in host RAM,
/// brought to the board piece by piece by the copy engine (`adam_ram`), beside today's tiled plan, after the RAM ↔ VRAM
/// probe (and only if it passed, when both are asked). Needs the copy object (allocated right after I9 when this or
/// [`RAM_VRAM_IN_CYCLE`] is set). Set only by the cycle (`test-placa … --ram-vram --adam-ram`) and, in the test build,
/// by `gpu adam-ram-sim on`. Off by default.
pub static ADAM_RAM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-589 (C-210 M-1 p. 2a, cyber-gpu `1599999`): AdamW's state in host RAM (the forms V and MV) on the mixed step with the
/// accumulation and the shared chain zones, beside the state on the board, after the RAM ↔ VRAM probe (only if it
/// passed). Set only by the cycle (`test-placa … --ram-vram [--adam-ram] --stare-ram`) and, in the test build, by
/// `gpu stare-ram-sim on`. Off by default.
pub static STATE_RAM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-596 (C-210 nota 18:40 p. 4): test build only, with [`STATE_RAM_IN_CYCLE`]: right before the state of the probe is
/// asked for, every free frame below 4 GiB is taken (and given back after), as on the workstation of 23 Dec 18:35 where
/// no 752 MiB were left there; the state must then come from above 4 GiB. Set by `gpu stare-ram-sim jos`. Off by default.
pub static STATE_RAM_LOW_FULL: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-597 (C-210 nota 18:40 p. 4, M-2 "P comun", cyber-gpu `253b531`): the shared-P probe after the RAM ↔ VRAM probe (only
/// if it passed): 12 × 768 at 6 × 4 with a P per layer (the reference) and with the shared P (`Plan::new_p_only_tiles3`),
/// then 26 × 768 at 3 × 8 with the shared P, nothing in RAM; a probe of its own, not beside M-1. Set only by the cycle
/// (`test-placa … --ram-vram [--adam-ram] --p-comun`) and, in the test build, by `gpu p-comun-sim on`. Off by default.
pub static P_ONLY_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-164 (C-161, command-center note of 23 Nov 18:16): the whole training step of `antrenare mini` (Kronos's vocabulary,
/// the small model, batch 2 × 32) done by the board's list on the board, after `kronos --gpu`'s texts and every other
/// probe, with Cyber-GPU's CPU oracle beside it at every step. Set only by the cycle (`test-placa … --antrenare-mini`)
/// and, in the test build, by `gpu antrenare-mini-sim on`. Off by default.
pub static TRAIN_MINI_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-167 (center's note 23 Nov 23:36, cyber-gpu note C-160_P7f): with [`TRAIN_MINI_IN_CYCLE`], the same step as the
/// mixed list — every matmul on `mm_tc` (f16 inputs, f32 sums, loss scale `LOSS_SCALE`). Set only by the cycle
/// (`test-placa … --antrenare-mini --mixt`) and, in the test build, by `gpu antrenare-mini-sim mixt`. Off by default.
pub static TRAIN_MINI_MIXED_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-169 (center's note 23 Nov 23:36 point 2, cyber-gpu note C-160_P8): with [`TRAIN_MINI_IN_CYCLE`], the same F32
/// step with the resident arena — made once in VRAM, only the batch up and the losses + norm down per step. Set only by
/// the cycle (`test-placa … --antrenare-mini --vram`) and, in the test build, by `gpu antrenare-mini-sim vram`.
pub static TRAIN_MINI_VRAM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-175 (cyber-gpu `d3d1ddd` + `f170042`; P6-170 in SIMULARE): with [`TRAIN_MINI_VRAM_IN_CYCLE`], the resident run
/// twice from the same state — without gluing, then with `ln_back_res` + `mm_train_gelu` glued into the step — compared
/// bit for bit. Set only by the cycle (`test-placa … --antrenare-mini --vram --pas-lipit`) and, in the test build, by
/// `gpu antrenare-mini-sim vram-lipit`. Off by default.
pub static TRAIN_MINI_FUSED_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-172 (command-center note of 23 Nov 23:36, point 3): with [`TRAIN_MINI_VRAM_IN_CYCLE`] (and after it passed), the
/// training step of Kronos #513 with the resident arena in VRAM (uploaded in 64 MiB pieces, the step in parts). Set only
/// by the cycle (`test-placa … --antrenare-mini --vram --antrenare-513`) and, in the test build, by `gpu
/// antrenare-mini-sim vram-513`. Off by default.
pub static TRAIN_513_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-185 (cyber-gpu `9a71427`, note C-157_P2v): with [`TRAIN_513_IN_CYCLE`], #513's step built with
/// `Plan::new_tiles3` (the third-generation tiled attention, on the board since os-375) instead of `Plan::new`. Set only
/// by the cycle (`test-placa … --antrenare-513 --placi3`) and, in the test build, by `gpu antrenare-mini-sim
/// vram-513-placi3`. Off by default.
pub static TRAIN_513_TILES3_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-188 (cyber-gpu `4042ce9`, note C-157_P2x step 2): with [`TRAIN_513_TILES3_IN_CYCLE`], #513's `mm_train` launches on
/// `mm_train_tile` (`Plan::with_mm_tile`: the same cbuf, the same bits in SIMULARE). Set only by the cycle (`test-placa …
/// --antrenare-513 --placi3 --mm-placi`) and, in the test build, by `gpu antrenare-mini-sim vram-513-placi3-mm`. Off by
/// default.
pub static TRAIN_513_MM_TILE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-189 (cyber-gpu `ffdb679`, note C-157_P2y): with [`TRAIN_513_MM_TILE_IN_CYCLE`], #513's `colsum` launches split over
/// rows (`Plan::with_colsum_split`: `colsum_part` + `colsum` over the partial sums, a work zone after the arena; not the
/// same bits, judged against the oracle as before). Set only by the cycle (`test-placa … --placi3 --mm-placi
/// --colsum-impartit`) and, in the test build, by `gpu antrenare-mini-sim vram-513-placi3-mm-cs`. Off by default.
pub static TRAIN_513_COLSUM_SPLIT_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-193 (cyber-gpu `2289b2e`, note C-165_mm-tile-gelu): with [`TRAIN_513_MM_TILE_IN_CYCLE`], #513's step glued
/// (`with_fused_back().with_fused_gelu()`) with its "proj-dX+gelu" products on `mm_train_tile_gelu`
/// (`Plan::with_mm_tile_gelu`; the same bits as `mm_train_gelu`). Set only by the cycle (`test-placa … --mm-placi
/// --lipit-placi`) and, in the test build, by `gpu antrenare-mini-sim vram-513-placi3-mm-lipit`. Off by default.
pub static TRAIN_513_FUSED_TILE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-190 (cyber-gpu `a98298e`, note C-165_cursa-mm, decision H3): with [`TRAIN_513_MM_TILE_IN_CYCLE`], after #513's
/// steps, the night race of `mm_train_variants::VARIANTS` on every `mm_train` shape of the step, against the witness
/// `mm_train_tile`. Set only by the cycle (`test-placa … --mm-placi [--colsum-impartit] --cursa-mm`) and, in the test
/// build, by `gpu antrenare-mini-sim vram-513-cursa`. Off by default.
pub static TRAIN_513_RACE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-195 (cyber-gpu `edc3ae3`, note C-165_os413_64x64k8, proposal 3): with [`TRAIN_513_RACE_IN_CYCLE`], instead of the
/// big race, only the witness and `mm_tv_64x64k8` on the qkv shape, mapped with the tail page. Set only by the cycle
/// (`test-placa … --cursa-mm --proba-64k8`) and, in the test build, by `gpu antrenare-mini-sim vram-513-proba64`.
pub static TRAIN_513_PROBE_64K8_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-201 (cyber-gpu `54f5ab8`, note C-165_proba-ocuparii): with [`TRAIN_513_RACE_IN_CYCLE`], instead of the big race,
/// the occupancy probe on the qkv shape (`occupancy::PROBE`: 10 runs with the QMD's SM shared-memory step chosen). Set
/// only by the cycle (`test-placa … --cursa-mm --ocupare`) and, in the test build, by `gpu antrenare-mini-sim vram-513-ocupare`.
pub static TRAIN_513_OCCUPANCY_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-205 (cyber-gpu `8b6a72d`, note C-165_treapta-pe-pas; os-423 occupancy probe: H1): with
/// [`TRAIN_513_MM_CHOICE_IN_CYCLE`], #513's step packed with one SM shared-memory step for every launch
/// (`train_step::step_best_sm_step` + `pack_with_sm_step`). Set only by the cycle
/// (`test-placa … --mm-alegere --treapta-pas`) and, in the test build, by `gpu antrenare-mini-sim vram-513-treapta`.
pub static TRAIN_513_SM_STEP_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-208 (centre note 25 Nov 14:40, point 2: the big batch): #513's batch (sequences of 512 per step) asked by the
/// cycle's `--lot-513 N` (1..=16); 0 = the default (2, as since os-386). Set only by the cycle and, in the test build,
/// by `gpu antrenare-mini-sim lot513 <N>`. If the arena of N does not fit, the step falls back to 2 and says why.
pub static TRAIN_513_BATCH: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-409 (C-191 nr. 2, SG-1 b: the long F7 trial): #513's number of steps asked by the cycle's `--pasi-513 N`
/// (10..=2000); 0 = the default (10 on the board, 2 in SIMULARE). With `--date-reale`, steps 1-10 keep S141's positions
/// (checked against `loturi.i64`) and the oracle; the later steps go on with the same generator (seed 1134). Set only by
/// the cycle and, in the test build, by `gpu pasi513-sim <N>` (SIMULARE runs at most `SIM_STEPS_513_MAX` of them).
pub static TRAIN_513_STEPS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Z4-2 (e25-revizie-os), test build only: the free room (MiB) the checkpoint disk pretends to have (0 = its real one;
/// in SIMULARE `/tmp` has none, so nothing is checked). Set by `gpu loc513-sim <MiB>`.
#[cfg(feature = "test-gpu-sim")]
pub static TRAIN_513_FREE_MIB: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// P6-410 (C191-2b, SG-1 a: the F7 cause probe, note Cyber-GPU C-192_F7_pachet): after each of #513's steps 1-10, the
/// gradient buffer (before clipping) copied back to RAM and its norm on each of the 75 groups (`f7_long::grad_groups`)
/// written as `norme-grupuri pas <k>: …`. Set only by the cycle (`test-placa … --pasi-513 N --norme-grupuri`) and, in the
/// test build, by `gpu norme513-sim <0|1>`.
pub static TRAIN_513_GROUP_NORMS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-426 (C191-7 step 3, ~2 h; Adrian 9 Dec 19:04 "antrenari din ce in ce mai lungi", `--punct-la` / `--reia` named in the
/// centre's note at C-191): every this many of #513's steps (and after the last), the weights and AdamW's m and v copied
/// VRAM -> RAM and written as a checkpoint (`punct_control`, safe rewrite, in pieces) at `gpu_i14::CKPT_513_PATH`; a run
/// of the same row that finds an unfinished checkpoint of its own continues from it (bit for bit the same steps). 0 = off.
/// Set only by the cycle (`test-placa … --pasi-513 N --punct-513 M`) and, in the test build, by `gpu punct513-sim`.
pub static TRAIN_513_CKPT_EVERY: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-426: test build only (`gpu punct513-sim <M> <K>`): the simulated power cut — the steps stop after step K (the
/// checkpoint of the last multiple of M before it stays on the disk). 0 = no cut. Never set by the cycle.
pub static TRAIN_513_CKPT_CUT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Z4-2 part 2 (e25-revizie-os `CONSTATARI.md`): test build only (`gpu punct513-esec-sim <K>`): the checkpoint after step K
/// is not written (its save returns an error, as a full disk would), so the run's stop at its first failed checkpoint can
/// be seen in QEMU. 0 = none. Never set by the cycle; ignored on the board.
pub static TRAIN_513_CKPT_FAIL: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-471 (C-201 p.1 b): a long #513 run of at most this many steps is a probe: its checkpoints go to
/// `gpu_i14::CKPT_513_PROBE_PATH` (`punct-proba.ck`), never to `punct.ck`, and it writes no model at its end. On the
/// board the most steps a row may ask without `--punct-513 M` (`ciclu::TRAIN_513_STEPS_NO_CKPT_MAX`, 30 min); in the
/// test build 0 (the small SIMULARE runs keep `punct.ck`) unless `gpu proba513-sim <N>` sets it.
#[cfg(not(feature = "test-gpu-sim"))]
pub static TRAIN_513_PROBE_MAX: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(crate::shell::ciclu::TRAIN_513_STEPS_NO_CKPT_MAX);
#[cfg(feature = "test-gpu-sim")]
pub static TRAIN_513_PROBE_MAX: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-435 (C-197, centre note 11 Dec 08:20: step 3 with Kronos's real recipe): #513's long run takes its learning rate
/// after the clock of a Kronos recipe (`reteta.json` of a start package → `KronosArgs` → `RunConfig::from_kronos` →
/// `ClockLr::at(seconds since step 1, budget)`: warm-up, peak, cool-down to 0, Kronos's own f64 arithmetic) instead of
/// the constant lr. On the board the recipe is `gpu_i14::PACHET_513_RETETA`; in SIMULARE the T433 fixture (S160_A_t38).
/// The seconds go into the checkpoint, so a resumed run continues on the same clock. Set only by the cycle
/// (`test-placa … --pasi-513 N [--punct-513 M] --rata-kronos`) and, in the test build, by `gpu rata513-sim <0|1>`.
pub static TRAIN_513_LR_KRONOS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-612 (C-210, centre notes 24 Dec 22:05 (a) / 22:39 (1)): with `--rata-kronos`, the recipe's clock counts steps, not
/// seconds: step k takes the rate at (k - 1) x `gpu_i14::LR_STEP_S_513` and the budget stop is reached after the same
/// number of steps, so two probes get the same rates bit for bit (the proof M / Z / O at bit level). Only without
/// checkpoints. Set only by the cycle (`… --rata-kronos … --rata-pe-pas`) and, in the test build, by `gpu rata513-sim 2`.
pub static TRAIN_513_LR_PER_STEP: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-435 f: test build only (`gpu buget513-sim <K>`): with `--rata-kronos`, the recipe's clock counts as having reached
/// its budget once step K is done (0 = the real clock), so the stop at the budget is the same on every SIMULARE run.
/// Never set by the cycle: on the board the stop comes from the clock itself (`now >= budget` before a step, as Kronos).
pub static TRAIN_513_BUDGET_SIM_STEP: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-435 b (C-197, centre note 11 Dec 10:55 (B)): #513's long run starts from the start weights of the Kronos package
/// (`start_f32.kgr`, KGR1 F32, the same 98 032 128 parameters as #513, initialised on the board by Kronos) instead of
/// #513's own golden-step weights from the stick; the file's SHA-256 = its `SHA256SUMS` line, the keys and the shape =
/// #513 and the recipe's. S141 / Q3 do not judge such a start (they start from #513's weights): step 1 is judged by the
/// loss at the start against ln V. On the board the package is `antrenare_mini::PACHET_513_DIR`; in SIMULARE a start
/// file made in memory. Set only by the cycle (`test-placa … --pasi-513 N [--punct-513 M] [--rata-kronos]
/// --start-pachet`) and, in the test build, by `gpu start513-sim <0|1>`.
pub static TRAIN_513_START_PACKAGE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-435 d (C-197, centre note 11 Dec 10:55 (B)): with the batch accumulation N = 2 ([`TRAIN_513_Q8_ACCUM2_IN_CYCLE`]) on
/// a long run, the two micro-batches of a step are two **different** batches drawn one after the other (Kronos's
/// `--lot 12 --adunare 2`: 2 x N windows per optimizer step), not the same batch twice. Micro-batch 0 (the chain on
/// `g = acc`) gets a batch area of its own per batch slot, after `acc` in the arena; micro-batch 1 keeps the plan's.
/// Oracle S141 / Q3 do not judge such steps (their batches are one lot); in SIMULARE the processor's oracle takes both
/// batches as one batch of 2 x N. Set only by the cycle (`test-placa … --pas-q8-adunare-2 … --pasi-513 N … --adunare-loturi`)
/// and, in the test build, by `gpu loturi2-sim <0|1>`.
pub static TRAIN_513_MICRO_DISTINCT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-447 (PLAN-OS 1.4, C-198; centre note 11 Dec 18:20: lot 12 does not fit, ~665 MiB short): with
/// [`TRAIN_513_MICRO_DISTINCT`], how many different micro-batches one optimizer step takes: 2 (`--adunare-loturi`, Kronos's
/// `--lot 12 --adunare 2` at lot 12) or 4 (`--adunare-loturi-4`: lot 6 x 4 = the same 24 windows per step, the memory of
/// lot 6) or 8 (`--adunare-loturi-8`, P6-602: lot 3 x 8, only over the shared zones). Micro-batch 0 = the chain on `g = acc`; micro-batches 1 … n-2 = the chain on `g`, then `acc = acc + g`
/// (Cyber-GPU `Accum::micro_mixed`); micro-batch n-1 = the plan's chain, `g = acc + g` and the optimizer on S·n. Every
/// micro-batch but the last has its own batch area, zones, tables and launch zone. Set only by the cycle and, in the
/// test build, by `gpu loturi2-sim <0|1|4|8>`.
pub static TRAIN_513_MICRO_N: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(2);

/// P6-458 (PLAN-OS 2.4, C-198; PREDARE Cyber-GPU `5f467b9`): #513's long run in 8 blocks of steps, A (no load) and B (the
/// screen's load of `gfx::ecran_sarcina`: the whole screen 10 times a second through the remote screen's encoder, nothing
/// sent), alternated, with the steps' thread pinned to a reserved processor; one row per block. Set by the cycle's
/// `--ecran-ab` and, in the test build, by `gpu ecran-ab-sim <0|1>`.
pub static TRAIN_513_SCREEN_AB: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-435 c (C-197, centre note 11 Dec 10:55 (B); Kronos's answer 11 Dec 17:15: the W2 data = the `CYBERDATE` data,
/// `index.json` SHA-256 `792e69dd…be29`): #513's long run takes its windows from the Kronos package's `ferestre.bin`
/// (KFE1: the start of every window in the order the Windows loop draws them) instead of the generator's draw, so the
/// OS run sees exactly Kronos's windows. The file's SHA-256 = its `SHA256SUMS` line, its header = the recipe's and the
/// run's (lot, adunare, context; K = 1: the patch phase is not on the board), the data's `index.json` = W2's. Not with
/// `--date-reale` (S141's draw). On the board the package is `antrenare_mini::PACHET_513_DIR`; in SIMULARE a window list
/// made in memory over the test disk's data. Set only by the cycle (`test-placa … --pasi-513 N … --ferestre-pachet`)
/// and, in the test build, by `gpu ferestre513-sim <0|1>`.
pub static TRAIN_513_WINDOWS_PACKAGE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-629 (R35-5 in SIMULARE): test build only (`gpu amprenta513-sim 1`): a run on the package's windows in SIMULARE
/// carries a data fingerprint (K5, P6-599) as on the board: the SHA-256 of the window list made in memory and of the
/// test disk's data line. Off (the default, `gpu amprenta513-sim 0`) a SIMULARE run signs as before K5, so a scenario can
/// write the kind of checkpoint the workstation's 88.000 is and resume it with the fingerprint on. Never read on the board.
pub static TRAIN_513_FINGERPRINT_SIM: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-587 (C-210, PROGRAM ×10 §1b step 0): #513's long run writes the loss of every window on the own disk
/// (`shell::pierderi_ferestre`: one file per checkpoint, read back), for Kronos's map of difficulty (E-1). Nothing new for
/// the board (the per-row losses every step already reads). Set only by the cycle (`test-placa … --ferestre-pachet
/// [--faza-bucati] --pierderi-ferestre`) and, in the test build, by `gpu pierderi513-sim <0|1>`. Off by default.
pub static TRAIN_513_WINDOW_LOSSES: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-600 (C-210, C-205 zones): the accumulation's micro-batches of #513 on one set of chain zones (the copy `acc = g`
/// after micro-batch 0), set by a board row ending in `--zone-comune` and, in the test build, by
/// `gpu zone-comune-sim <0|1>`. Off by default.
pub static TRAIN_513_SHARED_ZONES: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-600 (VITEZA nr. 4, PREDAREA Cyber-GPU 05cd07d): on the shared zones, micro-batches 1 … n−1 without the weight
/// copies (`grad_accum::weights_once`); a row ending in `--zone-comune --greutati-o-data`, or `gpu greutati-o-data-sim
/// <0|1>` in the test build. Off by default.
pub static TRAIN_513_WEIGHTS_ONCE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-613 (C-210 R-3, the sure part; PREDAREA Cyber-GPU d52979c): on the shared zones, `dlogits` (192 MiB at lot 6) and
/// `dwide` (36 MiB) out of the arena (`Plan::with_dead_zones_out`), both pointing into a guard window that has no page
/// behind it, and the final list checked once before step 1 (`dead_zones::check`; refused = "NU A RULAT", nothing sent).
/// A board row ending in `--zone-comune [--greutati-o-data] --fara-zone-moarte [--rata-pe-pas]`, or `gpu zone-moarte-sim
/// <0|1> [cap]` in the test build. Off by default.
pub static TRAIN_513_DEAD_ZONES_OUT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-622 (C-210 R-8, PREDAREA Cyber-GPU b6f38fa): every layer's P zone folded on 64 x 64 tiles (`Plan::with_folded_p`,
/// 72 -> 40,5 MiB per layer at #513 lot 6, -378 MiB in all) and the three folded attention programs put in every final
/// list (`attn_fold::finish_folded`; a refusal stops the start, nothing sent). Only on the token plan (the patch phase
/// stays unfolded). A board row with `--zone-comune [--greutati-o-data] [--fara-zone-moarte] --p-impaturit`, or `gpu
/// p-impaturit-sim <0|1>` in the test build. Off by default.
pub static TRAIN_513_P_FOLDED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-601 (C-210, the growth path on the board; PREDAREA Cyber-GPU 6fd4dce): the start model grown before the arena
/// (`model_mare::grow`, Spread: 12 -> 16 layers on the board, the small model 2 -> 4 in SIMULARE), over the shared zones;
/// a board row ending in `--zone-comune [--greutati-o-data] --mareste-16`, or `gpu mareste16-sim <0|1>` in the test build.
/// Off by default.
pub static TRAIN_513_GROW16: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// C-216 (e25-drum24, `DRUM-24.md` pasul 4): the same growth to 24 layers (`model_mare::grow`, Spread: 12 -> 24 one new
/// layer after every old one, 16 -> 24 one after every two), ONLY on a probe row (at most `TRAIN_513_PROBE_MAX` steps:
/// `punct-proba.ck`, no model); a board row ending in `--zone-comune [--greutati-o-data] --mareste-24`, or `gpu
/// mareste24-sim <0|1>` in the test build (the small model grows 2 -> 4 as with `--mareste-16`). Never with
/// `TRAIN_513_GROW16`. Off by default.
pub static TRAIN_513_GROW24: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// C-210 (centre notes 24 Dec 15:49 / 16:27; PREDAREA Cyber-GPU bed4c46, `nefinit::locate`): at a #513 step whose gradient
/// norm is not a number, before the stop, `g` (and `acc`, with the accumulation) are read back to RAM and the first tensor
/// with a NaN / infinity in the backward pass's order is named; the run sends no step ahead (so `g` is that step's) and
/// writes no checkpoint (the probe reads `punct.ck`, never writes it). Set only by a board row ending in `--nefinit-unde`
/// and, in the test build, by `gpu nefinit513-sim <0|1|K>`. Off by default; nothing new for the board (memory reads).
pub static TRAIN_513_NONFINITE_WHERE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// C-210 (15:49 / 16:27), SIMULARE only: the step (1-based; 0 = none) at which the test build plants a NaN norm and a NaN
/// in the copy of `g` read back (the simulator refuses non-finite f16 inputs, so the overflow itself cannot be made).
pub static TRAIN_513_NONFINITE_PLANT_SIM: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// C-210 (centre note 24 Dec 18:01, PREDAREA Cyber-GPU 1951888, probe (b) of `PAZA-NAN.md` §3): the loss scale S of
/// a #513 probe run (`--scara-513 <S>`, only right after `--nefinit-unde`, so nothing is written and nothing sent ahead);
/// 0 = today's `LOSS_SCALE_513` (16 384). Checked by `nefinit::probe_scale` (a power of two, 1 024 … 16 384) and, before
/// the first submission, by `nefinit::check_scale_pair` (the clipping threshold and 1/(S·n) at `res + 16` from the same
/// S). Set by a board row or, in the test build, by `gpu scara513-sim <0|S>`. Off by default.
pub static TRAIN_513_SCALE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// P6-634 (C-210 note 26 Dec 20:52 (ii), PREDAREA Cyber-GPU 522, `predictie_C-210_garda_creste_proba.md`): the step N of
/// the copy `antrenare punct-deoparte` put aside (`…/antrenare/deoparte/punct-513-pas<N>.ck`) that a `--nefinit-unde` run
/// resumes from instead of `punct.ck` (`--din-deoparte N`, only right after `--nefinit-unde`, so nothing is written:
/// the copy and `punct.ck` are only read). 0 = `punct.ck`, as today. Set by a board row or, in the test build, by
/// `gpu din-deoparte513-sim <0|N>`. Off by default; nothing new for the board (another file read).
pub static TRAIN_513_FROM_ASIDE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// P6-616 (C-210 notes 25 Dec 07:51 / 10:05, PREDAREA Cyber-GPU a35449e, `nefinit::{ScaleGuard, InvScaleWord}`; GR-1 …
/// GR-8, e25-revizie-motor GG-1 … GG-5): the guard P3 of a #513 run with the accumulation: before each step the 1/(S·n)
/// word at `res + 16` is written for the step's S and read back through the board, the lists are made at the step's S,
/// the last micro-batch is sent up to its `opt_step`, the norm and loss are read, and a norm that is not a number makes
/// the same step be redone at S / 2 (w, m, v untouched); S grows back after `GROW_AFTER` good steps; S and the guard's
/// counters go into the checkpoint. Set by a board row with `--garda-scara` and, in the test build, by
/// `gpu garda513-sim <0|1|K>`. Off by default; nothing new for the board (the same programs, one more submission).
pub static TRAIN_513_SCALE_GUARD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-633 (C-210, PREDAREA Cyber-GPU 521, GU-1 ... GU-3): the good steps after which the guard doubles S back (0 =
/// `nefinit::GROW_AFTER` 2 000, as today). Set by a board row with `--garda-scara --garda-creste N` (N in 100 ... 2 000).
/// Off by default; nothing new for the board (a comparison on the processor).
pub static TRAIN_513_GUARD_GROW_AFTER: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// P6-616, SIMULARE only: the step (1-based; 0 = none) whose first attempt the guard sees with a planted NaN norm (the
/// simulator cannot overflow f16 itself); with a plant, `grow_after` = 2 so the doubling back is also seen in a few steps.
pub static TRAIN_513_SCALE_GUARD_PLANT_SIM: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// P6-672, SIMULARE only: a planted stop of one part of a #513 step on two slots, `(step << 32) | (part << 16) | launch`
/// (all 1-based; 0 = none): the records of that part from that launch on are put back to 0 after the simulated board ran
/// it, so the wait ends as on the board's proba-24 of 29 Dec and the line "unde s-a oprit placa" is read. Set only by
/// `gpu oprire513-sim <pas> <parte> <lansare>` in the test build; never on the board.
pub static TRAIN_513_STOP_PLANT_SIM: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// P6-519 step 2 (C-198 step 1.9): the K of Kronos's patch phase for the next #513 run (0 = off: today's step on tokens).
/// SIMULARE only: set by `gpu bucati513-sim <0|4>` in the test build; on the board the run refuses it (4 programs that
/// never ran there: Adrian's separate "da").
pub static TRAIN_513_PATCH_K: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-519 step 4: the change of phase. The next #513 run on tokens must continue the checkpoint its recipe's patch phase
/// ended with (`gpu_i14::ckpt_513_after_patches`); without exactly that checkpoint it is refused before its first step.
/// SIMULARE only, as [`TRAIN_513_PATCH_K`]: set by `gpu bucati513-sim trecere <0|1>` in the test build (there it also
/// gives both phases the same small model); refused on the board.
pub static TRAIN_513_PHASE_CHANGE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-519 step 5: a row with Kronos's patch phase (`test-placa … --ferestre-pachet --faza-bucati`): the run takes the phase
/// its checkpoint is at (`shell::reluare::row_phase`): patches first, then, when the same row is run again, the tokens. Set
/// by the cycle and, in the test build, by `gpu bucati513-sim rand`; on the board since P6-564 (Adrian's "da", 21 Dec 08:31).
pub static TRAIN_513_PATCH_ROW: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-657 (C-210 note 28 Dec 14:58 (1), PF-4): the second of the recipe's clock at which the patch phase of a probe of the
/// `--faza-bucati` row ends (`--trecere-proba S`); 0 = the recipe's own end, as every row before. Set by the cycle and, in
/// the test build, by `gpu trecere513-sim S`.
pub static TRAIN_513_PATCH_END_PROBE_S: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// P6-663 (C-216 E, PREDAREA Cyber-GPU 540; nota V5 `nota-OS_C-210_V5_fara_acc.md`): the accumulation without the `acc` area
/// (`--adunare-fara-acc`): `g` holds the sum, micro-batches 1 … n−1 add into it (`finish_no_g`), checked before every
/// submission (`check_no_g`). Set by the cycle and, in the test build, by `gpu fara-acc-sim 1`.
pub static TRAIN_513_NO_ACC: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-670 (C-216 E b, PREDAREA Cyber-GPU R-4 pasul 2): one `act` zone for all layers (`Plan::with_act_recompute`; every
/// layer but the last rebuilds its own on the way back with `gelu_tr` mode 0). Only on the token plan over the shared
/// zones. Set by the cycle (`--act-comun`) and, in the test build, by `gpu act-comun-sim 1`. Off by default.
pub static TRAIN_513_ACT_SHARED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// P6-670 (R-4 pasul 3): one `h1` and one `h2` zone for all layers (`Plan::with_ln_recompute`; rebuilt with `ln_fwd`).
/// Set by the cycle (`--ln-comun`) and, in the test build, by `gpu ln-comun-sim 1`. Off by default.
pub static TRAIN_513_LN_SHARED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-261 (C-168 p.2): #513's step on Kronos's real data (`test-placa … --antrenare-513 … --date-reale`): #513's own start
/// weights from the stick (`antrenare_mini::REAL_513_DIR`), the batches drawn with seed 1134 as oracle S141, AdamW lr 5e-5,
/// judged against S141 on steps 1–10. Without the weights or the data the step does not run (the reason by name). Set
/// only by the cycle and, in the test build, by `gpu antrenare-mini-sim date-reale`. Off by default.
pub static TRAIN_513_REAL_DATA_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-196 (cyber-gpu `214be67` + `0c74b3c`, note C-165_cursa-mm steps 2-3; os-416 race): with
/// [`TRAIN_513_MM_TILE_IN_CYCLE`], #513's `mm_train` shapes on the variant the os-416 race picked
/// (`Plan::with_mm_choice`). Set only by the cycle (`test-placa … --mm-placi [--colsum-impartit] --mm-alegere`) and, in
/// the test build, by `gpu antrenare-mini-sim vram-513-placi3-mm-alegere`. Off by default.
pub static TRAIN_513_MM_CHOICE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-213 (cyber-gpu `8fe7637`, note C-165_valuri-alegerea-64k): with [`TRAIN_513_SM_STEP_IN_CYCLE`], #513's choice from
/// the waves model at 64 KiB (`wave_model::predicted_choice`) instead of the os-416 race. Set only by the cycle
/// (`test-placa … --mm-alegere --treapta-pas --mm-model`) and, in the test build, by
/// `gpu antrenare-mini-sim vram-513-mm-model`. Off by default.
pub static TRAIN_513_MM_MODEL_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-198 (cyber-gpu `1617228`, note C-165_pas-mixt-513): with [`TRAIN_513_MM_TILE_IN_CYCLE`], #513's mixed step — every
/// product of the model on `mm_tc`, the loss scale `LOSS_SCALE_513`. Set only by the cycle
/// (`test-placa … --mm-placi [--colsum-impartit] --mixt-513`) and, in the test build, by
/// `gpu antrenare-mini-sim vram-513-mixt`. Off by default.
pub static TRAIN_513_MIXED_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-215 (C-157 p.2, cyber-gpu note `C-157_P2zf_pas-mixt-rapid.md`, commit `a4c9db0`): with a mixed step (`--mixt` of
/// `antrenare mini` or `--mixt-513` of #513), its products go to the fast `mm_tc` programs (`mm_tc_v4` where it fits,
/// else `mm_tc_pf`) through `train_step::pack_mixed_fast`; #513's step also at the 64 KiB shared-memory step. Set only by
/// the cycle (`test-placa … --mixt --mixt-rapid` / `… --mixt-513 --mixt-513-rapid`) and, in the test build, by
/// `gpu antrenare-mini-sim mixt rapid` / `vram-513-mixt rapid`. Off by default.
pub static TRAIN_MIXED_FAST_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-216 (C-157, cyber-gpu `1ddf092`, note `C-157_P2zg_lot-prin-ram-mixt.md`, step 1): with #513's fast mixed step
/// ([`TRAIN_MIXED_FAST_IN_CYCLE`] + [`TRAIN_513_MIXED_IN_CYCLE`]), the batch written into pinned RAM and the losses + norm
/// read from there (`batch_ram::pack_mixed_fast_via_ram`: 5 copies in, the list, 2 copies out, all at the 64 KiB step)
/// instead of through the VRAM window. Set only by the cycle (`test-placa … --mixt-513 --mixt-513-rapid --lot-prin-ram`)
/// and, in the test build, by `gpu antrenare-mini-sim vram-513-mixt rapid ram`. Off by default.
pub static TRAIN_513_VIA_RAM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-217 (C-157, cyber-gpu `1ddf092`, note `C-157_P2zg_lot-prin-ram-mixt.md`, step 2): with [`TRAIN_513_VIA_RAM_IN_CYCLE`],
/// two batch slots (`Plan::with_batch_slots`), each with its own staging area, launch zone and records: the CPU prepares
/// step N+1 in one slot while the board runs step N from the other, and step N+1's parts are submitted as step N's parts
/// finish (never more than one step's pushbuffer in flight). Set only by the cycle (`test-placa … --lot-prin-ram
/// --doua-locuri`) and, in the test build, by `gpu antrenare-mini-sim vram-513-mixt rapid ram doua`. Off by default.
pub static TRAIN_513_SLOTS_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-231 (C-157, cyber-gpu `3c6fa3b` / `250c9b8`, notes `C-157_P2zm_atentia-tc.md` step 2 and `C-157_P2zp_os457.md`):
/// with #513's fast mixed step, the 12 `attn_back_tile_3` launches (dQ, dK, dV) moved onto `attn_back_tile_tc16`
/// (`train_step::attn_tc_list` + `pack_mixed_fast_attn` / `batch_ram::pack_mixed_fast_via_ram_attn`). Set only by the cycle
/// (`test-placa … --mixt-513-rapid [--lot-prin-ram [--doua-locuri]] --atentie-tc16`) and, in the test build, by
/// `gpu atentie-tc16-sim on`. Off by default.
pub static TRAIN_513_ATTN_TC16_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-237 (C-157, cyber-gpu `6e8b29a`, note `C-157_P2zv_attn-tc16-v4-legat.md`, after os-465): with
/// [`TRAIN_513_ATTN_TC16_IN_CYCLE`], every aligned dQ / dK / dV launch of #513's fast mixed step on
/// `attn_back_tile_tc16_v4` (`pack_mixed_fast_attn4` / `pack_mixed_fast_via_ram_attn4`), tc16 for the rest. Set only by the
/// cycle (`test-placa … --atentie-tc16 --atentie-v4`) and, in the test build, by `gpu atentie-tc16-sim on v4`. Off by default.
pub static TRAIN_513_ATTN_V4_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-241 (C-157, cyber-gpu `9b11018` / `5c83a80`, note `C-157_P2zu_attn0-tc-v4-legat.md`): with
/// [`TRAIN_513_ATTN_TC16_IN_CYCLE`], the 12 dS launches of #513's fast mixed step (`attn_back_tile0_3`) moved onto
/// `attn_back_tile0_tc_v4` where the shape is aligned, `attn_back_tile0_tc` for the rest (`attn0_tc_list` +
/// `pack_mixed_fast_attn4` with `Attn0Programs { tc, v4 }`). Set only by the cycle (`test-placa … --atentie-tc16
/// [--atentie-v4] --atentie-ds`) and, in the test build, by `gpu atentie-tc16-sim on [v4] ds`. Off by default.
pub static TRAIN_513_ATTN_DS_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-245 (C-157, cyber-gpu `34961eb`, note `C-157_P2zzf_mm-tc-v5-in-pas.md`, after os-476): with
/// [`TRAIN_513_ATTN_TC16_IN_CYCLE`], every aligned product of #513's fast mixed step on `mm_tc_v5` (12 KiB block, 4 blocks
/// per SM at 64 KiB; `pack_mixed_fast_attn5`), the rest as before. Set only by the cycle (`test-placa … --atentie-tc16
/// [--atentie-v4] [--atentie-ds] --pas-v5`) and, in the test build, by `gpu pas-v5-sim on`. Off by default.
pub static TRAIN_513_MM_V5_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-247 (C-157, cyber-gpu `1cb1846`, note `C-157_P2zzh_mm-tc-v6-in-pas.md`): with [`TRAIN_513_MM_V5_IN_CYCLE`], every
/// aligned product of #513's fast mixed step on `mm_tc_v6` first (`pack_mixed_fast_attn6`), `mm_tc_v5` kept loaded beside
/// it. Set only by the cycle (`test-placa … --pas-v5 --pas-v6`) and, in the test build, by `gpu pas-v6-sim on`. Off by
/// default.
pub static TRAIN_513_MM_V6_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-254 (C-157, cyber-gpu `3206d58`, note `C-157_P2zzr_os490-v7-in-pas.md`): with [`TRAIN_513_MM_V6_IN_CYCLE`], every
/// aligned product of #513's fast mixed step on `mm_tc_v7` first (`pack_mixed_fast_attn7`), `mm_tc_v5` / `mm_tc_v6` kept
/// loaded beside it. Set only by the cycle (`test-placa … --pas-v5 --pas-v6 --pas-v7`) and, in the test build, by
/// `gpu pas-v7-sim on`. Off by default.
pub static TRAIN_513_MM_V7_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-259 (C-168 p.3 G7, cyber-gpu `c74237a`, note `C-168_P3b_v8-in-pas.md`): with [`TRAIN_513_MM_V7_IN_CYCLE`], every
/// aligned product of #513's fast mixed step on the program `mm_tc_v8::pick` gives by waves among `mm_tc_v7`, `mm_tc_v8`
/// and `mm_tc_v8n` (`pack_mixed_fast_attn8`, the plan's rates until the board's). Set only by the cycle
/// (`test-placa … --pas-v7 --pas-v8`) and, in the test build, by `gpu pas-v8-sim on`. Off by default.
pub static TRAIN_513_MM_V8_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-264 (C-168 p.3, cyber-gpu `9805b5c`, note `C-168_P3e_garda-suma-lunga.md`): with [`TRAIN_513_MM_V8_IN_CYCLE`], every
/// aligned product of #513's fast mixed step with a sum of k >= `mm_tc_v8::LONG_K_OS503` goes back to `mm_tc_v7`
/// (`pack_mixed_fast_attn8k`). Set only by the cycle (`test-placa … --pas-v8 --pas-v8-garda`) and, in the test build, by
/// `gpu pas-v8-garda-sim on`. Off by default.
pub static TRAIN_513_MM_V8_LONG_K_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-265 (C-168 p.4 step 4, cyber-gpu `9428d34`, note `C-168_P4b_atentie-fwd-tc-in-pas.md`): with
/// [`TRAIN_513_MM_V8_IN_CYCLE`], every aligned `attn_fwd_tile3` launch of #513's fast mixed step on `attn_fwd_tc`
/// (`attn_fwd_tc_list` + `pack_mixed_fast_attn9`). Set only by the cycle (`test-placa … --pas-v8 [--pas-v8-garda]
/// --pas-atentie-fwd-tc`) and, in the test build, by `gpu pas-atentie-fwd-tc-sim on`. Off by default.
pub static TRAIN_513_ATTN_FWD_TC_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-266 (C-168 p.5 P5a, cyber-gpu `e127322`, note `C-168_P5a_rezidual-lipit-in-pas-rapid.md`): with
/// [`TRAIN_513_MM_V8_IN_CYCLE`], #513's fast mixed step planned with `Plan::with_fused_back` (per layer `ln_back_res`, the
/// os-415 program, instead of `ln_back` + `vadd` at "ln2" and "ln1"). Set only by the cycle (`test-placa … --pas-v8 …
/// --pas-rezidual-lipit`) and, in the test build, by `gpu pas-rezidual-lipit-sim on`. Off by default.
pub static TRAIN_513_FUSED_BACK_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-268 (C-168 p.5 P5b, cyber-gpu `ea9bfd9`, note `C-168_P5b_gelu-in-coada-rapida.md`): with
/// [`TRAIN_513_FUSED_BACK_IN_CYCLE`], #513's fast mixed step planned with `Plan::with_fused_gelu` too ("proj-dX" writes
/// GELU's backward itself, on `mm_tc_v7_gelu` / `mm_tc_v8_gelu` / `mm_tc_v8n_gelu`, `pack_mixed_fast_attn10`). Set only
/// by the cycle (`test-placa … --pas-rezidual-lipit --pas-gelu-lipit`) and, in the test build, by
/// `gpu pas-gelu-lipit-sim on`. Off by default.
pub static TRAIN_513_FUSED_GELU_FAST_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-269 (C-168 p.3 P3g, cyber-gpu `d6e4c7c`, note `C-168_P3g_v8r-in-pas.md`): with [`TRAIN_513_MM_V8_IN_CYCLE`], every
/// product the wave rule gives `mm_tc_v8` goes on `mm_tc_v8r` (the os-505 binary, 120 registers; `pack_mixed_fast_attn11`).
/// Set only by the cycle (`test-placa … --pas-v8 … --pas-v8r`) and, in the test build, by `gpu pas-v8r-sim on`. Off by default.
pub static TRAIN_513_MM_V8R_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-271 (C-168 p.5 P5c, cyber-gpu `835e36b`, note `C-168_P5c_gelu-inainte-in-coada-fc.md`): with
/// [`TRAIN_513_FUSED_GELU_FAST_IN_CYCLE`], #513's fast mixed step also glues GELU's forward into "fc"
/// (`Plan::with_fused_gelu_fwd`, the `geluf` variants of v7 / v8 / v8n, `pack_mixed_fast_attn12`; 12 launches fewer).
/// Set only by the cycle (`test-placa … --pas-gelu-lipit [--pas-v8r] --pas-gelu-inainte-lipit`) and, in the test build,
/// by `gpu pas-gelu-inainte-sim on`. Off by default.
pub static TRAIN_513_FUSED_GELU_FWD_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-272 (C-168 p.5 P5d, cyber-gpu `85e2fc7`, note `C-168_P5d_rezidual-inainte-in-coada.md`): with
/// [`TRAIN_513_FUSED_GELU_FAST_IN_CYCLE`], #513's fast mixed step also adds the forward residual in the tail of "out" /
/// "proj" (`Plan::with_fused_res_fwd`, the `_res` variants of v7 / v8 / v8n / v8r, `pack_mixed_fast_attn13`; 24 launches
/// fewer). Set only by the cycle (`test-placa … --pas-gelu-lipit [--pas-v8r] [--pas-gelu-inainte-lipit]
/// --pas-rezidual-inainte-lipit`) and, in the test build, by `gpu pas-rezidual-inainte-sim on`. Off by default.
pub static TRAIN_513_FUSED_RES_FWD_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-273 (C-168 p.5 P5e, cyber-gpu `8216512`, note `C-168_P5e_citiri-coada-inainte.md`): with
/// [`TRAIN_513_FUSED_GELU_FAST_IN_CYCLE`], #513's fast mixed step loads the `_pf` programs (tail reads issued one fragment
/// ahead) into the `_gelu` slots and, with [`TRAIN_513_FUSED_RES_FWD_IN_CYCLE`], into the `_res` slots too; same
/// launches, same QMDs, same bits. Set only by the cycle (`test-placa … --pas-gelu-lipit … --pas-coada-pf`) and, in the
/// test build, by `gpu pas-coada-pf-sim on`. Off by default.
pub static TRAIN_513_TAIL_PF_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-275 (C-168 p.3 P3i, cyber-gpu `157c397`, note `C-168_P3i_v9-in-pas.md`): with [`TRAIN_513_MM_V8_IN_CYCLE`],
/// #513's fast mixed step loads the three 128×64 `mm_tc_v9n` programs (`_nn` / `_nt` / `_tn`, SHA-256 of note P3h) and
/// packs with `pack_mixed_fast_attn14`: every plain product the wave rule gives `mm_tc_v8n` goes to the v9n program of
/// its TA / TB bits (the 128×128 ones stay 0: at #513 the rule picks no v8 / v8r). Set only by the cycle
/// (`test-placa … --pas-rezidual-inainte-lipit [--pas-coada-pf] --pas-v9`) and, in the test build, by
/// `gpu pas-v9-sim on`. Off by default. The note: on the board only after the `--mm-tc-v9` probe gave `mm_tc`'s bits.
pub static TRAIN_513_MM_V9_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-278 (C-168 p.3 P3k, cyber-gpu `d67e181`, note `C-168_P3k_pas-la-100k.md`): with
/// [`TRAIN_513_FUSED_RES_FWD_IN_CYCLE`], #513's whole fast mixed step goes out at the 100 KiB shared-memory step of GA10x
/// (`pack_mixed_fast_attn14_ga10x` / `batch_ram::pack_mixed_fast_via_ram_attn14_ga10x` with
/// `Some(qmd::SM_CONFIG_STEP_100K)`: `MIN = TARGET = MAX = 26` in every QMD, nothing else). With
/// [`TRAIN_513_MM_V9_IN_CYCLE`] too, `mm_tc_v9n_nn` / `mm_tc_v9n_nt` are loaded (os-521: both faster @100k than v8n / v8r
/// on their shape; `_tn` slower, address 0). Set only by the cycle (`test-placa … --pas-rezidual-inainte-lipit
/// [--pas-coada-pf] [--pas-v9] --pas-100k`) and, in the test build, by `gpu pas-100k-sim on`. Off by default.
pub static TRAIN_513_STEP_100K_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-280 (C-168 p.3 P3m, cyber-gpu `5aef559`, note `C-168_P3m_treapta-pe-lansare.md`): with
/// [`TRAIN_513_STEP_100K_IN_CYCLE`] and [`TRAIN_513_MM_V9_IN_CYCLE`], #513's fast mixed step takes the shared-memory step
/// per launch (`pack_mixed_fast_attn14_tiered` / `batch_ram::pack_mixed_fast_via_ram_attn14_tiered`, `V9Step::PerLaunch`):
/// 26 (100 KiB) only in the QMDs of the v9 launches, 17 (64 KiB) in the rest. Set only by the cycle
/// (`test-placa … --pas-v9 --pas-100k --pas-treapta` or `… --pas-treapta-ingust`) and, in the test build, by
/// `gpu pas-treapta-sim lat|ingust`. Off by default.
pub static TRAIN_513_TIER_PER_LAUNCH_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-280: with [`TRAIN_513_TIER_PER_LAUNCH_IN_CYCLE`], `wide_nt: true`: `mm_tc_v9_nt` (128x128, probed in os-517 /
/// os-521) is loaded too and takes the `_nt` products where the wave rule wins (in #513: the head). `--pas-treapta` only.
pub static TRAIN_513_TIER_WIDE_NT_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-281 (C-168 p.3 P3n, cyber-gpu `be1c428`, note `C-168_P3n_dw-lat.md`): with [`TRAIN_513_TIER_WIDE_NT_IN_CYCLE`],
/// dW goes on `mm_tc_v9n_tn` in #513's fast mixed step (os-523 short dW row: v9n_tn @100k beats v8n @64k). Set only by
/// the cycle (`test-placa … --pas-treapta --pas-dw-v9` or `… --pas-dw-lat`) and, in the test build, by
/// `gpu pas-dw-sim v9|lat`. Off by default.
pub static TRAIN_513_DW_V9_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-281: with [`TRAIN_513_DW_V9_IN_CYCLE`], also the wide `mm_tc_v9_tn` where `v9_wide_tn_wins` (in #513: the
/// head's dW), `V9TierWide { wide_tn: true }`. `--pas-dw-lat` only.
pub static TRAIN_513_DW_WIDE_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-282 (C-168 p.3 P3o, cyber-gpu `f1f8992`, note `C-168_P3o_dw-dupa-umplere.md`): with
/// [`TRAIN_513_DW_WIDE_IN_CYCLE`], pack #513's fast mixed step with the "after filling" wave rule
/// (`pack_mixed_fast_attn14_tiered_filled`): all narrow v9 launches go wide (os-523: `v9_tn` @100k 1.371 ms, the
/// fastest dW). `--pas-v9-plin` only (cycle) and `gpu pas-dw-sim plin` (test build). Off by default.
pub static TRAIN_513_DW_FILLED_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-285 (C-168 p.3 P3p, cyber-gpu `caa02a9`, note `C-168_P3p_nt-dupa-umplere.md`, replaces P3o): with
/// [`TRAIN_513_DW_WIDE_IN_CYCLE`], pack #513's fast mixed step with `pack_mixed_fast_attn14_tiered_nt_filled`: the qkv
/// `_nt` launches go wide after filling (as P3o), dW keeps the old whole-wave rule (as P3n; os-526: wide dW +0.98 ms).
/// `--pas-v9-nt-plin` only (cycle) and `gpu pas-dw-sim nt-plin` (test build). Off by default.
pub static TRAIN_513_NT_FILLED_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-293 (C-168 v10 F3b, cyber-gpu `43a11d3`, note `C-168_V10_F3b_pas-v10.md`): with [`TRAIN_513_NT_FILLED_IN_CYCLE`],
/// P3p's zone is finished by `v10_step::{plan, finish}`: the 13 `_nt` products on `mm_tc_v10*` (both operands read as
/// f16 copies), the 13 `ln_fwd` that feed them on `ln_fwd_h16`, 13 `f16_copy` at the start of the step.
/// `--pas-v10` only (cycle) and `gpu pas-dw-sim nt-plin-v10` (test build). Off by default.
pub static TRAIN_513_V10_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-301 (C-169 S4d, cyber-gpu `7a61c9e`, note `C-169_S4d_pas-q8.md`): with [`TRAIN_513_NT_FILLED_IN_CYCLE`] (and
/// instead of [`TRAIN_513_V10_IN_CYCLE`]), P3p's zone is finished by `q8_train::{plan, finish}`: the 4 Linear x 3 products
/// of every layer on the 8-bit programs (`mm_s8_v9n_nt_rs*`), their weights' int8 copies remade at the start of the step,
/// the roundings right before each product, the `ln_fwd` before qkv / fc on `ln_fwd_q8`.
/// `--pas-q8` only (cycle) and `gpu pas-dw-sim nt-plin-q8` (test build). Off by default.
pub static TRAIN_513_Q8_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-301 (C-169 S2b, same note §5): with [`TRAIN_513_Q8_IN_CYCLE`], every `q8_cols_t` of the step on `q8_cols_t_v2`
/// (`q8_train::finish_cols_t_v2`, the same QMD list and bits). `--pas-q8-v2` only (cycle) and `gpu pas-dw-sim
/// nt-plin-q8-v2` (test build). Off by default.
pub static TRAIN_513_Q8_V2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-317 (C-169 S2c, cyber-gpu `cc7cbd5`, note `C-169_S2c_q8-cols-t-v3.md`): with [`TRAIN_513_Q8_IN_CYCLE`], every
/// `q8_cols_t` of the step on `q8_cols_t_v3` (`q8_train::finish_cols_t_v3`, the same QMD list and bits as v2), in place
/// of v2. `--pas-q8-v3` only (cycle) and `gpu pas-dw-sim nt-plin-q8-v3` (test build). Off by default.
pub static TRAIN_513_Q8_V3_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-320 (C-169 S5-B, cyber-gpu `c65a349`, note `C-169_S5B_q8-rows-cm.md`): with [`TRAIN_513_Q8_IN_CYCLE`] over
/// `q8_cols_t` v2 / v3, the weight copies on `q8_rows_cm` (`q8_train::finish_rows_cm`: 96 launches in place of 144, the
/// same bits in SIMULARE). `--pas-q8-rcm` only (cycle) and `gpu pas-dw-sim nt-plin-q8-rcm` (test build). Off by default.
pub static TRAIN_513_Q8_RCM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-326 (C-169 S6, cyber-gpu `502ee0d`, note `C-169_S6_q8-dy-cm.md`): with [`TRAIN_513_Q8_IN_CYCLE`] over `q8_cols_t`
/// v2 / v3, the dY of every dX / dW pair read once (`q8_train::finish_dy_cm`: `q8_rows_cm` in the dX job, no
/// `q8_colmax(dY)` in the dW job; 48 launches fewer per step at #513, the same bits in SIMULARE). With
/// [`TRAIN_513_Q8_RCM_IN_CYCLE`] the weight copies stay on `q8_rows_cm` too. `--pas-q8-dy` only (cycle) and
/// `gpu pas-dw-sim nt-plin-q8-rcm-dy` (test build). Off by default.
pub static TRAIN_513_Q8_DY_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-327 (C-169 S7, cyber-gpu `34e9463`, note `C-169_S7_mm-s8-pf.md`): with [`TRAIN_513_Q8_IN_CYCLE`], the four products
/// of the 8-bit step (`mm_s8_v9n_nt_rs`, `_res`, `_geluf`, `_gelu`) on their `_pf` twins (`mm_s8_v9::PF_PROGRAMS`: the
/// ending's reads issued one piece ahead; the same QMD fields, the same bits in SIMULARE), loaded at the addresses
/// `q8_train::Q8Programs` gets. `--pas-q8-pf` only (cycle) and `gpu pas-dw-sim nt-plin-q8-rcm-dy-pf` (test build).
/// Off by default.
pub static TRAIN_513_Q8_PF_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-329 (C-173 1b, cyber-gpu `c8a8915`, note `C-173_1b_q8-wq.md`): with [`TRAIN_513_Q8_IN_CYCLE`] over `q8_cols_t`
/// v2 / v3, the int8 copies of all the weight matrices in 3 launches (`q8_wmax`, `q8_wscale`, `q8_wq` over one table,
/// `q8_train::finish_wq`) in place of 144; the same bits in SIMULARE. Never with [`TRAIN_513_Q8_RCM_IN_CYCLE`] /
/// [`TRAIN_513_Q8_DY_IN_CYCLE`] (the line refuses them together). `--pas-q8-wq` only (cycle) and
/// `gpu pas-dw-sim nt-plin-q8-wq-pf` (test build). Off by default.
pub static TRAIN_513_Q8_WQ_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-334 (C-173 1a step 1, cyber-gpu `85f11f3`, note `C-173_1a_q8-wqa.md`): with [`TRAIN_513_Q8_WQ_IN_CYCLE`], the
/// roundings of dY and X of every dX / dW pair on the same three programs (`q8_wmax`, `q8_wscale`, `q8_wq` over a 2-entry
/// table per pair, `q8_train::finish_wq_dyx`): 7 -> 5 launches per pair; the same bits in SIMULARE. Needs `-wq`.
/// `--pas-q8-wqa` only (cycle) and `gpu pas-dw-sim nt-plin-q8-wqa-pf` (test build). Off by default.
pub static TRAIN_513_Q8_WQA_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-335 (C-173 1a step 2, cyber-gpu `c1aac27`, note C-173_1a2_q8-cst): over the 8-bit step, the second pass of every
/// split column sum (98 `colsum` launches at #513) in one `colsum_tab` launch right before the first `gnorm`
/// (`q8_train::finish_cst`, a table of 3 KiB written once), the same bits in SIMULARE. `--pas-q8-cst` only (cycle) and
/// `gpu pas-dw-sim nt-plin-q8-wqa-cst-pf` (test build). Off by default.
pub static TRAIN_513_Q8_CST_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-337 (C-169 §65, cyber-gpu `1421e46`, note C-169_S65_q8-csw): over `-wqa` and `-cst`, the bias column sums of the
/// 48 dX / dW pairs done by the pair's own `q8_wmax_cs` (+ `q8_wscale_h`), the 48 bias `colsum_part` launches out
/// (`q8_train::finish_csw`), the same bits in SIMULARE. `--pas-q8-csw` only (cycle) and
/// `gpu pas-dw-sim nt-plin-q8-wqa-cst-csw-pf` / `nt-plin-q8-wqa-cst-csw-lns-pf` (test build). Off by default.
pub static TRAIN_513_Q8_CSW_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-337 (C-169 §67, cyber-gpu `0ff732d`, note C-169_S67_q8-lns): over `-cst` (with or without `-csw`), the 24
/// `ln_back_res` launches on `ln_back_res_cs`, which also make dgamma / dbeta on the way; the 24 LayerNorm `colsum_part`
/// launches out (`q8_train::finish_lns`), the same bits in SIMULARE. `--pas-q8-lns` only (cycle) and
/// `gpu pas-dw-sim nt-plin-q8-wqa-cst-lns-pf` / `nt-plin-q8-wqa-cst-csw-lns-pf` (test build). Off by default.
pub static TRAIN_513_Q8_LNS_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-340 (C-169 §70, cyber-gpu `f6c6318`, note C-169_S70_mm-s8-pp): the last rewrite of the 8-bit step — every product
/// still on plain `mm_s8_v9n_nt_rs` on the persistent `mm_s8_v9n_nt_rs_pp` (`q8_train::finish_pp`), the same bits in
/// SIMULARE; never with `-pf`. `--pas-q8-pp` only (cycle) and `gpu pas-dw-sim nt-plin-q8-wqa-cst-csw-lns-pp` (test build).
/// Off by default.
pub static TRAIN_513_Q8_PP_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-342 (C-169 §72 (U), cyber-gpu `84380c2`, note C-169_S72_q8-wsu): over `-wqa`, every `q8_wscale` launch of the 8-bit
/// step on `q8_wscale_u` (8 reads in flight; in the QMD only the address and the registers; `q8_train::finish_wsu` the
/// last rewrite), the same bits in SIMULARE; never with `-wsf`. `--pas-q8-wsu` only (cycle) and
/// `gpu pas-dw-sim nt-plin-q8-wqa-cst-wsu` (test build). Off by default.
pub static TRAIN_513_Q8_WSU_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-342 (C-169 §72 (F), cyber-gpu `74edfa0`, note C-169_S72_q8-wsf): over `-wqa`, every `q8_wmax` + `q8_wscale` pair
/// of the same table in one `q8_wmax_sc` launch (the last block of each strip makes its scales; strip counters in a
/// ~9 KiB VRAM area written at every making of the plan; `q8_train::finish_wsf` the last rewrite), the same bits in
/// SIMULARE; never with `-wsu`. `--pas-q8-wsf` only (cycle) and `gpu pas-dw-sim nt-plin-q8-wqa-cst-wsf` (test build).
/// Off by default.
pub static TRAIN_513_Q8_WSF_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-343 (C-169 §75, cyber-gpu `d1c50c6`, note C-169_S75_q8-rw): every `ln_fwd_q8` launch of the 8-bit step on
/// `ln_fwd_q8_w` and every `q8_rows` rounding on `q8_rows_w` (one warp per row, the row held in registers, no barrier,
/// no shared memory; `q8_train::finish_rows_w`, the very last rewrite: in the QMD only the program, the registers, the
/// block 256 -> 32 and the shared memory; the grid, the cbuf and the list unchanged), the same bits in SIMULARE.
/// `--pas-q8-rw` only (cycle) and `gpu pas-dw-sim nt-plin-q8-wqa-cst-rw` (test build). Off by default.
pub static TRAIN_513_Q8_RW_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-345 (C-169 §77 / §80, cyber-gpu `a0abc4a`, note C-169_S77_q8-pmax): the 24 producers of the `-wqa` pairs' dY / X
/// (`mm_s8_v9n_nt_rs_gelu` / `_geluf`) on their `_pm` twins, which also write the partial maxima, and the pairs'
/// `q8_wmax` (fewer blocks) / `q8_wscale` -> `q8_wscale_g` on a new table (`q8_train::finish_pmax`, after `finish_cst` /
/// `finish_pp`, before `finish_wsu` / `finish_rows_w`; list unchanged), the same bits in SIMULARE. Needs `-wqa`; never with
/// `-csw`, `-wsf` or `-pf`. `--pas-q8-pmax` only (cycle) and `gpu pas-dw-sim nt-plin-q8-wqa-cst-pmax` (test build). Off by
/// default.
pub static TRAIN_513_Q8_PMAX_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-366 pasul 3 (C-170 G3 b, cyber-gpu `2fbd9e4`, note C-170_G3_adunarea-cu-capul-v10): batch accumulation N = 2 on
/// `--pas-q8` — the arena grows by `acc` (`grad_accum::Accum::extra_bytes`) and the step chain's VRAM zones (8-bit zone,
/// the head's f16 copies, the `-wq` / `-wqa` / `-cst` / `-csw` / `-wsf` / `-pmax` areas) are mapped a second time, checked
/// for overlap and against the free VRAM. Nothing sets it yet (the cycle option comes with pas 5); off by default.
pub static TRAIN_513_Q8_ACCUM2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-346 (C-169 §81 / §83, cyber-gpu `ae0ea92`, note C-169_S81_q8-pmax2): [`TRAIN_513_Q8_PMAX_IN_CYCLE`] plus the 24
/// attention launches that write a pair's X / dY (`attn_fwd_tc` -> att of `out`, `attn_back_tile_tc16_v4` -> dqkv of `qkv`)
/// on their `_pm` twins (`Plan::pmax_area_attn` + `q8_train::finish_pmax_attn` in place of `pmax_area` + `finish_pmax`,
/// same place in the chain; list unchanged), the same bits as `-pmax` in SIMULARE. Needs `--pas-atentie-fwd-tc` and
/// `--atentie-v4` (else the step runs as `-pmax`, said). `--pas-q8-pmax2` only (cycle) and `gpu pas-dw-sim
/// nt-plin-q8-wqa-cst-pmax2` (test build). Off by default.
pub static TRAIN_513_Q8_PMAX2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-331 (C-173 (2) step A1, cyber-gpu `c2755d5`, note `C-173_A1_attn0-v5.md`): with [`TRAIN_513_ATTN_DS_IN_CYCLE`],
/// the step's dS slot (`Attn0Programs::v4`) gets `attn_back_tile0_tc_v5` in place of `attn_back_tile0_tc_v4` (the same
/// arguments, block, grid, shared memory and 56 registers; only the zeros right of the diagonal tile are no longer
/// written — nobody reads them). The `atentie-513` probe stays on v4. `--pas-atentie-v5` only (cycle) and
/// `gpu atentie-tc16-sim on [v4] ds v5` (test build). Off by default.
pub static TRAIN_513_ATTN_V5_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-333 (C-173 (2) step A2, cyber-gpu `61ffcc8`, note `C-173_A2_attn0-v6.md`): with [`TRAIN_513_ATTN_DS_IN_CYCLE`],
/// the step's dS slot (`Attn0Programs::v4`) gets `attn_back_tile0_tc_v6` (v5 without dP in memory: pass 2 recomputes
/// the dP tile and writes dS once; the same arguments, block, grid, shared memory and 56 registers). Never together with
/// [`TRAIN_513_ATTN_V5_IN_CYCLE`] (the same slot). The `atentie-513` probe stays on v4. `--pas-atentie-v6` only (cycle)
/// and `gpu atentie-tc16-sim on [v4] ds v6` (test build). Off by default.
pub static TRAIN_513_ATTN_V6_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-398 (C-173 p.3 step F1, cyber-gpu `cc77361`, note `C-173_F1_attn-fwd-f1.md`): with the step's `attn_fwd_tc`
/// (`--pas-atentie-fwd-tc`), its slot gets `attn_fwd_tc_f1` (S kept from pass 1, one product fewer per key tile; the
/// same arguments, block, grid and shared memory, 104 ≤ 120 registers, so today's QMD stays valid) and, with
/// `--pas-q8-pmax2`, the `_pm` slot gets `attn_fwd_tc_f1_pm`. `--pas-atentie-f1` only (cycle) and
/// `gpu atentie-tc16-sim … f1` (test build). Off by default.
pub static TRAIN_513_ATTN_F1_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-398 (C-173 p.3 step D1, cyber-gpu `ff742c6`, note `C-173_D1_attn-ds-f16.md`): with [`TRAIN_513_ATTN_DS_IN_CYCLE`]
/// and the step's `attn_back_tile_tc16_v4`, BOTH slots at once (else the numbers are wrong): the dS slot
/// (`Attn0Programs::v4`) gets `attn_back_tile0_tc_h16` (dS written in f16 half-rows; in place of v4 / v5 / v6) and the
/// `AttnTcFast::V4` slot gets `attn_back_tile_tc16_h16` (`_h16_pm` with `--pas-q8-pmax2`). Only when T is a multiple
/// of 64 (#513: T = 512). The `atentie-513` probe stays on today's programs. `--pas-atentie-h16` only (cycle) and
/// `gpu atentie-tc16-sim … h16` (test build). Off by default.
pub static TRAIN_513_ATTN_H16_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-405 (C-173 F step F-e, cyber-gpu `7501050`, note `C-173_Fe_pas-atentie-fa.md`): the 8-bit step's attention on
/// FlashAttention F7 — `Plan::with_flash` (lse in place of P), `step_mixed_flash`, the four programs
/// (`flash_step::FlashPrograms`) put in by `flash_step::finish_flash` as the LAST rewrite of the zone, then
/// `flash_step::splice_dsum` on the 8-bit chain's QMD list (one `attn_dsum` before every `attn_back_kv_fa`). Needs the
/// whole attention on the f16 circuits (`--atentie-tc16`, `-v4`, `-ds`, `--pas-atentie-fwd-tc`); refused with `-f1`,
/// `-h16`, `-v6`, `-pmax2`, the accumulation. The `atentie-513` probe is not run on a flash plan. `--pas-atentie-fa`
/// only (cycle). Off by default.
pub static TRAIN_513_ATTN_FA_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-302 (C-169 S4e, cyber-gpu `2ffe510`, note `C-169_S4e_pas-q8-v10.md`): with [`TRAIN_513_Q8_IN_CYCLE`], the tied head
/// (`inainte:logit`) on `mm_tc_v10_nt` too: `q8_train::plan_v10_head`, `v10_step::finish` first, then `q8_train::finish`
/// with `n_in + 1`. `--pas-q8-v10` only (cycle) and `gpu pas-dw-sim nt-plin-q8-v10` (test build). Off by default.
pub static TRAIN_513_Q8_V10_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-316 (C-169 F4q, cyber-gpu `f4a9de2`, note `C-169_F4q_pas-q8-cap-f16.md`): with [`TRAIN_513_Q8_V10_IN_CYCLE`], the
/// f16 head of the f16 path over the 8-bit step too: `v10_head` (cap-dW + cap-dX), `v10_xent16`, `v10_xent_o16` after
/// `v10_step::finish` and before `q8_train::finish`. `--pas-q8-cap` (cycle) / `gpu pas-dw-sim nt-plin-q8-v10-cap`.
pub static TRAIN_513_Q8_CAP_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-308 (C-168 v10 F4c-a, cyber-gpu `4f6aba9`, note `C-168_V10_F4c_cap.md`): with [`TRAIN_513_V10_IN_CYCLE`], the tied
/// head's backward on the F4a programs too: `inapoi:cap-dW` on `mm_tc_v10_tn`, `inapoi:cap-dX` on `mm_tc_v10n_nn_t2`
/// (not with [`TRAIN_513_V10_CAP_DW_ONLY_IN_CYCLE`]), one `f16_copy` of `dlogits` right after xent (`v10_head::{plan,
/// finish}` after `v10_step::finish`). `--pas-v10-cap` / `--pas-v10-cap-dw` (cycle) and `gpu pas-dw-sim nt-plin-v10-cap`
/// / `nt-plin-v10-cap-dw` (test build). Off by default.
pub static TRAIN_513_V10_CAP_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-308: with [`TRAIN_513_V10_CAP_IN_CYCLE`], only cap-dW moves (`dx = false`: cap-dX stays on `mm_tc_v7`).
pub static TRAIN_513_V10_CAP_DW_ONLY_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-309 (C-168 v10 F4d, cyber-gpu `52f81ea`, note `C-168_V10_F4d_xent-h16.md`): with [`TRAIN_513_V10_CAP_IN_CYCLE`],
/// `eroarea` on `xent_h16` (it writes the f16 copy of `dlogits` itself) and the head's `f16_copy` out of the step
/// (`v10_xent16::finish` after `v10_head::finish`). `--pas-v10-cap-x16` (cycle) / `gpu pas-dw-sim nt-plin-v10-cap-x16`.
pub static TRAIN_513_V10_X16_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-310 (C-168 v10 F4e, cyber-gpu `91ae844`, note `C-168_V10_F4e_xent-o16.md`): with [`TRAIN_513_V10_X16_IN_CYCLE`],
/// `eroarea` on `xent_o16` (only the f16 copy of `dlogits`; the f32 `dlogits` is no longer written, nobody reads it)
/// (`v10_xent_o16::finish` after `v10_xent16::finish`). `--pas-v10-cap-o16` (cycle) / `gpu pas-dw-sim nt-plin-v10-cap-o16`.
pub static TRAIN_513_V10_O16_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-315 (C-168 v10 F4f, cyber-gpu `d53c018`, note `C-168_V10_F4f_xent-r.md`): with [`TRAIN_513_V10_O16_IN_CYCLE`],
/// `eroarea` on `xent_r` (each row of logits read once, kept in registers; same bits as `xent_o16`)
/// (`v10_xent_r::finish` after `v10_xent_o16::finish`). `--pas-v10-cap-r` (cycle) / `gpu pas-dw-sim nt-plin-v10-cap-x16-o16-r-opt`.
pub static TRAIN_513_V10_XR_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-323 (C-168 v10 F4h, cyber-gpu `7f03562`, note `C-168_V10_F4h_xent-r3.md`): with [`TRAIN_513_V10_O16_IN_CYCLE`], in
/// place of [`TRAIN_513_V10_XR_IN_CYCLE`], `eroarea` on `xent_r3` (no per-element masks for rows of 16 384, 79 registers;
/// same bits as `xent_r`) (`v10_xent_r3::finish` after `v10_xent_o16::finish`). `--pas-v10-cap-r3` (cycle) /
/// `gpu pas-dw-sim nt-plin-v10-cap-x16-o16-r3-opt2`.
pub static TRAIN_513_V10_XR3_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-309 (C-168 v10 F3d, cyber-gpu `52f81ea`, note `C-168_V10_F3d_opt-h16.md`): with [`TRAIN_513_V10_IN_CYCLE`],
/// `opt:pas` on `opt_step_h16` (it writes the f16 copies of the weights) and the 13 weight `f16_copy` sent once, before
/// step 1 (`v10_opt::{plan, finish}` last). `--pas-v10-opt` (cycle) / `gpu pas-dw-sim nt-plin-v10-opt`.
pub static TRAIN_513_V10_OPT_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-318 (C-168 v10 F3e, cyber-gpu `4f764a4`, note `C-168_V10_F3e_opt-h16-v2.md`): with [`TRAIN_513_V10_OPT_IN_CYCLE`],
/// `opt:pas` on `opt_step_h16_v2` (the table read once per warp: one read, a vote, 4 shuffles; same bits as
/// `opt_step_h16`) through `v10_opt::finish_v2`, in place of `opt_step_h16`. `--pas-v10-opt2` (cycle) /
/// `gpu pas-dw-sim nt-plin-v10-opt2` (test build). Off by default.
pub static TRAIN_513_V10_OPT_V2_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-260 (C-168 p.2 not done yet): in a board cycle (`test-placa …`) the training runs (`--antrenare-mini`,
/// `--antrenare-513`) take the synthetic batches (MT19937, seed 0x164) even when Kronos's real data is on the stick
/// (`/usb/antrenare/date`, copied on 27 nov for C-168): the board's verdicts (the #513 oracle tables, the mixed step's
/// "same numbers") are measured on the synthetic batches, and the real-data run needs its own recipe (the #513 weights,
/// seed 1134, lr 5e-5) and oracle — a later task. Set only by the cycle; outside it (shell, SIMULARE) the data rule of
/// P6-164 is unchanged.
pub static BOARD_SYNTH_BATCHES_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-178 (cyber-gpu `d173a59`, note C-157_P2s): with [`TRAIN_MINI_VRAM_IN_CYCLE`], the resident run twice from the same
/// state — the batch and the results through the VRAM window (os-390), then through pinned RAM with the copy program in
/// the step's own list — compared bit for bit. Set only by the cycle (`test-placa … --antrenare-mini --vram --lot-ram`)
/// and, in the test build, by `gpu antrenare-mini-sim vram-ram`. Off by default.
pub static TRAIN_MINI_RAM_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-163: the copy object is needed (the RAM ↔ VRAM probe, the m, v in RAM step or, P6-589, the state-in-RAM probe;
/// P6-597, the shared-P probe).
pub fn copy_engine_wanted() -> bool {
    RAM_VRAM_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst) || ADAM_RAM_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst) || STATE_RAM_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst) || P_ONLY_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst)
}

/// P6-101: set only for the FLR trial's second chain (`test-placa --flr-proba`, `gpu lant --flr-proba`); taken by
/// `chain`. Without it no chain reads WPR2 for the reset nor writes anything for it.
pub static FLR_ARMED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-105 (C-152 point 5, C-151 point 1): set only around the cycle's test when the list asks for it
/// (`test-placa … --tablou`) or by `gpu lant --tablou` (with DA): the board's dashboard is started, read once and
/// stopped at the end of the chain, after I14 and the `ks` rows. Off by default: every other chain is as in os-322.
pub static RUSD_ARMED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-142 (C-157 point 5, cyber-gpu `1922eb2`): with `RUSD_ARMED`, only in the cycle (`test-placa … --tablou-viteza`):
/// the dashboard is started right after the work channel, BEFORE the max-speed request, read before it and 1 s after
/// it (`compare_boost`), kept on and read a third time at the end of the chain; every read goes through the thermal
/// watch. "Stop" at the first read = the max-speed request is not sent. Off by default.
pub static RUSD_EARLY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-105: the last dashboard read in this power-on (the `kd` screen lines), for `gpu stare`.
pub static LAST_DASHBOARD: crate::sched::Mutex<Option<Vec<String>>> = crate::sched::Mutex::new(None);

/// P6-105: `gpu stare` — the last dashboard read in this power-on; the board is not touched.
pub fn dashboard_status() -> Vec<String> {
    match LAST_DASHBOARD.lock().as_ref() {
        Some(l) => {
            let mut v = vec![String::from("gpu stare: tabloul de bord citit la sfarsitul ultimului lant (placa nu e atinsa acum):")];
            v.extend(l.iter().cloned());
            v
        }
        None => vec![String::from(
            "gpu stare: niciun tablou de bord citit in aceasta pornire (se citeste doar la sfarsitul lantului: `test-placa --tablou` sau `gpu lant --tablou`); placa nu e atinsa",
        )],
    }
}

/// P6-105: the 4 KiB page of system memory given to GSP-RM for the dashboard (contiguous, zero, 4 KiB aligned, below
/// 4 GiB, away from boot-time memory). Freed only when GSP-RM confirmed the stop.
#[cfg(feature = "gpu-scrie")]
struct RusdPage {
    phys: u64,
    ptr: *const u8,
}

#[cfg(feature = "gpu-scrie")]
impl RusdPage {
    fn new() -> Option<Self> {
        let phys = crate::mem::frame::alloc_contiguous_between(1, 16 << 20, 4 << 30)?;
        let ptr = crate::mem::map::phys_to_virt(phys);
        // SAFETY: the frame was just allocated for us (4 KiB, mapped through the HHDM); nothing else uses it yet.
        unsafe { core::ptr::write_bytes(ptr, 0, 4096) };
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        Some(RusdPage { phys, ptr })
    }
}

#[cfg(feature = "gpu-scrie")]
impl nvidia_ga104::gsp::rusd::RusdMem for RusdPage {
    fn read_u64(&mut self, o: usize) -> u64 {
        if o % 8 != 0 || o + 8 > 4096 {
            return 0;
        }
        // SAFETY: o + 8 <= 4096 and o is a multiple of 8 (checked above); the page is ours and mapped while it lives.
        let v = unsafe { core::ptr::read_volatile(self.ptr.add(o) as *const u64) };
        core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
        v
    }
    fn read_bytes(&mut self, o: usize, out: &mut [u8]) {
        if o + out.len() > 4096 {
            out.fill(0);
            return;
        }
        for (i, b) in out.iter_mut().enumerate() {
            // SAFETY: o + out.len() <= 4096 (checked above), the same page.
            *b = unsafe { core::ptr::read_volatile(self.ptr.add(o + i)) };
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
    }
}

/// P6-105 (SIMULARE): the page as the RM model rendered it during the wait.
#[cfg(feature = "test-gpu-sim")]
struct SimRusdPage(Vec<u8>);

#[cfg(feature = "test-gpu-sim")]
impl nvidia_ga104::gsp::rusd::RusdMem for SimRusdPage {
    fn read_u64(&mut self, o: usize) -> u64 {
        self.0.get(o..o + 8).map_or(0, |b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    fn read_bytes(&mut self, o: usize, out: &mut [u8]) {
        match self.0.get(o..o + out.len()) {
            Some(b) => out.copy_from_slice(b),
            None => out.fill(0),
        }
    }
}

// SAFETY: the page is owned by this one value (allocated in `new`, freed only after GSP-RM confirmed the stop); the
// kernel runs the chain on one CPU and the value only moves between the chain and `STEP_DASH_HW` (behind its lock), so
// the raw pointer is never used from two places at once.
#[cfg(feature = "gpu-scrie")]
unsafe impl Send for RusdPage {}

/// P6-192 (A4): the early dashboard, lent by the chain to its I14 step (where the training runs) and taken back after,
/// so #513's steps and the race can read it while they work. Only reads of our RAM page; no command.
#[cfg(feature = "gpu-scrie")]
static STEP_DASH_HW: crate::sched::Mutex<Option<gpu_golden::EarlyDashboard<RusdPage>>> = crate::sched::Mutex::new(None);

/// P6-192 (SIMULARE): a dashboard model for `gpu antrenare-mini-sim … tablou` (the RM model's page, P0 at the boost
/// clock under load), rendered at every reading.
#[cfg(feature = "test-gpu-sim")]
pub struct SimStepDash {
    model: gpu_sim::fake_rm::SimRusd,
    dash: gpu_golden::EarlyDashboard<SimRusdPage>,
}

#[cfg(feature = "test-gpu-sim")]
static STEP_DASH_SIM: crate::sched::Mutex<Option<SimStepDash>> = crate::sched::Mutex::new(None);

/// C-174 (SIMULARE): the second reading after 0x20 below 60 °C, checked on pages rendered by the RM model: 0x20 that
/// goes away continues, 0x20 that stays stops, 0x20 at 65 °C and 0x40 stop at once without waiting, 0x20 that becomes
/// 0x40 stops, 0x20 + 0x4 (power cap) is still a second look. The waits are counted, not slept.
#[cfg(feature = "test-gpu-sim")]
pub(super) fn second_look_self_test() -> bool {
    let mk = |reasons: u32, temp_c: i32| {
        let mut m = gpu_sim::fake_rm::SimRusd::new(gpu_sim::fake_rm::RusdRule::Accept);
        m.phys = Some(SIM_RUSD_PHYS);
        m.mask = nvidia_ga104::gsp::rusd::poll::DASHBOARD;
        m.poll_ms = nvidia_ga104::gsp::rusd::POLL_MS_DEFAULT;
        m.reasons = reasons;
        m.temp_x256 = temp_c * 256;
        m
    };
    // (stop, waited ms, screen lines, journal rows "kw 0x20 …")
    let run = |first: (u32, i32), second: (u32, i32)| -> Option<(bool, u64, Vec<String>, Vec<(&'static str, u32)>)> {
        let start = nvidia_ga104::gsp::rusd::RusdStart { init: Some(0), interval: Some(0), mask: Some(0) };
        let plan = nvidia_ga104::gsp::rusd::RusdPlan { enabled: true, ..Default::default() };
        let mut e = gpu_golden::EarlyDashboard::new(start, plan, SimRusdPage(vec![0u8; 4096]), SIM_RUSD_PHYS, 0)?;
        let b = mk(first.0, first.1).render(1_000_000_000);
        e.page.0[..b.len()].copy_from_slice(&b);
        let m2 = mk(second.0, second.1);
        let mut waited = 0u64;
        let mut j = Journal::new(4096);
        let mut lines = Vec::new();
        let s = e.read_at("t", "x", 1_000_000, &mut j, &mut lines, &mut |page, ms| {
            waited += ms;
            let b = m2.render(1_000_000_000 + ms * 1_000_000);
            page.0[..b.len()].copy_from_slice(&b);
            1_000_000 + ms * 1000
        })?;
        let rows = j
            .events()
            .filter_map(|ev| match ev {
                gpu_core::diag::Event::Value { what, value } if what.starts_with("kw 0x20") => Some((*what, *value)),
                _ => None,
            })
            .collect();
        Some((s.stop, waited, lines, rows))
    };
    let has = |l: &[String], x: &str| l.iter().any(|y| y.contains(x));
    let ok = |r: Option<(bool, u64, Vec<String>, Vec<(&'static str, u32)>)>, stop: bool, waited: u64, text: &str, rows: &[(&str, u32)]| {
        r.is_some_and(|(s, w, l, j)| s == stop && w == waited && (text.is_empty() || has(&l, text)) && j.len() == rows.len() && j.iter().zip(rows).all(|(a, b)| a.0 == b.0 && a.1 == b.1))
    };
    use gpu_golden::{KW_0X20_SECOND as SEC, KW_0X20_STOP as STOP, KW_0X20_TEMP as TEMP};
    ok(run((0x20, 54), (0, 54)), false, 500, "0x20 a disparut: continua", &[(TEMP, 54), (SEC, 0), (STOP, 0)])
        && ok(run((0x20, 54), (0x20, 55)), true, 500, "0x20 ramane: oprire", &[(TEMP, 54), (SEC, 0x20), (STOP, 1)])
        && ok(run((0x20, 65), (0, 54)), true, 0, "oprire imediata, fara a doua citire (60 grade C sau peste", &[(TEMP, 65), (STOP, 1)])
        && ok(run((0x40, 54), (0, 54)), true, 0, "", &[])
        && ok(run((0x60, 54), (0, 54)), true, 0, "impreuna cu 0x08 / 0x40 / 0x80", &[(TEMP, 54), (STOP, 1)])
        && ok(run((0x20, 54), (0x40, 54)), true, 500, "0x20 a disparut", &[(TEMP, 54), (SEC, 0x40), (STOP, 0)])
        && ok(run((0x24, 59), (0x4, 59)), false, 500, "0x20 a disparut", &[(TEMP, 59), (SEC, 0x4), (STOP, 0)])
        && ok(run((0, 54), (0x20, 54)), false, 0, "", &[])
        && ok(run((0x20, 54), (0, 90)), true, 500, "0x20 a disparut", &[(TEMP, 54), (SEC, 0), (STOP, 0)])
}

/// P6-438 (C-197, SIMULARE): with Adrian's key the watch takes Cyber-GPU's C-197 rule (`observe_c197`) instead of the
/// C-174 second reading. On pages rendered by the RM model: the treapta 3A page (0x24 at 60 °C) goes on without a wait
/// and gets the "0x20 notat" line; 0x20 at 65 °C goes on; 0x20 with 0x40 stops at once; 0x20 held 5 min stops (guard 1);
/// the clock under half of the reference during 0x20 stops (guard 2); without the key, 0x24 at 60 °C still stops at
/// once, as today. The summary line carries the stretches.
#[cfg(feature = "test-gpu-sim")]
pub(super) fn c197_self_test() -> bool {
    use nvidia_ga104::gsp::rusd_watch::rows;
    let mk = |reasons: u32, temp_c: i32, clk: u32| {
        let mut m = gpu_sim::fake_rm::SimRusd::new(gpu_sim::fake_rm::RusdRule::Accept);
        m.phys = Some(SIM_RUSD_PHYS);
        m.mask = nvidia_ga104::gsp::rusd::poll::DASHBOARD;
        m.poll_ms = nvidia_ga104::gsp::rusd::POLL_MS_DEFAULT;
        m.reasons = reasons;
        m.temp_x256 = temp_c * 256;
        m.clk_graphics_mhz = clk;
        m
    };
    // Readings every 5 s (each a new page); returns (stopped at the last reading, ms waited, lines, journal rows C-197).
    let run = |c197: bool, pages: &[(u32, i32, u32)]| -> Option<(bool, u64, Vec<String>, Vec<(&'static str, u32)>)> {
        let start = nvidia_ga104::gsp::rusd::RusdStart { init: Some(0), interval: Some(0), mask: Some(0) };
        let plan = nvidia_ga104::gsp::rusd::RusdPlan { enabled: true, ..Default::default() };
        let mut e = gpu_golden::EarlyDashboard::new(start, plan, SimRusdPage(vec![0u8; 4096]), SIM_RUSD_PHYS, 0)?;
        e.c197 = c197;
        let mut j = Journal::new(1 << 16);
        let mut lines = Vec::new();
        let mut waited = 0u64;
        let mut stop = false;
        for (k, &(r, t, c)) in pages.iter().enumerate() {
            let now_ns = 1_000_000_000 + k as u64 * 5_000_000_000;
            let b = mk(r, t, c).render(now_ns);
            e.page.0[..b.len()].copy_from_slice(&b);
            let s = e.read_at("t", "x", now_ns / 1000, &mut j, &mut lines, &mut |_, ms| {
                waited += ms;
                now_ns / 1000 + ms * 1000
            })?;
            stop = s.stop;
        }
        lines.push(gpu_golden::watch_summary_line("t", &e.watch, &mut j));
        let rows = j
            .events()
            .filter_map(|ev| match ev {
                gpu_core::diag::Event::Value { what, value } if what.contains("C-197") => Some((*what, *value)),
                _ => None,
            })
            .collect();
        Some((stop, waited, lines, rows))
    };
    let has = |l: &[String], x: &str| l.iter().any(|y| y.contains(x));
    let calm = (0x4u32, 58i32, 1950u32);
    let p3a = (0x24u32, 60i32, 1905u32);
    // 1. treapta 3A: 10 calm pages, 24 pages of 0x24 at 60 °C (2 min), one calm page: never a stop, no wait.
    let mut pages = alloc::vec![calm; 10];
    pages.extend(core::iter::repeat_n(p3a, 24));
    pages.push(calm);
    let a = run(true, &pages).is_some_and(|(s, w, l, j)| {
        !s && w == 0
            && has(&l, "kw 0x20 notat (C-197) la 51000 ms (60 grade C, ceasul nucleului 1905 MHz")
            && has(&l, "lucrul continua")
            && has(&l, "0x20 notat (C-197): 1 intinderi, 115000 ms in total, cea mai lunga 115000 ms, ceasul minim 976 la mie")
            && j.iter().any(|x| x.0 == rows::C197_SEEN_TEMP && x.1 == 60)
            && !j.iter().any(|x| x.0 == rows::C197_GUARD)
    });
    // 2. the same first 0x24 page without the key: stops at once (C-174, 60 °C or above), as today.
    let b = run(false, &[calm, p3a]).is_some_and(|(s, w, l, _)| s && w == 0 && has(&l, "oprire imediata, fara a doua citire (60 grade C sau peste"));
    // 3. 0x20 at 65 °C goes on with the key; 0x20 with 0x40 stops at once.
    let c = run(true, &[calm, (0x20, 65, 1900)]).is_some_and(|(s, w, _, _)| !s && w == 0);
    let d = run(true, &[calm, (0x60, 54, 1900)]).is_some_and(|(s, _, _, j)| s && !j.iter().any(|x| x.0 == rows::C197_GUARD));
    // 4. 0x20 held 5 min (61 pages after the first = 300 s) stops with guard 1; the clock at 974 of 1950 with guard 2.
    let mut long = alloc::vec![calm];
    long.extend(core::iter::repeat_n((0x20u32, 62i32, 1900u32), 61));
    let e = run(true, &long).is_some_and(|(s, _, _, j)| s && j.iter().any(|x| x.0 == rows::C197_GUARD && x.1 == 1));
    let f = run(true, &[calm, (0x20, 60, 975)]).is_some_and(|(s, _, _, _)| !s)
        && run(true, &[calm, (0x20, 60, 974)]).is_some_and(|(s, _, _, j)| s && j.iter().any(|x| x.0 == rows::C197_GUARD && x.1 == 2));
    let lines_ok = gpu_golden::c197_line(true).contains("PORNITA") && gpu_golden::c197_line(false).contains("regula de azi");
    a && b && c && d && e && f && lines_ok
}

/// P6-192 (SIMULARE): `on` = a polling dashboard model (P0, 1 770 MHz, load 97 %, 231 W of 290, 63 °C); `off` = none.
#[cfg(feature = "test-gpu-sim")]
pub fn sim_step_dashboard(on: bool) {
    let mut slot = STEP_DASH_SIM.lock();
    *slot = None;
    if !on {
        return;
    }
    let mut m = gpu_sim::fake_rm::SimRusd::new(gpu_sim::fake_rm::RusdRule::Accept);
    m.phys = Some(SIM_RUSD_PHYS);
    m.mask = nvidia_ga104::gsp::rusd::poll::DASHBOARD;
    m.poll_ms = nvidia_ga104::gsp::rusd::POLL_MS_DEFAULT;
    m.clk_graphics_mhz = SIM_BOOST_CLK_MHZ;
    m.clk_memory_mhz = 9501;
    m.pstate_mask = 1;
    m.load_gpu = 97;
    m.load_mem = 41;
    m.reasons = 0;
    m.avg_power_mw = 231_000;
    m.temp_x256 = 63 * 256;
    let start = nvidia_ga104::gsp::rusd::RusdStart { init: Some(0), interval: Some(0), mask: Some(0) };
    let plan = nvidia_ga104::gsp::rusd::RusdPlan { enabled: true, ..Default::default() };
    let t0 = crate::time::since_boot_us().unwrap_or(0);
    if let Some(dash) = gpu_golden::EarlyDashboard::new(start, plan, SimRusdPage(vec![0u8; 4096]), SIM_RUSD_PHYS, t0) {
        *slot = Some(SimStepDash { model: m, dash });
    }
}

/// P6-192: true when a dashboard is lent to the running job (the summaries are written only then).
pub(super) fn step_dashboard_lent() -> bool {
    #[cfg(feature = "gpu-scrie")]
    if STEP_DASH_HW.lock().is_some() {
        return true;
    }
    #[cfg(feature = "test-gpu-sim")]
    if STEP_DASH_SIM.lock().is_some() {
        return true;
    }
    false
}

/// P6-192 (A4): one reading of the dashboard lent to the running job, if any (`None` = no dashboard: the list did not
/// ask for `--tablou-viteza`, or the board did not accept it).
pub(super) fn step_dashboard(p: &str, what: &str, journal: &mut Journal, lines: &mut Vec<String>) -> Option<super::gpu_golden::StepSample> {
    let now = crate::time::since_boot_us().unwrap_or(0);
    #[cfg(feature = "gpu-scrie")]
    {
        let mut slot = STEP_DASH_HW.lock();
        if let Some(e) = slot.as_mut() {
            // C-174: the second reading after 0x20 below 60 °C waits on the TSC (the page is our RAM, refreshed by the board).
            return e.read_at(p, what, now, journal, lines, &mut |_, ms| {
                let mut c = super::gpu::TscClock;
                c.delay_us((ms * 1000) as u32);
                c.now_us()
            });
        }
    }
    #[cfg(feature = "test-gpu-sim")]
    {
        let mut slot = STEP_DASH_SIM.lock();
        if let Some(s) = slot.as_mut() {
            let b = s.model.render(now.saturating_mul(1000).max(1));
            s.dash.page.0[..b.len()].copy_from_slice(&b);
            let SimStepDash { model, dash } = s;
            return dash.read_at(p, what, now, journal, lines, &mut |page, ms| {
                let mut c = super::gpu::TscClock;
                c.delay_us((ms * 1000) as u32);
                let t = c.now_us();
                let b = model.render(t.saturating_mul(1000).max(1));
                page.0[..b.len()].copy_from_slice(&b);
                t
            });
        }
    }
    let _ = (p, what, now, journal, lines);
    None
}

/// P6-291 (C-170 U1 a, Adrian 30 nov 14:39 `viteza maxima continua aprobata`): set by the cycle when the list asks
/// for `--viteza-513` and DECIZII.md holds that decision: the max-speed request is sent again in the middle of #513's
/// steps (after half of them), so the same steps are timed outside the window and inside it in one power-on.
pub static STEP_BOOST_IN_CYCLE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-291: why the board write permit of the renewed request exists (journaled with its writes, as the chain's).
#[cfg(feature = "gpu-scrie")]
const STEP_BOOST_REASON: &str = "C-170 U1: cererea de viteza maxima trimisa din nou in mijlocul pasilor #513 (P6-291)";

/// P6-291: what the chain lends to its I14 step for the renewed request: BAR0 (the GSP window is opened again here; the
/// chain holds none open during I14) and the GSP-RM queues of I7, taken back right after the step.
#[cfg(feature = "gpu-scrie")]
struct StepBoostHw {
    bar0: u64,
    prep: gpu_i7::I7Prep,
}

// SAFETY: the value is moved out of the chain's `i7` list into `STEP_BOOST_HW` before the I14 step and moved back right
// after it; the kernel runs the chain on one CPU and only the I14 step (through `step_boost`, behind the lock) uses it in
// between, so the queues and the DMA pages it owns are never used from two places at once.
#[cfg(feature = "gpu-scrie")]
unsafe impl Send for StepBoostHw {}

#[cfg(feature = "gpu-scrie")]
static STEP_BOOST_HW: crate::sched::Mutex<Option<StepBoostHw>> = crate::sched::Mutex::new(None);

/// P6-291 (SIMULARE): `gpu viteza-pas-sim on` = the next #513 run sends the request again after half its steps and the
/// model accepts it (the window starts there); `off` = none.
#[cfg(feature = "test-gpu-sim")]
static STEP_BOOST_SIM: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-291 (SIMULARE): arms / disarms the modelled request of the next #513 run.
#[cfg(feature = "test-gpu-sim")]
pub fn sim_step_boost(on: bool) {
    STEP_BOOST_SIM.store(on, core::sync::atomic::Ordering::SeqCst);
}

/// P6-291: true when the running #513 job may send the request again (lent by the chain, or the model armed).
pub(super) fn step_boost_lent() -> bool {
    #[cfg(feature = "gpu-scrie")]
    if STEP_BOOST_HW.lock().is_some() {
        return true;
    }
    #[cfg(feature = "test-gpu-sim")]
    if STEP_BOOST_SIM.load(core::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    false
}

/// P6-298: true when #513's steps may send the request again: the list asked for it (`--viteza-513`) and the queues are
/// lent, or the model is armed (a `--q8-s2-viteza` lending alone does not start a request in #513's steps).
pub(super) fn step_boost_513_lent() -> bool {
    #[cfg(feature = "test-gpu-sim")]
    if STEP_BOOST_SIM.load(core::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    STEP_BOOST_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst) && step_boost_lent()
}

/// P6-298: true when `--q8-s2` may send the request again before each large shape: the list asked for it
/// (`--q8-s2-viteza`) and the queues are lent, or the model is armed (`gpu viteza-pas-sim on`).
pub(super) fn q8_boost_lent() -> bool {
    #[cfg(feature = "test-gpu-sim")]
    if STEP_BOOST_SIM.load(core::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    Q8_S2_BOOST_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst) && step_boost_lent()
}

/// P6-291 (C-170 U1 a): the max-speed request sent again from inside #513's steps — the same command as the chain's
/// (`gpu_golden::boost_begin`: `ks` rows, a refusal is a row), through the lent queues. `Some(true)` = accepted (the
/// window starts now), `Some(false)` = sent but not accepted, `None` = nothing lent (the list did not ask).
pub(super) fn step_boost<V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    st: &mut super::gpu_golden::GpuState,
    lines: &mut Vec<String>,
) -> Option<bool> {
    #[cfg(feature = "gpu-scrie")]
    {
        let mut slot = STEP_BOOST_HW.lock();
        if let Some(s) = slot.as_mut() {
            let permit = match nvidia_ga104::gsp::HardwareWritePermit::new(STEP_BOOST_REASON) {
                Ok(x) => x,
                Err(e) => {
                    lines.push(format!("{}: ks: cererea din nou NU se trimite: {}", p, e));
                    return Some(false);
                }
            };
            let mut rw = gpu_i6::hw::GspWriteWindow::new(s.bar0);
            let r = gpu_golden::boost_begin(p, &mut rw, vbar, clock, journal, &mut s.prep, st, Some(&permit), lines, |_| {});
            if rw.refused > 0 {
                lines.push(format!("{}: ks: gardul GSP a REFUZAT {} scrieri la cererea din nou", p, rw.refused));
            }
            return Some(match r {
                Ok(b) => matches!(b.answer, nvidia_ga104::gsp::perf::BoostAnswer::Accepted),
                Err(e) => {
                    lines.push(format!("{}: ks: cererea din nou nu s-a putut trimite: {}", p, e));
                    false
                }
            });
        }
    }
    #[cfg(feature = "test-gpu-sim")]
    if STEP_BOOST_SIM.load(core::sync::atomic::Ordering::SeqCst) {
        let _ = (&vbar, &st);
        gpu_golden::speed_window_mark_model(clock.now_us());
        journal.push(gpu_core::diag::Event::Note(STEP_BOOST_SIM_NOTE));
        lines.push(format!("{}: ks: viteza maxima ceruta din nou (SIMULARE: modelul o accepta; fereastra porneste acum)", p));
        return Some(true);
    }
    let _ = (p, vbar, clock, journal, st, lines);
    None
}

/// P6-291 (SIMULARE): the journal note of the modelled request.
#[cfg(feature = "test-gpu-sim")]
const STEP_BOOST_SIM_NOTE: &str = "ks cererea din nou in pasii #513 (SIMULARE)";

/// P6-291: after #513's steps — in SIMULARE the model's window is forgotten (no `boost_end` outside the cycle).
pub(super) fn step_boost_after() {
    #[cfg(feature = "test-gpu-sim")]
    if STEP_BOOST_SIM.load(core::sync::atomic::Ordering::SeqCst) {
        gpu_golden::speed_window_forget();
    }
}

/// The page's address in SIMULARE (a system-memory address the RM model only records).
#[cfg(feature = "test-gpu-sim")]
const SIM_RUSD_PHYS: u64 = 0x0200_0000;

/// P6-142 (SIMULARE, DEDUS): the core clock the dashboard's model shows after an accepted max-speed request
/// (the RTX 3070 Ti's boost clock, NVIDIA's public sheet: 1 770 MHz).
#[cfg(feature = "test-gpu-sim")]
const SIM_BOOST_CLK_MHZ: u32 = 1770;

/// P6-142 (SIMULARE): the page as the RM model renders it now (all zero when the model is not polling).
#[cfg(feature = "test-gpu-sim")]
fn sim_render(rm: &gpu_sim::fake_rm::FakeRm, clock: &mut impl Clock, page: &mut SimRusdPage) {
    if let Some(m) = rm.rusd.as_ref() {
        let now = clock.now_us().saturating_mul(1000).max(1);
        let b = m.render(now);
        page.0[..b.len()].copy_from_slice(&b);
    }
}

/// P6-105 (SIMULARE): `gpu lant --sim --tablou-refuz` = the RM model refuses the start (as the board might refuse our
/// client, C-151 note).
#[cfg(feature = "test-gpu-sim")]
pub static SIM_RUSD_RULE: crate::sched::Mutex<Option<gpu_sim::fake_rm::RusdRule>> = crate::sched::Mutex::new(None);

/// The FLR permit's reason (C-152 point 1, Adrian's "Da" for step 1, 19 Nov 23:37).
#[cfg_attr(not(feature = "gpu-scrie"), allow(dead_code))]
const FLR_REASON: &str = "C-152: reset FLR in ciclu (aprobat de Adrian 19 nov)";

pub fn chain(variant: Option<u8>, i9: super::gpu_golden::I9Choice) -> Vec<String> {
    let p = "gpu0";
    let mut lines = Vec::new();
    let settings = match nvidia_ga104::gsp::variants::settings(variant) {
        Ok(x) => x,
        Err(e) => {
            lines.push(format!("{}: {}; nimic scris in placa", p, e));
            return finish(lines);
        }
    };
    lines.push(format!("{}: {}", p, variant_line(variant)));
    lines.push(format!("{}: {}", p, super::gpu_golden::i9_line(i9)));
    let Some((d, bar0)) = gpu_i6::board(&mut lines) else { return finish(lines) };
    let writes_allowed = cfg!(feature = "gpu-scrie");
    #[cfg(feature = "gpu-scrie")]
    let permit = match nvidia_ga104::gsp::HardwareWritePermit::new("C-55 gpu lant: fereastra cu Adrian (P6-42)") {
        Ok(x) => x,
        Err(e) => {
            lines.push(format!("{}: {}", p, e));
            return finish(lines);
        }
    };
    if !writes_allowed {
        lines.push(format!(
            "{}: acest sistem nu poate scrie in placa (doar stick-ul de test, gpu-scrie): lantul ruleaza doar citire",
            p
        ));
    }
    let live = match gpu_i6::live_open("gpu lant") {
        Ok(_) => true,
        Err(why) if writes_allowed => {
            lines.push(format!("{}: jurnalul pe stick nu se poate scrie ({}): STOP, nimic scris in placa", p, why));
            return finish(lines);
        }
        Err(why) => {
            lines.push(format!("{}: jurnalul pe loc: nu (stick: {}); doar in log", p, why));
            false
        }
    };
    let mut j = gpu_i6::journal(live);
    settings.journal(variant, &mut j);
    let mut clock = TscClock;
    let addr = PciAddress { segment: 0, bus: d.bus, dev: d.dev, func: d.func };
    let _guard = WINDOW_LOCK.lock();
    // P6-101 (C-151 point 3, C-152 point 1): before the chain, the reset from inside when WPR2 is already up (a chain
    // ran earlier in this power-on). WPR2 = 0: nothing written. Only when the FLR trial asked for it (`FLR_ARMED`, taken
    // here): every other chain is exactly as before (the speed and the reset are tested in separate Releases).
    #[cfg(feature = "gpu-scrie")]
    if FLR_ARMED.swap(false, core::sync::atomic::Ordering::SeqCst) {
        let flr = gpu_pci::flr::FlrPermit::new(FLR_REASON);
        let mut board = gpu_i6::hw::FlrBoardHw {
            cfg: gpu_i6::hw::FlrConfig::new(&d),
            bar0: ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW),
        };
        let r = nvidia_ga104::flr_reset::reset_if_wpr2_up(&mut board, &mut clock, &flr, Some(&permit), &mut j);
        let refused_flr = board.cfg.refused + board.bar0.refused;
        drop(board);
        lines.push(format!("{}: {}", p, r.row()));
        lines.push(format!("{}: resetul din interior (C-151): {}", p, r.verdict.meaning()));
        if refused_flr > 0 {
            lines.push(format!("{}: gardul FLR a REFUZAT {} scrieri", p, refused_flr));
        }
        if !r.verdict.chain_may_run() {
            drop(_guard);
            gpu_i6::close_and_check(p, false, &mut lines);
            lines.push(format!("{}: rezultat lant: oprit la resetul din interior ({}); fara a doua incercare", p, r.verdict.code()));
            return finish(lines);
        }
    }
    let mut prepared: Option<(nvidia_ga104::fwsec::FwsecLocation, nvidia_ga104::i6_check::I6Check)> = None;
    #[cfg(feature = "gpu-scrie")]
    let mut old: Option<u16> = None;
    #[cfg(feature = "gpu-scrie")]
    let bm = gpu_pci::bus_master::BusMasterPermit::new("C-55 gpu lant (P6-42)");
    #[cfg(feature = "gpu-scrie")]
    let mut i7: Vec<gpu_i7::I7Prep> = Vec::new();
    // P6-292 (C-170 U2, E10): the LibOS logs as they were at `i7-citit` in a row that worked, written at the chain's end.
    #[cfg(feature = "gpu-scrie")]
    let mut e10_snap: Option<gpu_i7::LogSnapshot> = None;
    #[cfg(feature = "gpu-scrie")]
    let mut gs: Option<gpu_golden::GpuState> = None;
    #[cfg(feature = "gpu-scrie")]
    let mut launched: Option<gpu_i10::Launched> = None;
    #[cfg(feature = "gpu-scrie")]
    let mut boost: Option<nvidia_ga104::gsp::perf::BoostStart> = None;
    #[cfg(feature = "gpu-scrie")]
    let boost_wanted = BOOST_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst);
    #[cfg(feature = "gpu-scrie")]
    let rusd_wanted = RUSD_ARMED.load(core::sync::atomic::Ordering::SeqCst);
    #[cfg(feature = "gpu-scrie")]
    let rusd_early = rusd_wanted && RUSD_EARLY.load(core::sync::atomic::Ordering::SeqCst);
    #[cfg(feature = "gpu-scrie")]
    let mut early: Option<gpu_golden::EarlyDashboard<RusdPage>> = None;
    let mut refused = 0usize;
    // P6-107 (C-158 note of 21 Nov 08:45): which steps had writes refused by the OS fences (the total alone did not say).
    let mut refused_by_step: Vec<(&'static str, usize)> = Vec::new();
    let report = run_chain_ready(WINDOW_CHAIN_C83, READY_IN_OS, writes_allowed, &mut j, |s, j| {
        let before = refused;
        let r = match s.id {
        "pregatire-i6" => {
            let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
            let r = gpu_i6::prepare(p, &mut win, j, &mut clock, &mut lines);
            refused += win.refused;
            match r {
                Some((l, c)) if c.passes() => {
                    prepared = Some((l, c));
                    Ok(())
                }
                Some(_) => Err(step_failed("WPR2 deja ridicat: oprire completa (cablul scos 30 s) inainte")),
                None => Err(step_failed("pregatirea I6 nu trece (vezi randurile de mai sus)")),
            }
        }
        #[cfg(feature = "gpu-scrie")]
        "bus-master-pornit" => {
            let mut cfg = gpu_i6::hw::BusMasterOnlyConfig { dev: &d, refused: 0 };
            let o = gpu_pci::bus_master::set_bus_master(&mut cfg, &bm, j, true);
            refused += cfg.refused;
            let o = o?;
            old = Some(o);
            lines.push(format!("{}: Bus Master pornit (COMMAND {:#06x} -> {:#06x})", p, o, d.command()));
            Ok(())
        }
        #[cfg(feature = "gpu-scrie")]
        "i6-fwsec-frts" => {
            let Some((loc, c)) = prepared.as_ref() else { return Err(step_failed("lipseste pregatirea I6")) };
            let built = {
                let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
                let b = gpu_i6::build_image(p, &mut win, j, &mut clock, loc, c, &mut lines);
                refused += win.refused;
                b
            };
            let Some((u, img)) = built else { return Err(step_failed("FWSEC nu s-a putut copia din VBIOS")) };
            let image = match gpu_i6::dma_put(&img) {
                Ok(i) => i,
                Err(why) => {
                    lines.push(format!("{}: zona DMA: {}; nimic scris in registre", p, why));
                    return Err(step_failed("zona DMA"));
                }
            };
            lines.push(format!("{}: zona DMA: {:#x} octeti la adresa fizica {:#x} (sub 4 GiB, recitita)", p, image.len, image.phys));
            let mut rw = gpu_i6::hw::GspWriteWindow::new(bar0);
            let ok = gpu_i6::i6_falcon(p, &mut rw, &mut clock, j, &u, &image, c.frts, Some(&permit), &mut lines);
            refused += rw.refused;
            if ok { Ok(()) } else { Err(step_failed("FWSEC-FRTS a esuat (vezi randul pasului I6)")) }
        }
        #[cfg(feature = "gpu-scrie")]
        "i6-wpr2-citit" => {
            let Some((_, c)) = prepared.as_ref() else { return Err(step_failed("lipseste pregatirea I6")) };
            let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
            let r = wpr2_step(p, &mut win, j, c.frts, &mut lines);
            refused += win.refused;
            r
        }
        #[cfg(feature = "gpu-scrie")]
        "i7-booter-gsp" => {
            // P6-56 (C-72): everything in RAM first (files from the stick, the DMA area, GspFwWprMeta, Booter); any
            // failure there stops the chain before the first SEC2 write.
            let Some((_, c)) = prepared.as_ref() else { return Err(step_failed("lipseste pregatirea I6")) };
            let fw = gpu_i7::stick_firmware(p, j, &mut lines)?;
            let sys = gpu_i8::system_info(&d)?;
            let prep = {
                let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
                let r = gpu_i7::prepare(p, &mut win, j, &fw, c, settings, &sys, &mut lines);
                refused += win.refused;
                r?
            };
            drop(fw);
            let mut rw = gpu_i6::hw::GspWriteWindow::with_sec2(bar0);
            let r = gpu_i7::booter(p, &mut rw, &mut clock, j, &prep, Some(&permit), &mut lines);
            refused += rw.refused;
            i7.push(prep); // the area stays pinned: GSP-RM reads it after I7
            r
        }
        #[cfg(feature = "gpu-scrie")]
        "i7-citit" => {
            let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
            let r = gpu_i7::after(p, &mut win, j, &mut lines);
            refused += win.refused;
            if let Some(prep) = i7.last() {
                e10_snap = Some(gpu_i7::libos_logs(p, prep, r.is_err(), j, &mut lines));
            }
            r
        }
        #[cfg(feature = "gpu-scrie")]
        "i8-gsp-init" => {
            // P6-56 step 2: the queues and the LibOS arguments were prepared at I7 (RAM); here 2 messages, the doorbell
            // (GSP window) and the wait for GSP_INIT_DONE with the sequencer through the same fence.
            let Some(prep) = i7.last_mut() else { return Err(step_failed("lipseste pregatirea I7")) };
            let sys = gpu_i8::system_info(&d)?;
            let mut rw = gpu_i6::hw::GspWriteWindow::with_sec2(bar0);
            let r = gpu_i8::init(p, &mut rw, &mut clock, j, prep, &sys, Some(&permit), &mut lines, |_| {});
            refused += rw.refused;
            r
        }
        #[cfg(feature = "gpu-scrie")]
        "i8e-golden" => {
            // P6-56 step 2b: the VRAM zone from the I6/I7 layout and the screen (Limine's framebuffer inside BAR1);
            // any doubt stops here, before the first VRAM write.
            let (Some(prep), Some((_, c))) = (i7.last_mut(), prepared.as_ref()) else {
                return Err(step_failed("lipseste pregatirea I7"));
            };
            let screen = crate::gfx::framebuffer::boot_info().zip(d.bar(1)).and_then(|((phys, size, ..), bar1)| {
                nvidia_ga104::vram_window::screen_vram_range(phys, size, bar1, gpu_golden::BAR1_LEN)
            });
            // P6-58: WPR2 read back (reads only) and checked against the layout before the zone is used.
            let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
            let wpr2 = gpu_golden::read_wpr2_after_i7(&mut win, j);
            refused += win.refused;
            let wpr2 = wpr2?;
            lines.push(format!("{}: golden: WPR2 dupa I7 {:#x}..{:#x}", p, wpr2.0, wpr2.1));
            let zone = gpu_golden::zone(&gpu_i7::layout(c)?, wpr2, c.fb_size, screen, gpu_golden::BAR1_LEN)?;
            lines.push(format!(
                "{}: golden: WPR2 = cel cerut de GspFwWprMeta; ecranul in VRAM {:x?}; zona driverului {:#x}-{:#x} (restul protejat)",
                p, screen, zone.start, zone.end
            ));
            let st = gs.insert(gpu_golden::GpuState::new(zone)?);
            let mut rw = gpu_i6::hw::GspWriteWindow::new(bar0);
            let mut vf = gpu_i6::hw::VramFence::new(bar0);
            let r = gpu_golden::golden_step(p, &mut rw, &mut vf, &mut clock, j, prep, st, Some(&permit), &mut lines, |_| {});
            refused += rw.refused + vf.refused;
            r
        }
        #[cfg(feature = "gpu-scrie")]
        "i9-canal-lucru" => {
            let (Some(prep), Some(st)) = (i7.last_mut(), gs.as_mut()) else { return Err(step_failed("lipseste golden")) };
            let mut rw = gpu_i6::hw::GspWriteWindow::new(bar0);
            let mut vf = gpu_i6::hw::VramFence::new(bar0);
            let r = gpu_golden::channel_step(p, &mut rw, &mut vf, &mut clock, j, prep, st, Some(&permit), &mut lines, i9, |_| {});
            // P6-106: only in the cycle, once, right after the work channel is open.
            if r.is_ok() && boost_wanted {
                // P6-142: the dashboard before the request (and the thermal watch's first read).
                if rusd_early {
                    early = early_dashboard_hw(p, &mut rw, &mut vf, &mut clock, j, prep, st, &permit, &mut lines);
                }
                if early.as_ref().is_some_and(|e| e.says_stop()) {
                    lines.push(format!("{}: ks: cererea de viteza maxima NU se trimite: ceasul termic spune oprire", p));
                } else {
                    match gpu_golden::boost_begin(p, &mut rw, &mut vf, &mut clock, j, prep, st, Some(&permit), &mut lines, |_| {}) {
                        Ok(b) => boost = Some(b),
                        Err(e) => lines.push(format!("{}: ks: cererea de viteza maxima nu s-a putut trimite: {}", p, e)),
                    }
                    if let (Some(e), true) = (early.as_mut(), boost.is_some()) {
                        clock.delay_us((nvidia_ga104::gsp::rusd_watch::after_wait_ms(e.plan.poll_ms) * 1000) as u32);
                        if let (Some(b), Some((a, _))) = (e.before, e.read(p, "dupa cererea de viteza maxima (1 s)", &mut clock, j, &mut lines)) {
                            lines.push(gpu_golden::boost_seen_line(p, &b, &a, j));
                        }
                    }
                }
            }
            // P6-161: only when the cycle asks for the RAM ↔ VRAM probe: the copy object on the work channel.
            if r.is_ok() && copy_engine_wanted() {
                if let Err(e) = gpu_golden::copy_object_step(p, &mut rw, &mut vf, &mut clock, j, prep, st, Some(&permit), &mut lines, |_| {}) {
                    lines.push(format!("{}: motorul de copiere: obiectul nu s-a putut aloca ({}); proba RAM <-> VRAM nu ruleaza", p, e));
                }
            }
            refused += rw.refused + vf.refused;
            r
        }
        #[cfg(feature = "gpu-scrie")]
        "i10-add64" => {
            // P6-56 step 3: the work-channel doorbell is written only here (and in the cost step), through its own
            // fence (that offset, that token), after golden and I9 passed in this chain.
            let Some(st) = gs.as_mut() else { return Err(step_failed("lipseste I9")) };
            let Some(token) = st.space.as_ref().map(|(_, w)| w.doorbell_token) else { return Err(step_failed("lipseste I9")) };
            let mut vf = gpu_i6::hw::VramFence::new(bar0);
            let mut db = gpu_i6::hw::DoorbellFence::new(bar0, token);
            let r = gpu_i10::add64_step(p, &mut vf, &mut clock, j, st, Some(&permit), &mut lines, &mut |_, j, off, v, _| {
                ring_work_doorbell(&mut db, j, off, v)
            });
            refused += vf.refused + db.refused;
            launched = Some(r?);
            Ok(())
        }
        #[cfg(feature = "gpu-scrie")]
        "i10-cost-lansare" => {
            let (Some(st), Some(l)) = (gs.as_mut(), launched.as_mut()) else { return Err(step_failed("lipseste add64")) };
            let Some(token) = st.space.as_ref().map(|(_, w)| w.doorbell_token) else { return Err(step_failed("lipseste I9")) };
            let mut vf = gpu_i6::hw::VramFence::new(bar0);
            let mut db = gpu_i6::hw::DoorbellFence::new(bar0, token);
            let r = gpu_i10::cost_step(p, &mut vf, &mut clock, j, st, l, Some(&permit), &mut lines, &mut |_, j, off, v, _| {
                ring_work_doorbell(&mut db, j, off, v)
            });
            refused += vf.refused + db.refused;
            r.map(|_| ())
        }
        #[cfg(feature = "gpu-scrie")]
        "i11-copiere" | "i12-q8-matvec" | "i13-strat" | "i14-simbol" => {
            // P6-62 (C-83): no new register: the VRAM window and the work-channel doorbell, as in I10.
            let (Some(st), Some(l)) = (gs.as_mut(), launched.as_mut()) else { return Err(step_failed("lipseste I10")) };
            let Some(token) = st.space.as_ref().map(|(_, w)| w.doorbell_token) else { return Err(step_failed("lipseste I9")) };
            let mut vf = gpu_i6::hw::VramFence::new(bar0);
            let mut db = gpu_i6::hw::DoorbellFence::new(bar0, token);
            let mut bell = |_: &mut gpu_i6::hw::VramFence, j: &mut Journal, off: u64, v: u32, _: &gpu_i10::Ring<'_>| {
                ring_work_doorbell(&mut db, j, off, v)
            };
            // P6-192 (A4): the early dashboard lent to the I14 step (#513's steps and the race read it), taken back after.
            if s.id == "i14-simbol" {
                if let Some(e) = early.take() {
                    *STEP_DASH_HW.lock() = Some(e);
                }
                // P6-291 (C-170 U1 a): with `--viteza-513`, the GSP-RM queues lent too, for the request sent again.
                // P6-298: and with `--q8-s2-viteza`, for the request sent again before each large shape of `--q8-s2`.
                if boost_wanted
                    && (STEP_BOOST_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst)
                        || Q8_S2_BOOST_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst))
                {
                    if let Some(prep) = i7.pop() {
                        *STEP_BOOST_HW.lock() = Some(StepBoostHw { bar0, prep });
                    }
                }
            }
            let r = match s.id {
                "i11-copiere" => {
                    gpu_i11::copy_step(p, &mut vf, &mut clock, j, st, l, gpu_i11::I11_BOARD_BYTES, Some(&permit), &mut lines, &mut bell)
                }
                "i12-q8-matvec" => gpu_i11::matvec_step(p, &mut vf, &mut clock, j, st, l, Some(&permit), &mut lines, &mut bell),
                "i13-strat" => {
                    gpu_i11::layer_step(p, &mut vf, &mut clock, j, st, l, gpu_i11::I13_BOARD, Some(&permit), &mut lines, &mut bell)
                }
                _ => gpu_i14::token_step(p, &mut vf, &mut clock, j, st, l, gpu_i14::MIC_BOARD, Some(&permit), &mut lines, &mut bell),
            };
            if let Some(e) = STEP_DASH_HW.lock().take() {
                early = Some(e);
            }
            if let Some(b) = STEP_BOOST_HW.lock().take() {
                i7.push(b.prep);
            }
            refused += vf.refused + db.refused;
            // P6-98 (C-148 point 3): the board's performance state, read once at the end of the chain (after I14 passed).
            if s.id == "i14-simbol" && r.is_ok() {
                if let Some(prep) = i7.last_mut() {
                    let mut rw = gpu_i6::hw::GspWriteWindow::new(bar0);
                    let mut vf = gpu_i6::hw::VramFence::new(bar0);
                    // P6-142: the early dashboard's last read while the max-speed request still holds (after the texts).
                    if let Some(e) = early.as_mut() {
                        let _ = e.read(p, "la final (dupa texte, inainte de stergerea cererii)", &mut clock, j, &mut lines);
                    }
                    let r = match boost.take() {
                        Some(b) => gpu_golden::boost_end(p, &mut rw, &mut vf, &mut clock, j, prep, st, &b, Some(&permit), &mut lines, |_| {}),
                        None => gpu_golden::pstate_step(p, &mut rw, &mut vf, &mut clock, j, prep, st, Some(&permit), &mut lines, |_| {}),
                    };
                    if let Err(e) = r {
                        lines.push(format!("{}: ks: starea de performanta necitita: {}", p, e));
                    }
                    // P6-105 (C-151 point 1): the dashboard, only when armed, after everything above is on the stick.
                    if rusd_wanted {
                        match early.take() {
                            // P6-142: the early dashboard, read a third time and stopped.
                            Some(e) => early_finish_hw(p, &mut rw, &mut vf, &mut clock, j, prep, st, &permit, &mut lines, e, false),
                            None => dashboard_hw(p, &mut rw, &mut vf, &mut clock, j, prep, st, &permit, &mut lines),
                        }
                    }
                    refused += rw.refused + vf.refused;
                }
            }
            r
        }
        #[cfg(feature = "gpu-scrie")]
        "bus-master-oprit" => match old {
            None => Ok(()),
            Some(o) => {
                let mut cfg = gpu_i6::hw::BusMasterOnlyConfig { dev: &d, refused: 0 };
                let r = gpu_pci::bus_master::restore_command(&mut cfg, &bm, j, o);
                refused += cfg.refused;
                r?;
                let now = d.command();
                if now != o {
                    lines.push(format!("{}: COMMAND {:#06x}, nu {:#06x} -> oprire completa (cablul scos 30 s)", p, now, o));
                    return Err(GpuError::VerifyFailed { offset: 4, expected: o as u32, actual: now as u32 });
                }
                lines.push(format!("{}: Bus Master oprit la loc (COMMAND {:#06x}, ca inainte)", p, o));
                Ok(())
            }
        },
        "tur-dupa" => {
            let mut cfg = ReadOnlyConfig { dev: &d, refused: 0 };
            let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
            let r = tour_on(p, &mut cfg, Some(addr), &mut win, &mut clock, j, &mut lines);
            refused += cfg.refused + win.refused;
            r
        }
        // Writing steps in a build that cannot write never get here (the chain stops before them).
        _ => Err(GpuError::NotPermitted(NOT_IN_OS)),
        };
        if refused > before {
            refused_by_step.push((s.id, refused - before));
        }
        r
    });
    // P6-106: the chain stopped after the boost was accepted: clear it while the channel may still answer (else it
    // ends by itself after 600 s).
    #[cfg(feature = "gpu-scrie")]
    if let (Some(b), Some(prep), Some(st)) = (boost.take(), i7.last_mut(), gs.as_mut()) {
        let mut rw = gpu_i6::hw::GspWriteWindow::new(bar0);
        let mut vf = gpu_i6::hw::VramFence::new(bar0);
        if let Err(e) = gpu_golden::boost_end(p, &mut rw, &mut vf, &mut clock, &mut j, prep, st, &b, Some(&permit), &mut lines, |_| {}) {
            lines.push(format!("{}: ks: stergerea cererii dupa oprire nu a mers ({}); se stinge singura dupa 600 s", p, e));
        }
        refused += rw.refused + vf.refused;
    }
    // P6-142: the chain stopped with the early dashboard still polling: its reads stopped all the same.
    #[cfg(feature = "gpu-scrie")]
    if let (Some(e), Some(prep), Some(st)) = (early.take(), i7.last_mut(), gs.as_mut()) {
        let mut rw = gpu_i6::hw::GspWriteWindow::new(bar0);
        let mut vf = gpu_i6::hw::VramFence::new(bar0);
        lines.push(format!("{}: kd lantul s-a oprit cu tabloul pornit devreme: opresc citirile", p));
        early_finish_hw(p, &mut rw, &mut vf, &mut clock, &mut j, prep, st, &permit, &mut lines, e, true);
        refused += rw.refused + vf.refused;
    }
    drop(_guard);
    #[cfg(feature = "gpu-scrie")]
    if let Some(snap) = e10_snap.as_ref().filter(|s| s.len() > 0) {
        gpu_i7::libos_dump(p, snap, "luate la i7-citit, scrise la finalul randului", &mut j, &mut lines);
    }
    // P6-674 (C-216, Cyber-GPU 547 p. 3 c): after the row's last RM call, the RC_TRIGGERED rows beside a #513 stop.
    #[cfg(feature = "gpu-scrie")]
    gpu_i14::rc_after_stop_lines(p, &j, gs.as_ref(), &mut lines);
    report_lines(p, &report, &mut lines);
    if refused > 0 {
        lines.push(format!("{}: adaptoarele OS au REFUZAT {} scrieri cerute in afara gardului", p, refused));
        let by: Vec<String> = refused_by_step.iter().map(|(id, n)| format!("{} {}", id, n)).collect();
        let after = refused - refused_by_step.iter().map(|(_, n)| n).sum::<usize>();
        lines.push(format!(
            "{}: scrierile refuzate pe pasi: {}{}",
            p,
            if by.is_empty() { String::from("-") } else { by.join(", ") },
            if after > 0 { format!("; in afara pasilor (stergerea cererii de viteza dupa o oprire) {}", after) } else { String::new() }
        ));
    }
    gpu_i6::close_and_check(p, false, &mut lines);
    // P6-413 (C191-4): an E10 stop says so in the result line (the cycle retries the row once on it).
    #[cfg(feature = "gpu-scrie")]
    let e10_note = e10_suffix(e10_snap.as_ref());
    #[cfg(not(feature = "gpu-scrie"))]
    let e10_note = String::new();
    lines.push(format!(
        "{}: rezultat lant: {} ({} scrieri){}",
        p,
        match &report.stopped_at {
            None => String::from("toti pasii au trecut"),
            Some((id, _)) => format!("oprit la {}", id),
        },
        report.writes,
        e10_note
    ));
    finish(lines)
}

/// P6-105 on the board: page → start → 3 × the interval → read → stop. The lines also go to `LAST_DASHBOARD`.
#[cfg(feature = "gpu-scrie")]
#[allow(clippy::too_many_arguments)]
fn dashboard_hw(
    p: &str,
    rw: &mut gpu_i6::hw::GspWriteWindow,
    vf: &mut gpu_i6::hw::VramFence,
    clock: &mut TscClock,
    j: &mut Journal,
    prep: &mut gpu_i7::I7Prep,
    st: &mut gpu_golden::GpuState,
    permit: &nvidia_ga104::gsp::HardwareWritePermit,
    lines: &mut Vec<String>,
) {
    let plan = nvidia_ga104::gsp::rusd::RusdPlan { enabled: true, ..Default::default() };
    let Some(mut page) = RusdPage::new() else {
        lines.push(format!("{}: kd tabloul de bord: nicio pagina libera sub 4 GiB; nimic trimis", p));
        return;
    };
    let start = match gpu_golden::dashboard_begin(rw, vf, clock, j, prep, st, &plan, page.phys, gpu_golden::DASHBOARD_BEGIN, Some(permit), |_| {}) {
        Ok(s) => s,
        Err(e) => {
            // A transport error: the page may already be GSP-RM's; it is never reused in this power-on.
            lines.push(format!("{}: kd tabloul de bord: eroare la pornire ({}); pagina ramane rezervata", p, e));
            return;
        }
    };
    if start.polling() {
        clock.delay_us(plan.poll_ms.saturating_mul(3).saturating_mul(1000));
    }
    match gpu_golden::dashboard_finish(rw, vf, clock, j, prep, st, &start, &mut page, Some(permit), |_| {}) {
        Ok((dash, stop)) => {
            let l = gpu_golden::dashboard_lines(p, &start, dash.as_ref(), &stop);
            *LAST_DASHBOARD.lock() = Some(l.clone());
            lines.extend(l);
            if stop.page_free(&start) {
                crate::mem::frame::free_frame(page.phys);
            }
        }
        Err(e) => lines.push(format!("{}: kd tabloul de bord: eroare la oprire ({}); pagina ramane rezervata", p, e)),
    }
}

/// P6-142 on the board: page → start (before the max-speed request) → 3 × the interval → the "before" read.
/// `None` = no page, a refusal or a transport error (the line says which; the request then goes as before).
#[cfg(feature = "gpu-scrie")]
#[allow(clippy::too_many_arguments)]
fn early_dashboard_hw(
    p: &str,
    rw: &mut gpu_i6::hw::GspWriteWindow,
    vf: &mut gpu_i6::hw::VramFence,
    clock: &mut TscClock,
    j: &mut Journal,
    prep: &mut gpu_i7::I7Prep,
    st: &mut gpu_golden::GpuState,
    permit: &nvidia_ga104::gsp::HardwareWritePermit,
    lines: &mut Vec<String>,
) -> Option<gpu_golden::EarlyDashboard<RusdPage>> {
    let plan = nvidia_ga104::gsp::rusd::RusdPlan { enabled: true, ..Default::default() };
    let Some(page) = RusdPage::new() else {
        lines.push(format!("{}: kd tabloul de bord: nicio pagina libera sub 4 GiB; nimic trimis", p));
        return None;
    };
    let phys = page.phys;
    let t0 = clock.now_us();
    let start = match gpu_golden::dashboard_begin(rw, vf, clock, j, prep, st, &plan, phys, gpu_golden::DASHBOARD_EARLY, Some(permit), |_| {}) {
        Ok(s) => s,
        Err(e) => {
            lines.push(format!("{}: kd tabloul de bord (devreme): eroare la pornire ({}); pagina ramane rezervata", p, e));
            return None;
        }
    };
    let Some(mut e) = gpu_golden::EarlyDashboard::new(start, plan, page, phys, t0) else {
        lines.push(format!("{}: kd ceasul termic: limitele propuse refuzate de biblioteca", p));
        return None;
    };
    // P6-583 (C-206 p. 5): the real card's dashboard: its readings are what the bridge's `placa` shows.
    e.for_bridge();
    if !e.start.polling() {
        lines.push(format!("{}: kd tabloul de bord (devreme): placa nu a acceptat toate comenzile; fara citiri", p));
        return Some(e);
    }
    clock.delay_us(plan.poll_ms.saturating_mul(3).saturating_mul(1000));
    e.before = e.read(p, "inainte de cererea de viteza maxima", clock, j, lines).map(|(d, _)| d);
    Some(e)
}

/// P6-142 on the board: the thermal watch's summary, then the reads stopped (`rusd_stop_poll_only`); `read_last` = one more
/// read first (the chain stopped early; otherwise the last read was taken before the max-speed request was cleared).
#[cfg(feature = "gpu-scrie")]
#[allow(clippy::too_many_arguments)]
fn early_finish_hw(
    p: &str,
    rw: &mut gpu_i6::hw::GspWriteWindow,
    vf: &mut gpu_i6::hw::VramFence,
    clock: &mut TscClock,
    j: &mut Journal,
    prep: &mut gpu_i7::I7Prep,
    st: &mut gpu_golden::GpuState,
    permit: &nvidia_ga104::gsp::HardwareWritePermit,
    lines: &mut Vec<String>,
    mut e: gpu_golden::EarlyDashboard<RusdPage>,
    read_last: bool,
) {
    if read_last {
        let _ = e.read(p, "la oprirea lantului", clock, j, lines);
    }
    lines.push(gpu_golden::watch_summary_line(p, &e.watch, j));
    match gpu_golden::dashboard_finish(rw, vf, clock, j, prep, st, &e.start, &mut e.page, Some(permit), |_| {}) {
        Ok((dash, stop)) => {
            let l = gpu_golden::dashboard_lines(p, &e.start, dash.as_ref(), &stop);
            *LAST_DASHBOARD.lock() = Some(l.clone());
            lines.extend(l);
            if stop.page_free(&e.start) {
                crate::mem::frame::free_frame(e.phys);
            }
        }
        Err(err) => lines.push(format!("{}: kd tabloul de bord: eroare la oprire ({}); pagina ramane rezervata", p, err)),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// P6-85 (C-116): the ASUS TUF laptop (GA106). The library knows it only for reading; its firmware leaves the board
// with Memory Space off, so nothing can be read until the "minimal wake-up" (`gpu tur --trezire`): one write in the
// PCI Command register (Memory Space on) for the tour, put back after it — also when the tour fails. No GPU register
// is ever written: BAR0 is reached through the read-only window.
// ---------------------------------------------------------------------------------------------------------------

/// The first NVIDIA board, when the library knows it as a family that may not be written (GA106, the laptop).
fn ga106_board() -> Option<crate::pci::Device> {
    let d = gpu::display_devices().into_iter().find(|d| d.vendor == gpu::NVIDIA)?;
    let (fam, _) = nvidia_ga104::ids::lookup_ampere(d.vendor, d.device)?;
    (!fam.writes_allowed()).then_some(d)
}

/// The fact lines of a tour and its summary.
fn tour_lines(p: &str, t: &nvidia_ga104::read_tour::Tour, lines: &mut Vec<String>) {
    for f in &t.facts {
        lines.push(format!("{}", f));
    }
    lines.push(format!("{}: tur de citire (C-54): {} fapte, {} citiri jurnalizate", p, t.facts.len(), t.reads));
}

/// The warning shown before `DA` for `gpu tur --trezire`.
pub const TREZIRE_WARNING: &[&str] = &[
    "ATENTIE: gpu tur --trezire (C-116) face o singura scriere in configuratia PCI a placii video:",
    "  pornesc bitul Memory Space din registrul Command, ca sa se poata citi placa (BOOT_0, GFW, VBIOS, FWSEC);",
    "  la final Command e repus cum l-a lasat firmware-ul (si daca turul pica). Niciun registru al placii nu se scrie.",
    "  Jurnalul merge pe stick (gpu-jurnal-NNN.txt) si se trimite in hub dupa.",
];

/// The tour with the minimal wake-up on any configuration / BAR0 (real board or model). `writes_cfg` = the
/// configuration writes the adapter let through (2 when the wake-up ran, 0 when it was not needed).
#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
fn awake_tour_on<C: ConfigSpace + ?Sized, M: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    cfg: &mut C,
    addr: Option<PciAddress>,
    bar0: &mut M,
    clock: &mut K,
    journal: &mut Journal,
    lines: &mut Vec<String>,
) {
    let permit = gpu_pci::mem_space::MemorySpacePermit::new("C-116 gpu tur --trezire (P6-85)");
    match nvidia_ga104::read_tour::run_tour_awake(cfg, addr, bar0, clock, journal, &permit) {
        Ok((t, wake)) => {
            tour_lines(p, &t, lines);
            lines.push(format!(
                "{}: trezirea minima: {}",
                p,
                match wake {
                    nvidia_ga104::read_tour::Wake::NotNeeded => "nu a fost nevoie (Memory Space era pornit), nicio scriere",
                    nvidia_ga104::read_tour::Wake::EnabledAndRestored => "Memory Space pornit pentru tur, apoi repus",
                }
            ));
        }
        Err(e) => lines.push(format!("{}: tur de citire (trezire C-116): {}", p, e)),
    }
}

/// `gpu tur` on the laptop (`awake` false: read only; with Memory Space off it stops with the reason) and
/// `gpu tur --trezire` (`awake` true: only in the test-stick build, after `DA`).
fn tour_ampere_board(p: &str, d: crate::pci::Device, awake: bool, mut lines: Vec<String>) -> Vec<String> {
    let addr = PciAddress { segment: 0, bus: d.bus, dev: d.dev, func: d.func };
    let (c, family) = {
        let mut cfg = ReadOnlyConfig { dev: &d, refused: 0 };
        match nvidia_ga104::probe::probe_config_ampere(&mut cfg, Some(addr)) {
            Ok(x) => x,
            Err(e) => {
                lines.push(format!("{}: {} cyber-gpu {}: {}", p, d.address(), gpu::CYBER_GPU_REV, e));
                return finish(lines);
            }
        }
    };
    lines.push(format!(
        "{}: {} {} (BAR0 {:#x}), familia {}, cyber-gpu {}",
        p, d.address(), c.model, c.bar0, family.name(), gpu::CYBER_GPU_REV
    ));
    if !awake && !c.memory_space_enabled() {
        lines.push(format!("{}: {}", p, nvidia_ga104::probe::MEMORY_SPACE_OFF));
        lines.push(format!("{}: {}", p, gpu::WAKE_HINT));
        lines.push(gpu::writes_line(0));
        return finish(lines);
    }
    if crate::time::since_boot_us().is_none() {
        lines.push(format!("{}: ceasul (TSC) nu e calibrat: limitele de timp nu se pot tine; nimic citit", p));
        return finish(lines);
    }
    let what = if awake { "gpu tur --trezire" } else { "gpu tur" };
    let live = match gpu_i6::live_open(what) {
        Ok(_) => true,
        Err(why) => {
            lines.push(format!("{}: jurnalul pe loc: nu (stick: {}); doar in log", p, why));
            false
        }
    };
    let mut j = gpu_i6::journal(live);
    let (refused, cfg_writes, remaps, map_failed) = {
        let _guard = WINDOW_LOCK.lock();
        let mut win = ReadOnlyBar0Window::with_len(c.bar0 & !0xFFF, nvidia_ga104::fuse::FUSE_WINDOW);
        let (refused, cfg_writes) = if awake {
            awake_on_board(p, &d, addr, &mut win, &mut j, &mut lines)
        } else {
            let mut cfg = ReadOnlyConfig { dev: &d, refused: 0 };
            match nvidia_ga104::read_tour::run_tour_ampere(&mut cfg, Some(addr), &mut win, &mut TscClock, &mut j) {
                Ok(t) => tour_lines(p, &t, &mut lines),
                Err(e) => lines.push(format!("{}: tur de citire: {}", p, e)),
            }
            (cfg.refused, 0)
        };
        (refused + win.refused, cfg_writes, win.remaps, win.map_failed)
    };
    let cmd = d.command();
    lines.push(format!(
        "{}: Command acum {:04x} (memorie {}, bus master {})",
        p, cmd, if cmd & 2 != 0 { "da" } else { "nu" }, if cmd & 4 != 0 { "da" } else { "nu" }
    ));
    gpu_i6::close_and_check(p, false, &mut lines);
    if map_failed {
        lines.push(format!("{}: maparea ferestrei a esuat (citirile au dat FFFFFFFF)", p));
    }
    lines.push(format!("{}: {} pagini mapate pe rand (doar citire, fereastra de 16 MiB)", p, remaps));
    lines.push(format!(
        "{}: scrieri: {} in configuratia PCI (registrul Command, trezirea C-116), 0 in registrele placii; {} cereri refuzate de adaptor",
        p, cfg_writes, refused
    ));
    finish(lines)
}

/// The wake-up on the real board: only the test-stick build has an adapter that can write the Command register.
/// Returns (refused, configuration writes let through).
#[cfg(feature = "gpu-scrie")]
fn awake_on_board(
    p: &str,
    d: &crate::pci::Device,
    addr: PciAddress,
    win: &mut ReadOnlyBar0Window,
    j: &mut Journal,
    lines: &mut Vec<String>,
) -> (usize, usize) {
    let mut cfg = gpu_i6::hw::MemorySpaceOnlyConfig { dev: d, refused: 0, written: 0 };
    awake_tour_on(p, &mut cfg, Some(addr), win, &mut TscClock, j, lines);
    (cfg.refused, cfg.written)
}

#[cfg(not(feature = "gpu-scrie"))]
fn awake_on_board(
    p: &str,
    _d: &crate::pci::Device,
    _addr: PciAddress,
    _win: &mut ReadOnlyBar0Window,
    _j: &mut Journal,
    lines: &mut Vec<String>,
) -> (usize, usize) {
    lines.push(format!("{}: {}", p, TREZIRE_REFUSED));
    (0, 0)
}

/// The refusal outside the test-stick build.
pub const TREZIRE_REFUSED: &str =
    "gpu tur --trezire: acest sistem nu poate scrie in placa (doar stick-ul de test, gpu-scrie); nimic scris";

/// P6-90 (C-117, ASUS os-301): the last `gpu tur --trezire` of this power-on that found facts, so `analiza` can put
/// them in the inventory when its own read-only tour finds Memory Space off (the laptop) — `analiza` never wakes the
/// board itself (0 writes).
#[derive(Clone)]
pub struct AwakeTour {
    /// PCI address of the board ("01:00.0"); None for the gpu-sim model.
    pub address: Option<String>,
    /// When the tour ran ("HH:MM:SS", from the RTC; "necunoscut" without it).
    pub when: String,
    pub lines: Vec<String>,
}

static LAST_AWAKE: crate::sched::Mutex<Option<AwakeTour>> = crate::sched::Mutex::new(None);

fn remember_awake(address: Option<String>, lines: &[String]) {
    if !lines.iter().any(|l| l.contains("fapt ")) {
        return; // a failed tour is not kept: an older good one stays the useful one
    }
    let when = match crate::drivers::rtc::now() {
        Some(t) => format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second),
        None => String::from("necunoscut"),
    };
    *LAST_AWAKE.lock() = Some(AwakeTour { address, when, lines: lines.to_vec() });
}

/// The last awake tour of this power-on for the board at `address` (None = the gpu-sim model).
pub fn last_awake(address: Option<&str>) -> Option<AwakeTour> {
    LAST_AWAKE.lock().as_ref().filter(|t| t.address.as_deref() == address).cloned()
}

/// `gpu tur --trezire` on the real board (the shell asked for `DA` first; outside `gpu-scrie` it refuses before).
pub fn tour_awake() -> Vec<String> {
    let p = "gpu0";
    let mut lines = Vec::new();
    let Some(d) = gpu::display_devices().into_iter().find(|d| d.vendor == gpu::NVIDIA) else {
        lines.push(String::from("nicio placa NVIDIA"));
        return finish(lines);
    };
    let address = d.address();
    let lines = tour_ampere_board(p, d, true, lines);
    remember_awake(Some(address), &lines);
    lines
}

/// `gpu tur --trezire --sim`: the wake-up and the tour on the gpu-sim model of the laptop (configuration from what
/// the laptop showed on 12 nov: `10de:2520`, Command 0; BAR0 = the observed workstation BAR0 with GA106 identity,
/// as in Cyber-GPU's own test), then the same on a model whose BOOT_0 does not answer (Command must still go back),
/// then the plain read-only tour on the laptop model (refused: Memory Space off).
#[cfg(feature = "test-gpu-sim")]
pub fn tour_awake_sim() -> Vec<String> {
    let p = "model";
    let mut lines = Vec::new();
    let live = gpu_i6::live_open("gpu tur --trezire --sim").is_ok();
    let mut j = gpu_i6::journal(live);
    let mut clock = gpu_sim::clock::SimClock::default();
    let mut cfg = gpu_sim::observed::observed_config();
    cfg.set_device_id(0x2520);
    cfg.write_raw(0x04, 0x0010_0000);
    cfg.writes = 0;
    let mut bar0 = gpu_sim::observed::observed_bar0();
    bar0.set(0, 0xb760_00a1);
    bar0.set(0xa00, 0x176a_1000);
    awake_tour_on(p, &mut cfg, None, &mut bar0, &mut clock, &mut j, &mut lines);
    lines.push(format!(
        "{}: laptop: {} scrieri in configuratie, {} in registre, Command dupa = {:04x}",
        p, cfg.writes, bar0.writes.len(), cfg.read_raw(0x04) & 0xffff
    ));
    // P6-90: the laptop model's awake tour is what `analiza --sim` may reuse (as the real one on the laptop).
    remember_awake(None, &lines);
    // BOOT_0 does not answer after the wake-up: the tour fails, Command must still be put back.
    let mut cfg2 = gpu_sim::pci::SimConfig::ga106_laptop_asus();
    let mut dead = gpu_sim::mmio::SimMmio::new(16 << 20);
    dead.set(0, 0xffff_ffff);
    let mut scratch = Journal::new(256);
    awake_tour_on("model nu raspunde", &mut cfg2, None, &mut dead, &mut clock, &mut scratch, &mut lines);
    lines.push(format!(
        "model nu raspunde: {} scrieri in configuratie, Command dupa = {:04x}",
        cfg2.writes, cfg2.read_raw(0x04) & 0xffff
    ));
    // The plain tour (no wake-up) on the laptop as the firmware leaves it: refused before any BAR0 read.
    let mut cfg3 = gpu_sim::pci::SimConfig::ga106_laptop_asus();
    let mut bar3 = gpu_sim::mmio::SimMmio::ga106_bar0();
    let mut scratch = Journal::new(256);
    match nvidia_ga104::read_tour::run_tour_ampere(&mut cfg3, None, &mut bar3, &mut clock, &mut scratch) {
        Ok(_) => lines.push(String::from("model fara trezire: turul a citit (NEASTEPTAT)")),
        Err(e) => lines.push(format!("model fara trezire: {}; {} citiri BAR0", e, bar3.reads.len())),
    }
    // The writing chain stays refused on GA106 (C-116 step 3).
    let mut cfg4 = gpu_sim::pci::SimConfig::ga106_laptop_asus();
    match nvidia_ga104::probe::probe_config(&mut cfg4, None) {
        Ok(_) => lines.push(String::from("model lant: GA106 acceptat de lant (NEASTEPTAT)")),
        Err(e) => lines.push(format!("model lant: GA106 refuzat de lant: {}", e)),
    }
    gpu_i6::close_and_check(p, false, &mut lines);
    gpu_i6::sim_lines(lines, "gpu tur --trezire")
}

// ---------------------------------------------------------------------------------------------------------------
// SIMULARE (test builds).
// ---------------------------------------------------------------------------------------------------------------

/// `gpu tur --sim`: the tour on the model of the workstation board built from its real answers (`gpu_sim::observed`).
#[cfg(feature = "test-gpu-sim")]
pub fn tour_sim() -> Vec<String> {
    let p = "model";
    let mut lines = Vec::new();
    let live = gpu_i6::live_open("gpu tur --sim").is_ok();
    let mut j = gpu_i6::journal(live);
    let mut cfg = gpu_sim::observed::observed_config();
    let mut bar0 = gpu_sim::observed::observed_bar0();
    let mut clock = gpu_sim::clock::SimClock::default();
    if let Err(e) = tour_on(p, &mut cfg, None, &mut bar0, &mut clock, &mut j, &mut lines) {
        lines.push(format!("{}: tur de citire: {}", p, e));
    }
    // P6-58: the VRAM zone of golden on the WPR2 values the board gave on 5 nov: after I7 (widened) it is the zone,
    // still the FRTS region (Booter did not widen it) or WPR2 down it is refused — before any VRAM write.
    let screen = nvidia_ga104::vram_window::screen_vram_range(0xe000_0000, 8192 * 1080, 0xe000_0000, gpu_golden::BAR1_LEN);
    match gpu_i7::layout_for(8 << 30) {
        Ok(l) => {
            for (what, wpr2) in [
                ("WPR2 largit dupa I7 (placa, 5 nov)", (0x1_f410_0000u64, 0x1_ffee_0000u64)),
                ("WPR2 doar FRTS (Booter nu l-a largit)", (0x1_ffe0_0000, 0x1_ffee_0000)),
            ] {
                let r = gpu_golden::zone(&l, wpr2, 8 << 30, screen, gpu_golden::BAR1_LEN);
                lines.push(match r {
                    Ok(z) => format!("{}: zona VRAM golden cu {}: {:#x}-{:#x}", p, what, z.start, z.end),
                    Err(e) => format!("{}: zona VRAM golden cu {}: REFUZATA ({})", p, what, e),
                });
            }
        }
        Err(e) => lines.push(format!("{}: zona VRAM golden: aranjamentul: {}", p, e)),
    }
    payload_sim_lines(&mut lines);
    // C-72: the fact `i6.trece` after I6, on the register values the board gave on 5 nov (os-242), on a cold board
    // and on a WPR2 that is not the FRTS region. Reads only, on throw-away models.
    // C-75: and after I7, WPR2 widened by Booter as on the board (0x1f4100000..0x1ffee0000).
    for (what, wpr2, stage) in [
        ("model dupa I6 (WPR2 ridicat ca pe placa, 5 nov)", Some((0x01ff_e000u32, 0x01ff_ee00u32)), "FRTS (dupa I6)"),
        ("model dupa I7 (WPR2 largit ca pe placa, 5 nov)", Some((0x01f4_1000, 0x01ff_ee00)), "largit pentru GSP-RM (dupa I7)"),
        ("model fara I6", None, "coborat (pornire rece)"),
        ("model cu WPR2 gresit", Some((0x01ff_0000, 0x01ff_1000)), "alta forma (de analizat)"),
    ] {
        let mut m = gpu_sim::mmio::SimMmio::ga104_bar0();
        if let Some((lo, hi)) = wpr2 {
            m.set(0x1fa824, lo);
            m.set(0x1fa828, hi);
        }
        let raised = wpr2.map(|_| String::from("RIDICAT"));
        let mut facts = alloc::vec![
            nvidia_ga104::read_tour::Fact::new("i6.vram", "8192 MiB"),
            nvidia_ga104::read_tour::Fact::new("i6.wpr2", raised.unwrap_or_else(|| String::from("coborat"))),
            nvidia_ga104::read_tour::Fact::new("i6.trece", if wpr2.is_some() { "nu" } else { "da" }),
            nvidia_ga104::read_tour::Fact::new("i6.wpr2.etapa", stage),
        ];
        let mut scratch = Journal::new(64);
        i6_result_fact(&mut facts, &mut m, &mut scratch);
        for f in facts.iter().filter(|f| f.key != "i6.vram" && f.key != "i6.wpr2" && f.key != "i6.wpr2.etapa") {
            lines.push(format!("{}: {}", what, f));
        }
    }
    gpu_i6::close_and_check(p, false, &mut lines);
    lines.push(gpu::writes_line(cfg.writes + bar0.writes.len() + gpu::journal_writes(&j)));
    gpu_i6::sim_lines(lines, "gpu tur")
}

/// `gpu lant --sim [--eroare]` (the shell asked for `DA` first): the chain with writes allowed on the models. I6
/// preparation on the read model of P6-40, Bus Master on the observed configuration model (off at the start, as on
/// the workstation), FWSEC-FRTS with the SIM FWSEC through the OS's real DMA area and the falcon model, the tour after
/// on the observed BAR0 with the same configuration model (so it shows Bus Master back off). `fault`: FWSEC halts with
/// an error (the chain must stop there and still put Bus Master back). `writes_allowed` false = the read-only chain of
/// every build without `gpu-scrie`: it must stop before Bus Master and still run the tour.
#[cfg(feature = "test-gpu-sim")]
pub fn chain_sim(fault: bool, writes_allowed: bool, variant: Option<u8>, i9: super::gpu_golden::I9Choice, flr_trial: bool) -> Vec<String> {
    use gpu_pci::bus_master::{restore_command, set_bus_master, BusMasterPermit};
    use gpu_sim::fake_gsp::FakeGsp;
    let p = "model";
    let mut lines = Vec::new();
    let what = match (fault, writes_allowed) {
        (_, false) => "gpu lant --sim --doar-citire",
        (true, _) => "gpu lant --sim --eroare",
        _ => "gpu lant --sim",
    };
    if let Err(why) = gpu_i6::live_open(what) {
        lines.push(format!("{}: jurnalul pe disc nu se poate scrie ({}): STOP", p, why));
        return gpu_i6::sim_lines(lines, "gpu lant");
    }
    let mut j = gpu_i6::journal(true);
    let settings = match nvidia_ga104::gsp::variants::settings(variant) {
        Ok(x) => x,
        Err(e) => {
            lines.push(format!("{}: {}; nimic scris", p, e));
            return gpu_i6::sim_lines(lines, "gpu lant");
        }
    };
    lines.push(format!("{}: {}", p, variant_line(variant)));
    lines.push(format!("{}: {}", p, super::gpu_golden::i9_line(i9)));
    settings.journal(variant, &mut j);
    let mut clock = gpu_sim::clock::SimClock::default();
    let mut ro = gpu_i6::sim_board();
    let mut cfg = gpu_sim::observed::observed_config();
    let cfg_before = cfg.writes;
    let bm = BusMasterPermit::new("C-55 gpu lant --sim (P6-42)");
    let mut old: Option<u16> = None;
    let mut frts = (0u64, 0u64);
    let mut i6c: Option<nvidia_ga104::i6_check::I6Check> = None;
    let mut g = FakeGsp::new();
    // P6-101: with the FLR trial, the reset from inside at the start, as on the board (WPR2 = 0 in a fresh model).
    let mut flr_cfg = gpu_sim::pci::SimConfig::workstation_rtx3070ti().with_flr();
    let flr = gpu_pci::flr::FlrPermit::new(FLR_REASON);
    if flr_trial {
        let r0 = sim_flr(&mut flr_cfg, &mut g, &mut clock, &flr, &mut j);
        lines.push(format!("{}: {}", p, r0.row()));
    }
    let mut i7p: Option<gpu_i7::I7Prep> = None;
    let mut e10_snap: Option<gpu_i7::LogSnapshot> = None; // P6-292 (E10)
    let mut sim_peer: Option<gpu_i8::SimPeer> = None;
    let mut gs: Option<gpu_golden::GpuState> = None;
    let mut rm = gpu_sim::fake_rm::FakeRm::new();
    // P6-106 (SIMULARE): in the cycle the RM model has a performance state (P8 idle, as os-313 read) and accepts the boost.
    let boost_wanted = BOOST_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst);
    if boost_wanted {
        rm.perf = Some(gpu_sim::fake_rm::SimPerf::new(SIM_BOOST_RULE.lock().unwrap_or_default()));
    }
    let mut boost: Option<nvidia_ga104::gsp::perf::BoostStart> = None;
    // P6-105 (SIMULARE): `--tablou` gives the RM model its RUSD page model (accepts, or refuses the start).
    let rusd_wanted = RUSD_ARMED.load(core::sync::atomic::Ordering::SeqCst);
    if rusd_wanted {
        rm.rusd = Some(gpu_sim::fake_rm::SimRusd::new(SIM_RUSD_RULE.lock().unwrap_or_default()));
    }
    // P6-142 (SIMULARE): the early dashboard, as on the board.
    let rusd_early = rusd_wanted && RUSD_EARLY.load(core::sync::atomic::Ordering::SeqCst);
    let mut early: Option<gpu_golden::EarlyDashboard<SimRusdPage>> = None;
    let mut vram = gpu_sim::pramin::SimBar0Vram::new(gpu_sim::vram::SimVram::new(8 << 30), 0);
    let mut sim_gpu: Option<gpu_i10::SimGpu> = None;
    let mut launched: Option<gpu_i10::Launched> = None;
    let report = run_chain_ready(WINDOW_CHAIN_C83, READY_IN_OS, writes_allowed, &mut j, |s, j| match s.id {
        "pregatire-i6" => match gpu_i6::prepare(p, &mut ro, j, &mut clock, &mut lines) {
            Some((_, c)) if c.passes() => {
                frts = c.frts;
                i6c = Some(c);
                Ok(())
            }
            _ => Err(step_failed("pregatirea I6 nu trece")),
        },
        "bus-master-pornit" => {
            let o = set_bus_master(&mut cfg, &bm, j, true)?;
            old = Some(o);
            lines.push(format!("{}: Bus Master pornit (COMMAND {:#06x} -> {:#06x})", p, o, cfg.read32(gpu_i6::PCI_COMMAND) as u16));
            Ok(())
        }
        "i6-fwsec-frts" => sim_i6_once(p, &mut g, &mut clock, j, frts, fault, &mut lines),
        "i6-wpr2-citit" => wpr2_step(p, &mut g, j, frts, &mut lines),
        "i7-booter-gsp" => {
            let Some(c) = i6c.as_ref() else { return Err(step_failed("lipseste pregatirea I6")) };
            let fw = gpu_i7::sim_firmware(j)?;
            lines.push(format!("{}: I7: fisierele de proba gpu-sim (NU fisierele NVIDIA) verificate", p));
            let prep = gpu_i7::prepare(p, &mut ro, j, &fw, c, settings, &sim_system_info(), &mut lines)?;
            gpu_i7::sim_expect(&mut g, &prep);
            let r = gpu_i7::booter(p, &mut g, &mut clock, j, &prep, None, &mut lines);
            // C-75: the model drops GSP mailbox writes after FWSEC (as the board did on 5 nov) until GSP is reset;
            // GSP-RM finds its queues only if the LibOS address was there when Booter started it.
            let seen = g.libos_at_booter;
            lines.push(format!(
                "{}: modelul: adresa LibOS vazuta de GSP-RM la pornire = {} (C-75)",
                p,
                seen.map_or_else(|| String::from("NIMIC"), |a| format!("{:#x}", a))
            ));
            let r = r.and_then(|()| {
                if seen == Some(prep.libos) {
                    Ok(())
                } else {
                    Err(step_failed("GSP-RM a pornit fara adresa LibOS (C-75)"))
                }
            });
            // P6-59 (SIM): the model's Booter widened WPR2 itself from our `GspFwWprMeta` (board, 5 nov: LO 0x1f4100000).
            if r.is_ok() {
                let lo = u64::from(g.read32_raw(0x1f_a824) >> 4) << 12;
                lines.push(format!("{}: modelul: WPR2 largit de Booter din GspFwWprMeta (inceput {:#x})", p, lo));
            }
            i7p = Some(prep);
            r
        }
        "i7-citit" => {
            let r = gpu_i7::after(p, &mut g, j, &mut lines);
            if let Some(prep) = i7p.as_ref() {
                e10_snap = Some(gpu_i7::libos_logs(p, prep, r.is_err(), j, &mut lines));
            }
            r
        }
        "i8-gsp-init" => {
            let Some(prep) = i7p.as_mut() else { return Err(step_failed("lipseste pregatirea I7")) };
            let sys = sim_system_info();
            let mut peer = gpu_i8::SimPeer::new(prep);
            let r = gpu_i8::init(p, &mut g, &mut clock, j, prep, &sys, None, &mut lines, |m| peer.poll(m));
            lines.push(format!("{}: modelul GSP-RM: mesaje primite {:?} (72 = SetSystemInfo, 73 = SetRegistry)", p, peer.seen));
            sim_peer = Some(peer);
            r
        }
        "i8e-golden" => {
            let (Some(prep), Some(c), Some(peer)) = (i7p.as_mut(), i6c.as_ref(), sim_peer.as_mut()) else {
                return Err(step_failed("lipseste I7/I8"));
            };
            // The workstation's screen as read on the board (os-195 `hw`): framebuffer at the start of BAR1.
            let screen = nvidia_ga104::vram_window::screen_vram_range(0xe000_0000, 8192 * 1080, 0xe000_0000, gpu_golden::BAR1_LEN);
            let wpr2 = gpu_golden::read_wpr2_after_i7(&mut g, j)?;
            lines.push(format!("{}: golden: WPR2 dupa I7 {:#x}..{:#x}", p, wpr2.0, wpr2.1));
            let zone = gpu_golden::zone(&gpu_i7::layout(c)?, wpr2, c.fb_size, screen, gpu_golden::BAR1_LEN)?;
            lines.push(format!(
                "{}: golden: WPR2 = cel cerut de GspFwWprMeta; zona driverului {:#x}-{:#x} (restul protejat)",
                p, zone.start, zone.end
            ));
            let st = gs.insert(gpu_golden::GpuState::new(zone)?);
            let r = gpu_golden::golden_step(p, &mut g, &mut vram, &mut clock, j, prep, st, None, &mut lines, |m| peer.serve(m, &mut rm));
            lines.push(format!(
                "{}: modelul RM: {} mesaje servite; VRAM model: {} cuvinte prin fereastra, {} scrieri in alte registre",
                p, peer.served, vram.words, vram.stray_writes.len()
            ));
            r
        }
        "i9-canal-lucru" => {
            let (Some(prep), Some(peer), Some(st)) = (i7p.as_mut(), sim_peer.as_mut(), gs.as_mut()) else {
                return Err(step_failed("lipseste golden"));
            };
            let r = gpu_golden::channel_step(p, &mut g, &mut vram, &mut clock, j, prep, st, None, &mut lines, i9, |m| peer.serve(m, &mut rm));
            lines.push(format!("{}: modelul RM: {} mesaje servite in total", p, peer.served));
            // P6-106 (SIMULARE): as on the board, only in the cycle; the RM model answers the performance controls.
            if r.is_ok() && boost_wanted {
                // P6-142 (SIMULARE): the dashboard before the request; the RM model renders the page before each read.
                if rusd_early {
                    let plan = nvidia_ga104::gsp::rusd::RusdPlan { enabled: true, ..Default::default() };
                    let t0 = clock.now_us();
                    match gpu_golden::dashboard_begin(&mut g, &mut vram, &mut clock, j, prep, st, &plan, SIM_RUSD_PHYS, gpu_golden::DASHBOARD_EARLY, None, |m| peer.serve(m, &mut rm)) {
                        Err(e) => lines.push(format!("{}: kd tabloul de bord (devreme): eroare la pornire ({}); pagina ramane rezervata", p, e)),
                        Ok(start) => {
                            early = gpu_golden::EarlyDashboard::new(start, plan, SimRusdPage(vec![0u8; 4096]), SIM_RUSD_PHYS, t0);
                            if let Some(e) = early.as_mut() {
                                if e.start.polling() {
                                    clock.delay_us(plan.poll_ms.saturating_mul(3).saturating_mul(1000));
                                    sim_render(&rm, &mut clock, &mut e.page);
                                    e.before = e.read(p, "inainte de cererea de viteza maxima", &mut clock, j, &mut lines).map(|(d, _)| d);
                                } else {
                                    lines.push(format!("{}: kd tabloul de bord (devreme): placa nu a acceptat toate comenzile; fara citiri", p));
                                }
                            }
                        }
                    }
                }
                if early.as_ref().is_some_and(|e| e.says_stop()) {
                    lines.push(format!("{}: ks: cererea de viteza maxima NU se trimite: ceasul termic spune oprire", p));
                } else {
                    match gpu_golden::boost_begin(p, &mut g, &mut vram, &mut clock, j, prep, st, None, &mut lines, |m| peer.serve(m, &mut rm)) {
                        Ok(b) => boost = Some(b),
                        Err(e) => lines.push(format!("{}: ks: cererea de viteza maxima nu s-a putut trimite: {}", p, e)),
                    }
                    // P6-142 (SIMULARE, model DEDUS): an accepted request puts the dashboard's model in P0 with the core
                    // clock raised, as NVIDIA's driver shows a boosted board.
                    if boost.as_ref().is_some_and(|b| b.answer == nvidia_ga104::gsp::perf::BoostAnswer::Accepted) {
                        if let Some(m) = rm.rusd.as_mut() {
                            m.pstate_mask = 1;
                            m.clk_graphics_mhz = SIM_BOOST_CLK_MHZ;
                        }
                    }
                    if let (Some(e), true) = (early.as_mut(), boost.is_some()) {
                        clock.delay_us((nvidia_ga104::gsp::rusd_watch::after_wait_ms(e.plan.poll_ms) * 1000) as u32);
                        sim_render(&rm, &mut clock, &mut e.page);
                        if let (Some(b), Some((a, _))) = (e.before, e.read(p, "dupa cererea de viteza maxima (1 s)", &mut clock, j, &mut lines)) {
                            lines.push(gpu_golden::boost_seen_line(p, &b, &a, j));
                        }
                    }
                }
            }
            // P6-161 (SIMULARE): as on the board; the RM model accepts the copy object on the work channel.
            if r.is_ok() && copy_engine_wanted() {
                if let Err(e) = gpu_golden::copy_object_step(p, &mut g, &mut vram, &mut clock, j, prep, st, None, &mut lines, |m| peer.serve(m, &mut rm)) {
                    lines.push(format!("{}: motorul de copiere: obiectul nu s-a putut aloca ({}); proba RAM <-> VRAM nu ruleaza", p, e));
                }
            }
            r
        }
        "i10-add64" => {
            let Some(st) = gs.as_mut() else { return Err(step_failed("lipseste I9")) };
            let Some(token) = st.space.as_ref().map(|(_, w)| w.doorbell_token) else { return Err(step_failed("lipseste I9")) };
            let gpu = sim_gpu.insert(gpu_i10::SimGpu::new(token));
            let stray = vram.stray_writes.len();
            let r = gpu_i10::add64_step(p, &mut vram, &mut clock, j, st, None, &mut lines, &mut |v, j, off, val, ring| {
                gpu.ring(v, off, val, ring)?;
                sim_journal_doorbell(j, off, val);
                Ok(())
            });
            lines.push(format!(
                "{}: modelul GPU: {} sonerie(i) cu jetonul {:#x}, {} lansari, {} invalidari TLB, {} scrieri in alte registre",
                p, gpu.rung, gpu.token, gpu.launches, vram.invalidates.len(), vram.stray_writes.len() - stray
            ));
            launched = Some(r?);
            Ok(())
        }
        "i10-cost-lansare" => {
            let (Some(st), Some(l), Some(gpu)) = (gs.as_mut(), launched.as_mut(), sim_gpu.as_mut()) else {
                return Err(step_failed("lipseste add64"));
            };
            let r = gpu_i10::cost_step(p, &mut vram, &mut clock, j, st, l, None, &mut lines, &mut |v, j, off, val, ring| {
                gpu.ring(v, off, val, ring)?;
                sim_journal_doorbell(j, off, val);
                Ok(())
            });
            lines.push(format!("{}: modelul GPU: {} sonerii in total, {} lansari (ceasul modelului: 4000 ns pe lansare)", p, gpu.rung, gpu.launches));
            r.map(|_| ())
        }
        "i11-copiere" | "i12-q8-matvec" | "i13-strat" | "i14-simbol" => {
            let (Some(st), Some(l), Some(gpu)) = (gs.as_mut(), launched.as_mut(), sim_gpu.as_mut()) else {
                return Err(step_failed("lipseste I10"));
            };
            let stray = vram.stray_writes.len();
            let mut bell = |v: &mut gpu_sim::pramin::SimBar0Vram, j: &mut Journal, off: u64, val: u32, ring: &gpu_i10::Ring<'_>| {
                gpu.ring(v, off, val, ring)?;
                sim_journal_doorbell(j, off, val);
                Ok(())
            };
            let r = match s.id {
                "i11-copiere" => {
                    lines.push(format!("{}: I11 in SIMULARE: {} octeti (pe placa {}; acelasi cod)", p, gpu_i11::I11_SIM_BYTES, gpu_i11::I11_BOARD_BYTES));
                    gpu_i11::copy_step(p, &mut vram, &mut clock, j, st, l, gpu_i11::I11_SIM_BYTES, None, &mut lines, &mut bell)
                }
                "i12-q8-matvec" => gpu_i11::matvec_step(p, &mut vram, &mut clock, j, st, l, None, &mut lines, &mut bell),
                "i14-simbol" => {
                    lines.push(format!("{}: I14 in SIMULARE: modelul de control de pe discul de test (pe placa: {}; acelasi cod)", p, gpu_i14::MIC_BOARD));
                    gpu_i14::token_step(p, &mut vram, &mut clock, j, st, l, gpu_i14::MIC_SIM, None, &mut lines, &mut bell)
                }
                _ => {
                    lines.push(format!(
                        "{}: I13 in SIMULARE: strat E {} / {} capete (pe placa E {} / {}; acelasi cod)",
                        p, gpu_i11::I13_SIM.0, gpu_i11::I13_SIM.1, gpu_i11::I13_BOARD.0, gpu_i11::I13_BOARD.1
                    ));
                    gpu_i11::layer_step(p, &mut vram, &mut clock, j, st, l, gpu_i11::I13_SIM, None, &mut lines, &mut bell)
                }
            };
            lines.push(format!(
                "{}: modelul GPU: {} sonerii in total, {} lansari, {} scrieri in alte registre",
                p, gpu.rung, gpu.launches, vram.stray_writes.len() - stray
            ));
            // P6-98 (C-148 point 3): the performance state at the end of the chain, as on the board (the RM model answers).
            if s.id == "i14-simbol" && r.is_ok() {
                if let (Some(prep), Some(peer)) = (i7p.as_mut(), sim_peer.as_mut()) {
                    // P6-142 (SIMULARE): the early dashboard's last read while the request still holds, as on the board.
                    if let Some(e) = early.as_mut() {
                        sim_render(&rm, &mut clock, &mut e.page);
                        let _ = e.read(p, "la final (dupa texte, inainte de stergerea cererii)", &mut clock, j, &mut lines);
                    }
                    let cleared = boost.is_some();
                    let r = match boost.take() {
                        Some(b) => gpu_golden::boost_end(p, &mut g, &mut vram, &mut clock, j, prep, st, &b, None, &mut lines, |m| peer.serve(m, &mut rm)),
                        None => gpu_golden::pstate_step(p, &mut g, &mut vram, &mut clock, j, prep, st, None, &mut lines, |m| peer.serve(m, &mut rm)),
                    };
                    if let Err(e) = r {
                        lines.push(format!("{}: ks: starea de performanta necitita: {}", p, e));
                    }
                    // P6-142 (SIMULARE): the early dashboard stopped (its model back to idle once the request is cleared).
                    if let Some(mut e) = early.take() {
                        if cleared {
                            if let Some(m) = rm.rusd.as_mut() {
                                m.pstate_mask = 1 << 8;
                                m.clk_graphics_mhz = 210;
                            }
                        }
                        sim_render(&rm, &mut clock, &mut e.page);
                        lines.push(gpu_golden::watch_summary_line(p, &e.watch, j));
                        match gpu_golden::dashboard_finish(&mut g, &mut vram, &mut clock, j, prep, st, &e.start, &mut e.page, None, |m| peer.serve(m, &mut rm)) {
                            Ok((dash, stop)) => {
                                let l = gpu_golden::dashboard_lines(p, &e.start, dash.as_ref(), &stop);
                                *LAST_DASHBOARD.lock() = Some(l.clone());
                                lines.extend(l);
                            }
                            Err(err) => lines.push(format!("{}: kd tabloul de bord: eroare la oprire ({}); pagina ramane rezervata", p, err)),
                        }
                    } else if rusd_wanted {
                    // P6-105 (SIMULARE): the dashboard as on the board; the RM model renders the page during the wait.
                        let plan = nvidia_ga104::gsp::rusd::RusdPlan { enabled: true, ..Default::default() };
                        let phys = SIM_RUSD_PHYS;
                        match gpu_golden::dashboard_begin(&mut g, &mut vram, &mut clock, j, prep, st, &plan, phys, gpu_golden::DASHBOARD_BEGIN, None, |m| peer.serve(m, &mut rm)) {
                            Err(e) => lines.push(format!("{}: kd tabloul de bord: eroare la pornire ({}); pagina ramane rezervata", p, e)),
                            Ok(start) => {
                                let mut page = SimRusdPage(vec![0u8; 4096]);
                                if start.polling() {
                                    clock.delay_us(plan.poll_ms.saturating_mul(3).saturating_mul(1000));
                                    if let Some(m) = rm.rusd.as_ref() {
                                        let now = clock.now_us().saturating_mul(1000).max(1);
                                        let b = m.render(now);
                                        page.0[..b.len()].copy_from_slice(&b);
                                    }
                                }
                                match gpu_golden::dashboard_finish(&mut g, &mut vram, &mut clock, j, prep, st, &start, &mut page, None, |m| peer.serve(m, &mut rm)) {
                                    Ok((dash, stop)) => {
                                        let l = gpu_golden::dashboard_lines(p, &start, dash.as_ref(), &stop);
                                        *LAST_DASHBOARD.lock() = Some(l.clone());
                                        lines.extend(l);
                                        if rm.rusd.as_ref().is_some_and(|m| m.phys.is_none()) {
                                            lines.push(format!("{}: kd modelul: zona comuna oprita (adresa stearsa)", p));
                                        } else if rm.rusd.as_ref().is_some_and(|m| m.phys.is_some()) {
                                            // P6-115: no `INIT(0)` sent: the model still holds the page (as on the board).
                                            lines.push(format!("{}: kd modelul: zona comuna lasata pornita (adresa pastrata, ca driverul NVIDIA)", p));
                                        }
                                    }
                                    Err(e) => lines.push(format!("{}: kd tabloul de bord: eroare la oprire ({}); pagina ramane rezervata", p, e)),
                                }
                            }
                        }
                    }
                }
            }
            r
        }
        "bus-master-oprit" => match old {
            None => Ok(()),
            Some(o) => {
                restore_command(&mut cfg, &bm, j, o)?;
                lines.push(format!("{}: Bus Master oprit la loc (COMMAND {:#06x})", p, cfg.read32(gpu_i6::PCI_COMMAND) as u16));
                Ok(())
            }
        },
        "tur-dupa" => {
            let mut bar0 = gpu_sim::observed::observed_bar0();
            tour_on(p, &mut cfg, None, &mut bar0, &mut clock, j, &mut lines)
        }
        _ => Err(GpuError::NotPermitted(NOT_IN_OS)),
    });
    if let Some(snap) = e10_snap.as_ref().filter(|s| s.len() > 0) {
        gpu_i7::libos_dump(p, snap, "luate la i7-citit, scrise la finalul randului", &mut j, &mut lines);
    }
    sim_e10_dump_check(p, &mut j, &mut lines);
    // P6-674: as on the board (SIMULARE: `gpu oprire513-sim` plants the stop; `gpu rc513-sim` an RC_TRIGGERED after it).
    gpu_i14::rc_after_stop_lines(p, &j, gs.as_ref(), &mut lines);
    report_lines(p, &report, &mut lines);
    // P6-101 (C-152 point 1, SIMULARE): the FLR trial — WPR2 is up after the chain; the reset from inside must lower
    // it, then I6 runs a second time on the same model (as Cyber-GPU's T138).
    if flr_trial && report.stopped_at.is_none() {
        let r = sim_flr(&mut flr_cfg, &mut g, &mut clock, &flr, &mut j);
        lines.push(format!("{}: proba FLR: {}", p, r.row()));
        lines.push(format!("{}: proba FLR: {}", p, r.verdict.meaning()));
        if r.verdict.chain_may_run() {
            let again = sim_i6_once(p, &mut g, &mut clock, &mut j, frts, false, &mut lines)
                .and_then(|()| wpr2_step(p, &mut g, &mut j, frts, &mut lines));
            lines.push(format!(
                "{}: proba FLR: I6 a doua oara in aceeasi pornire: {}",
                p,
                match again {
                    Ok(()) => String::from("TRECE (WPR2 ridicat din nou)"),
                    Err(e) => format!("NU TRECE ({})", e),
                }
            ));
        }
    }
    let outside = g.writes.iter().filter(|&&(o, _)| !(gpu_i6::GSP_LO..=gpu_i6::GSP_HI).contains(&u64::from(o))).count();
    lines.push(format!(
        "{}: modelul: {} blocuri DMA copiate din RAM; {} scrieri falcon, {} in afara ferestrei GSP; configuratie: {} scrieri; COMMAND la final {:#06x}",
        p, g.dma_blocks, g.writes.len(), outside, cfg.writes - cfg_before, cfg.read32(gpu_i6::PCI_COMMAND) as u16
    ));
    gpu_i6::close_and_check(p, false, &mut lines);
    lines.push(format!(
        "{}: rezultat lant: {} ({} scrieri){}",
        p,
        match &report.stopped_at {
            None => String::from("toti pasii au trecut"),
            Some((id, _)) => format!("oprit la {}", id),
        },
        report.writes,
        e10_suffix(e10_snap.as_ref())
    ));
    gpu_i6::sim_lines(lines, "gpu lant")
}

/// P6-413 (C191-4): the end of the chain's result line when `i7-citit` recognized E10 (else empty).
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
fn e10_suffix(snap: Option<&gpu_i7::LogSnapshot>) -> String {
    match snap.and_then(|s| s.e10.as_ref()) {
        Some(_) => format!("; {} (GSP-RM oprit singur, vezi randul E10 de mai sus)", gpu_i7::E10_MARK),
        None => String::new(),
    }
}

/// P6-292 (SIMULARE): the model writes nothing into the LibOS logs, so the copy is checked on three words of the
/// os-529 failure (`gpu-jurnal-267`, LOGINIT): one journal line each, in the agreed form, in order.
#[cfg(feature = "test-gpu-sim")]
fn sim_e10_dump_check(p: &str, j: &mut Journal, lines: &mut Vec<String>) {
    let mut snap = gpu_i7::LogSnapshot::default();
    snap.words[0] = alloc::vec![(0, 0x123), (2, 0x8060_0000_142d_2000), (4, 0x0000_000c_e285_5f00)];
    snap.words[2] = alloc::vec![(0x0f, 0x0000_000c_e7ef_6fa0)];
    let mut scratch = Journal::new(16);
    let mut out = Vec::new();
    gpu_i7::libos_dump(p, &snap, "proba", &mut scratch, &mut out);
    let got: Vec<String> = scratch.events().map(|e| alloc::string::ToString::to_string(e)).collect();
    let want = [
        "text e10 libos LOGINIT = \"000 0000000000000123\"",
        "text e10 libos LOGINIT = \"002 80600000142d2000\"",
        "text e10 libos LOGINIT = \"004 0000000ce2855f00\"",
        "text e10 libos LOGRM = \"00f 0000000ce7ef6fa0\"",
    ];
    assert!(got == want, "E10: copierea cuvintelor LibOS: {:?}", got);
    assert!(out.len() == 1 && out[0].contains("4 cuvinte") && out[0].contains("LOGINIT 3, LOGINTR 0, LOGRM 1"), "E10: {:?}", out);
    // P6-413 (C191-4): the E10 pattern on words of the os-553 failure (`gpu-jurnal-355`): LOGINIT 0x119 non-zero words,
    // one 0xbadf... read; a start that worked (0x6f) or a Booter refusal (nothing written) is not E10.
    let fail = [(0, 0x123u64), (0x070, 3), (0x071, 0x132_f5a6), (0x0ff, 0xffff_ffff_badf_ffff)];
    let sig = gpu_i7::e10_signature(0x119, &fail).unwrap_or_default();
    assert!(sig.contains("LOGINIT 0x119") && sig.contains("cuvantul 0ff = 0xffffffffbadfffff"), "E10: semnatura: {}", sig);
    assert!(gpu_i7::e10_signature(0x6f, &fail[..2]).is_none() && gpu_i7::e10_signature(0, &[]).is_none(), "E10: semnatura falsa");
    assert!(e10_suffix(Some(&gpu_i7::LogSnapshot { e10: Some(sig), ..Default::default() })).contains(gpu_i7::E10_MARK));
    assert!(e10_suffix(None).is_empty() && e10_suffix(Some(&gpu_i7::LogSnapshot::default())).is_empty());
    j.push(gpu_core::diag::Event::Note("SIMULARE: E10: copierea cuvintelor LibOS verificata (4 cuvinte)"));
    lines.push(format!("{}: SIMULARE: E10: copierea cuvintelor LibOS verificata (4 cuvinte, o linie de jurnal fiecare)", p));
}

/// SIMULATION: step I6 (FWSEC-FRTS) on the model `g`; also the second I6 of the FLR trial (P6-101).
#[cfg(feature = "test-gpu-sim")]
fn sim_i6_once(
    p: &str,
    g: &mut gpu_sim::fake_gsp::FakeGsp,
    clock: &mut gpu_sim::clock::SimClock,
    j: &mut Journal,
    frts: (u64, u64),
    fault: bool,
    lines: &mut Vec<String>,
) -> GpuResult<()> {
    use gpu_sim::fake_gsp::{SimFault, SimHsImage, SimUcode, GSP_BASE};
    use nvidia_ga104::gsp::hs_load::{self, HsUcode};
        let (desc, ucode, sig) = gpu_i6::sim_fwsec();
        let (u, img) = hs_load::fwsec_frts_image(&desc, &ucode, &sig, frts.0)
            .and_then(|img| Ok((HsUcode::from_fwsec_v3(&desc)?, img)))?;
        let image = match gpu_i6::dma_put(&img) {
            Ok(i) => i,
            Err(why) => {
                lines.push(format!("{}: zona DMA: {}", p, why));
                return Err(step_failed("zona DMA"));
            }
        };
        lines.push(format!("{}: zona DMA: {:#x} octeti la adresa fizica {:#x} (recitita)", p, image.len, image.phys));
        g.frts = (0, 0);
        g.fwsec_mapper_at = Some(0x340);
        if fault {
            g.fault = SimFault::FrtsError(0x00e1);
        }
        g.sim_expect(SimHsImage {
            falcon: GSP_BASE,
            ucode: SimUcode::FwsecFrts,
            imem_pa: 0,
            code: img[..0x1000].to_vec(),
            dmem_pa: 0,
            data: img[0x1000..0x1600].to_vec(),
            sig_dmem_addr: 0x100,
            ucode_id: 5,
            engine_id_mask: 0x400,
            bootvec: 0,
        });
        g.sysmem = Some((image.phys, gpu_i6::dma_bytes(&image)));
        if gpu_i6::i6_falcon(p, g, clock, j, &u, &image, frts, None, lines) {
            Ok(())
        } else {
            Err(step_failed("FWSEC-FRTS a esuat (vezi randul pasului I6)"))
        }
}

/// SIMULATION: the board for `flr_reset` (the FLR seen by the configuration model is passed on to the GSP model
/// before BAR0 is read again, as in Cyber-GPU's T138).
#[cfg(feature = "test-gpu-sim")]
struct SimFlrBoard<'a> {
    cfg: &'a mut gpu_sim::pci::SimConfig,
    gsp: &'a mut gpu_sim::fake_gsp::FakeGsp,
    seen: u32,
}

#[cfg(feature = "test-gpu-sim")]
impl<'a> nvidia_ga104::flr_reset::FlrBoard for SimFlrBoard<'a> {
    type Bar0 = gpu_sim::fake_gsp::FakeGsp;
    type Cfg = gpu_sim::pci::SimConfig;
    fn bar0(&mut self) -> &mut Self::Bar0 {
        while self.seen < self.cfg.flr_count {
            self.seen += 1;
            self.gsp.sim_flr();
        }
        self.gsp
    }
    fn cfg(&mut self) -> &mut Self::Cfg {
        self.cfg
    }
}

#[cfg(feature = "test-gpu-sim")]
fn sim_flr(
    cfg: &mut gpu_sim::pci::SimConfig,
    g: &mut gpu_sim::fake_gsp::FakeGsp,
    clock: &mut gpu_sim::clock::SimClock,
    permit: &gpu_pci::flr::FlrPermit,
    j: &mut Journal,
) -> nvidia_ga104::flr_reset::FlrReport {
    let seen = cfg.flr_count;
    let mut b = SimFlrBoard { cfg, gsp: g, seen };
    nvidia_ga104::flr_reset::reset_if_wpr2_up(&mut b, clock, permit, None, j)
}

/// P6-106 (SIMULARE): how the RM model answers the boost (`gpu lant --sim --ciclu-viteza [refuz]`); `None` = accept.
#[cfg(feature = "test-gpu-sim")]
pub static SIM_BOOST_RULE: crate::sched::Mutex<Option<gpu_sim::fake_rm::BoostRule>> = crate::sched::Mutex::new(None);

/// SIMULATION: the doorbell journaled as on the board (`ring_work_doorbell`), so the journal check sees it.
#[cfg(feature = "test-gpu-sim")]
fn sim_journal_doorbell(j: &mut Journal, off: u64, v: u32) {
    j.push(gpu_core::diag::Event::Note("soneria canalului de lucru (I10): scriere fara recitire"));
    j.push(gpu_core::diag::Event::MmioWrite { bar: 0, offset: off, before: 0, written: v, after: 0 });
}

/// SIMULATION: the PCI facts of the workstation model (gpu-sim), as `gpu_i8::system_info` reads them on the board.
#[cfg(feature = "test-gpu-sim")]
fn sim_system_info() -> nvidia_ga104::gsp::sysinfo::SystemInfoInput {
    use gpu_sim::workstation as w;
    nvidia_ga104::gsp::sysinfo::SystemInfoInput {
        bar0: w::BAR0_BASE,
        bar1: w::BAR1_BASE,
        bar3: w::BAR3_BASE,
        domain: 0,
        bus: w::BUS,
        slot: 0,
        vendor: w::VENDOR,
        device: w::DEVICE,
        subsys_vendor: w::SUBSYS_VENDOR,
        subsys_device: w::SUBSYS_DEVICE,
        revision: w::REVISION,
        is_primary: true,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// P6-62 step 3: `kronos --gpu`.
// ---------------------------------------------------------------------------------------------------------------

/// Set by the shell only after Adrian typed `DA` for `kronos --gpu` (the same question as `gpu lant`); taken by the
/// first `kronos_gpu` call. Without it the board is never touched and `/bin/kronos` stays on the processor.
pub static KRONOS_ARMED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-95 (C-141): the I9 of the chain `kronos --gpu` runs. `None` = `c135`, the only I9 that passed on the real board
/// (os-305/os-306); the test cycle (P6-96) may set another one for one run. `gpu lant` without `--i9` is unchanged.
pub static KRONOS_I9: crate::sched::Mutex<Option<super::gpu_golden::I9Choice>> = crate::sched::Mutex::new(None);

/// The I9 of the next `kronos --gpu` chain (taken: it never outlives one run).
pub fn kronos_i9() -> super::gpu_golden::I9Choice {
    KRONOS_I9.lock().take().unwrap_or(super::gpu_golden::I9Choice::C135)
}

/// Kernel stack of the thread that runs the chain for `kronos --gpu`.
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
const KRONOS_STACK: usize = 256 * 1024;
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
static KRONOS_SIM: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
static KRONOS_LINES: crate::sched::Mutex<Option<Vec<String>>> = crate::sched::Mutex::new(None);

/// The chain thread of `kronos --gpu`: runs the chain once, hands its lines to the waiting system call.
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
fn kronos_chain_thread() {
    let sim = KRONOS_SIM.load(core::sync::atomic::Ordering::SeqCst);
    let i9 = kronos_i9();
    #[cfg(feature = "test-gpu-sim")]
    let lines = if sim { chain_sim(false, true, None, i9, false) } else { chain(None, i9) };
    #[cfg(not(feature = "test-gpu-sim"))]
    let lines = {
        let _ = sim;
        chain(None, i9)
    };
    if let Some((used, size)) = crate::sched::stack_used() {
        crate::info!("gpu: kronos --gpu: stiva firului lantului: {} KiB folositi din {} KiB", used.div_ceil(1024), size / 1024);
    }
    *KRONOS_LINES.lock() = Some(lines);
}

/// What a `kronos --gpu` call gives back to `/bin/kronos` (P6-99): a question of the check after the board (the CPU
/// logits of `token` at `pos`, from its fast engine), or the end: the board's greedy tokens (or why not) and the chain's lines.
pub enum KronosStep {
    Verifica { token: usize, pos: usize },
    Gata(Result<Vec<usize>, String>, Vec<String>),
}

/// A `kronos --gpu` request (call 43 from `/bin/kronos`): the whole window chain with the request queued for its
/// `i14-simbol` step (the board is set up only inside the chain; every token judged against the processor). Returns the
/// board's greedy tokens, or why not (then `/bin/kronos` generates on the processor), and the chain's lines; with
/// `os_check` (P6-99, C-148 point 2) first the questions of the check after the board, one per call (answered by
/// [`kronos_answer`]).
pub fn kronos_gpu(path: &str, prompt: Vec<usize>, n: usize, sim: bool, os_check: bool) -> KronosStep {
    use core::sync::atomic::Ordering;
    if !KRONOS_ARMED.swap(false, Ordering::SeqCst) {
        return KronosStep::Gata(Err(String::from("fara DA de la shell (kronos --gpu se porneste doar din shell, cu DA)")), Vec::new());
    }
    if sim && !cfg!(feature = "test-gpu-sim") {
        return KronosStep::Gata(Err(String::from("--gpu-sim exista doar in build-ul de test")), Vec::new());
    }
    if !sim && !cfg!(feature = "gpu-scrie") {
        return KronosStep::Gata(Err(String::from("acest sistem nu poate scrie in placa (doar stick-ul de test, gpu-scrie)")), Vec::new());
    }
    #[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
    {
        *gpu_i14::KRONOS_RESULT.lock() = None;
        *gpu_i14::KRONOS_JOB.lock() = Some(gpu_i14::KronosJob { path: String::from(path), prompt, n, os_check });
        {
            let mut c = gpu_i14::OS_CHECK.lock();
            c.owner = if os_check { crate::sched::current_id() } else { 0 };
            c.want = None;
            c.handed = false;
            c.answer = None;
        }
        crate::info!(
            "gpu: kronos --gpu: lantul porneste{} cu cererea la i14-simbol{}",
            if sim { " (SIMULARE)" } else { "" },
            if os_check { "; verificarea dupa placa: /bin/kronos (motorul rapid)" } else { "" }
        );
        // The chain is deep (the window steps, the falcon/GSP models in SIMULATION, the model at I14): it runs on its
        // own kernel thread with a big stack, not on this program's 16 KiB kernel stack (P6-60: that overflowed and
        // corrupted the heap). This thread waits for it.
        KRONOS_SIM.store(sim, Ordering::SeqCst);
        *KRONOS_LINES.lock() = None;
        crate::sched::spawn_with_stack(kronos_chain_thread, KRONOS_STACK);
        kronos_wait()
    }
    #[cfg(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")))]
    {
        let _ = (path, prompt, n, os_check);
        KronosStep::Gata(Err(String::from("acest sistem nu poate scrie in placa")), Vec::new())
    }
}

/// P6-99: `/bin/kronos`'s answer to the question at `pos` (its fast engine's logits, or why it could not compute them);
/// then waits for the next question or the end. `None` = this thread made no `kronos --gpu` request with the check. An
/// answer to a question the chain no longer waits for (it gave up) is dropped.
pub fn kronos_answer(pos: usize, logits: Result<Vec<f32>, String>) -> Option<KronosStep> {
    #[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
    {
        {
            let mut c = gpu_i14::OS_CHECK.lock();
            if c.owner == 0 || c.owner != crate::sched::current_id() {
                return None;
            }
            if c.handed && c.want.map(|w| w.1) == Some(pos) {
                c.answer = Some(logits);
            }
        }
        Some(kronos_wait())
    }
    #[cfg(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")))]
    {
        let _ = (pos, logits);
        None
    }
}

/// The calling thread waits for the chain's end or (with the check after the board) its next question.
#[cfg(any(feature = "gpu-scrie", feature = "test-gpu-sim"))]
fn kronos_wait() -> KronosStep {
    let me = crate::sched::current_id();
    let got = gpu_i14::wait_for(u64::MAX, || {
        if let Some(l) = KRONOS_LINES.lock().take() {
            return Some(Err(l));
        }
        let mut c = gpu_i14::OS_CHECK.lock();
        match c.want {
            Some((token, pos)) if c.owner == me && !c.handed => {
                c.handed = true;
                Some(Ok((token, pos)))
            }
            _ => None,
        }
    });
    let lines = match got {
        Some(Ok((token, pos))) => return KronosStep::Verifica { token, pos },
        Some(Err(lines)) => lines,
        None => return KronosStep::Gata(Err(String::from("programul a fost oprit inainte de sfarsitul lantului")), Vec::new()),
    };
    gpu_i14::OS_CHECK.lock().owner = 0;
    // A chain that stopped before I14 never took the request.
    let left = gpu_i14::KRONOS_JOB.lock().take().is_some();
    let res = gpu_i14::KRONOS_RESULT.lock().take().unwrap_or_else(|| {
        Err(String::from(if left { "lantul s-a oprit inainte de i14-simbol" } else { "niciun raspuns de la i14-simbol" }))
    });
    KronosStep::Gata(res, lines)
}
