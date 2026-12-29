//! P6-56 step 3 (command C-72, Adrian's "da i7-i10"): I10 of the window chain in the OS — the first computation on the
//! work channel opened at I9 (`i10-add64`) and the cost of one launch (`i10-cost-lansare`).
//!
//! `i10-add64`: the program `add64` (64 f32 additions, one block of 64 threads, compiled by Cyber-GPU with NAK for SM 8.6;
//! our own program, a copy of their `tools/nak/out/add64.sm86.sass` at the pinned commit, checked by
//! `tools/after-gpu.sh`), its constant buffer (the addresses of A, B, C at 0x28/0x30/0x38), the inputs, C filled with NaN,
//! the QMD and a zeroed semaphore are written into VRAM (zone of golden/I9) and mapped in our page tables; the compute
//! setup and one pushbuffer (invalidate caches, launch, semaphore release) go into the work channel's ring
//! (`WorkQueue`). Then, in this order (Cyber-GPU's note `C-72_soneria-i10.md`):
//! 1. every collected VRAM word through the VRAM window, each read back;
//! 2. the TLB invalidate of our page directory, once, after the tables are written and before the first doorbell;
//! 3. **the work-channel doorbell** `push::DOORBELL` (0xBB0090, from NVIDIA's MIT 570.144 headers; documented, NOT YET
//!    OBSERVED on the board) = the token GSP-RM gave at I9 — the only new register write of I10, through its own fence
//!    (`gpu_i6::hw::DoorbellFence`: that one offset, that one value);
//! 4. the semaphore read through the VRAM window until it is the 64-bit value we asked for (≤ 2 s), then C, compared
//!    **bit for bit** with the CPU (`gpu_compute::reference::add_ftz`, the FTZ addition NAK compiled). Anything else is
//!    a failure, never a guess. The window register is put back on every path.
//!
//! `i10-cost-lansare`: Cyber-GPU's measurement 1 (`launch_cost`): a start record, then 16 launches of the same QMD, each
//! followed by a timestamp release (the GPU's own clock); one more doorbell; the 17 records read back and analysed
//! (every payload present and in order) → median / min / max ns per launch.
//!
//! Written and tested by Cyber-GPU only in SIMULATION; in the OS tested in QEMU with the `gpu-sim` command processor
//! running behind the doorbell on the VRAM model. On the board it is a first try.
//!
//! Sources: Cyber-GPU (our library, pinned in kernel/Cargo.toml): `gsp::work_queue`, `qmd`, `launch_cost`,
//! `vram_window`, `push::DOORBELL`; their simulation test of the first launch (`gsp::user_space`, I10b) for the order of
//! the buffers. Nothing copied from other projects.

#![cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]

use alloc::{format, string::String, vec::Vec};
use gpu_core::diag::Journal;
use gpu_core::error::{GpuError, GpuResult};
use gpu_core::hal::{poll_until, Clock, Mmio};
use nvidia_ga104::gsp::golden::{GoldenMemory, Mapping};
use nvidia_ga104::gsp::work_queue::{
    compute_setup, read_semaphore, ChannelMemory, WorkQueue, LOCAL_MEM_WINDOW, SHARED_MEM_WINDOW,
};
use nvidia_ga104::gsp::HardwareWritePermit;
use nvidia_ga104::launch_cost;
use nvidia_ga104::mmu::SysMapping;
use nvidia_ga104::push::{PushBuf, DOORBELL};
use nvidia_ga104::qmd::ComputeQmd;
use nvidia_ga104::vram_window::VramWindow;

use super::gpu_golden::{flush, GpuState, Pending, VramZone};

/// `add64` for SM 8.6 (NAK), 240 bytes: a copy of Cyber-GPU's `tools/nak/out/add64.sm86.sass` (commit pinned in
/// kernel/Cargo.toml); `tools/after-gpu.sh` checks it is the same file. Registers per thread from their dump: 19.
pub(super) const ADD64: &[u8] = include_bytes!("gpu_prog/add64.sm86.sass");
const ADD64_REGISTERS: u32 = 19;
/// The completion value: both 32-bit halves matter (a GPU that wrote only one half would not match).
pub(super) const DONE: u64 = 0x1_0000_0007;
/// How long the driver waits for the semaphore / the last timestamp record.
pub(super) const WAIT_US: u64 = 2_000_000;
/// The launch-cost measurement: 16 launches, payloads 0x500..=0x510.
const COST_LAUNCHES: u32 = 16;
const COST_FIRST: u32 = 0x500;

/// What the GPU needs to see for one doorbell, given to the board's doorbell (unused there) and to the simulated GPU
/// (which fetches exactly these through the page tables).
#[cfg_attr(not(feature = "test-gpu-sim"), allow(dead_code))]
pub(super) struct Ring<'a> {
    pub root: u64,
    pub ring_va: u64,
    pub entries: u32,
    pub userd_va: u64,
    pub maps: &'a [Mapping],
    /// P6-62 (C-83, I11+): host-RAM buffers (the OS's DMA pages) the GPU reads or writes through its PTEs.
    pub sys: &'a [SysMapping],
}

/// Buffers of the `add64` launch, all mapped in our VA.
pub(super) struct Add64 {
    pub prog: Mapping,
    pub cbuf: Mapping,
    pub a: Mapping,
    pub b: Mapping,
    pub c: Mapping,
    pub qmd: Mapping,
    pub sem: Mapping,
    want: Vec<u32>,
}

/// The work channel's pushbuffer area (P6-62): 16 KiB = two #513 tokens in flight (`kronos_model::push_bytes_per_token(12)`
/// = 7 832 B each; Cyber-GPU's answer of 7 Nov, `C-83_i14.md`). I10 had 4 KiB, too small for even one #513 token.
/// P6-95 (C-141, answer to question 2 of Cyber-GPU's C-139 note): 32 KiB, because the way that passed on the board at os-306
/// (an invalidation before every launch) needs 9 440 B per #513 token (`kronos_speed::ModelLimits::k513`).
/// P6-307 (os-547: `--pas-q8` stopped with "bufferul de comenzi nu are loc pentru o parte a pasului"; Cyber-GPU's count,
/// C-169 plan §32: the 8-bit step = 827 QMD = 39 728 B of commands per step, ~79 KiB with the next step made ready):
/// 128 KiB, room for two such steps in flight and margin. The token paths keep sizing their batches on the old 32 KiB
/// ([`PUSH_BYTES_TOKENS`]), so generation submits exactly as before.
pub(super) const PUSH_BYTES: u64 = 0x20000;

/// P6-666 (C-216, centre's note of 29 Dec 04:11, the board's proba-24 of 01e3b0b: 0 steps of 4 000): at 24 layers x E 768
/// with 8 accumulated micro-batches one step is 7 633 launches = 367 376 B of commands (guard on two slots: 30 parts up to
/// the cut + 1 after), 2.8 x the 128 KiB above, so the run stopped before step 1. The pushbuffer area is 1 MiB, ONLY on a
/// row with `--mareste-24` (a probe: `punct-proba.ck`, no model): one step + the next step's first piece = 734 752 B fit,
/// and 28 layers (`model_mare`'s top, ~429 KiB a step by the same count) too. The same programs, registers and commands;
/// only the area they are written in is larger. Every other row keeps 128 KiB, byte for byte as before (P6-677: and the R-4 pair row, below).
pub(super) const PUSH_BYTES_24: u64 = 0x10_0000;

/// P6-666: the pushbuffer area of this chain: [`PUSH_BYTES_24`] with `--mareste-24` (the probe row or the SIMULARE switch
/// `gpu mareste24-sim 1`), [`PUSH_BYTES`] otherwise.
/// P6-677 (C-216, PREDAREA Cyber-GPU 548: the pair row `--act-comun --ln-comun` at 16 x 768): the board's own counts of
/// cand-886f were 124 080 B (2 577 launches) for the night's row, 126 960 B (+60 launches) with `--act-comun` and
/// 129 840 B (+120) with `--ln-comun`, so the pair is 132 720 B (2 757 launches) > 131 072 B: with 128 KiB P6-307 would
/// stop it before step 1 (`NU A RULAT`). [`PUSH_BYTES_24`] also on a row with BOTH words (or both SIMULARE switches
/// `gpu act-comun-sim 1` + `gpu ln-comun-sim 1`); the same programs, registers and commands as the probe of P6-666 that
/// ran on the board (proba-24c, 29 Dec); a row with one word or none keeps 128 KiB, byte for byte as before.
pub(super) fn push_bytes() -> u64 {
    use core::sync::atomic::Ordering::SeqCst;
    let r4_pair = super::gpu_tur::TRAIN_513_ACT_SHARED.load(SeqCst) && super::gpu_tur::TRAIN_513_LN_SHARED.load(SeqCst);
    if super::gpu_tur::TRAIN_513_GROW24.load(SeqCst) || r4_pair {
        PUSH_BYTES_24
    } else {
        PUSH_BYTES
    }
}

/// P6-307: the pushbuffer size the token paths (the batch of positions per doorbell, P6-145) size themselves on —
/// the 32 KiB of P6-95, unchanged, so a larger area changes nothing in generation.
pub(super) const PUSH_BYTES_TOKENS: u64 = 0x8000;

/// What I10 keeps for the launch cost.
pub(super) struct Launched {
    pub(super) k: Add64,
    pub(super) push: Mapping,
    pub(super) wq: WorkQueue,
}

/// The inputs (the same as Cyber-GPU's simulation test, so the results compare): x = i/4 − 3, y = i²/7.
fn inputs() -> (Vec<f32>, Vec<f32>) {
    ((0..64).map(|i| i as f32 * 0.25 - 3.0).collect(), (0..64).map(|i| (i * i) as f32 / 7.0).collect())
}

pub(super) fn put_bytes<W: ChannelMemory + ?Sized>(w: &mut W, pa: u64, bytes: &[u8]) -> GpuResult<()> {
    for (i, ch) in bytes.chunks(4).enumerate() {
        let mut b = [0u8; 4];
        b[..ch.len()].copy_from_slice(ch);
        w.write_u32(pa + 4 * i as u64, u32::from_le_bytes(b))?;
    }
    Ok(())
}

fn f32_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Allocates, maps and fills the buffers (collected, written at the next flush).
fn buffers(st: &mut GpuState) -> GpuResult<Add64> {
    let mut m = || st.mem.alloc_mapped(0x1000, 0x1000);
    let (prog, cbuf, a, b, c, qmd, sem) = (m()?, m()?, m()?, m()?, m()?, m()?, m()?);
    let (x, y) = inputs();
    let mut want = alloc::vec![0.0f32; 64];
    gpu_compute::reference::add_ftz(&x, &y, &mut want)?;
    let w = st.mem.writer_mut();
    put_bytes(w, prog.pa, ADD64)?;
    let mut cb = alloc::vec![0u8; 0x100];
    for (off, va) in [(0x28usize, a.va), (0x30, b.va), (0x38, c.va)] {
        cb[off..off + 8].copy_from_slice(&va.to_le_bytes());
    }
    put_bytes(w, cbuf.pa, &cb)?;
    put_bytes(w, a.pa, &f32_bytes(&x))?;
    put_bytes(w, b.pa, &f32_bytes(&y))?;
    put_bytes(w, c.pa, &f32_bytes(&[f32::NAN; 64]))?;
    let q = ComputeQmd {
        program_va: prog.va,
        registers: ADD64_REGISTERS,
        cbuf0_va: cbuf.va,
        cbuf0_size: 0x100,
        grid: [1, 1, 1],
        block: [64, 1, 1],
        release: None,
    };
    put_bytes(w, qmd.pa, &q.to_bytes()?)?;
    put_bytes(w, sem.pa, &[0; 16])?;
    Ok(Add64 { prog, cbuf, a, b, c, qmd, sem, want: want.iter().map(|v| v.to_bits()).collect() })
}

/// Reads through the VRAM window (writes refused: everything is written by `flush`, read back there).
pub(super) struct Reader<'w, 'a, M: Mmio + ?Sized>(&'w mut VramWindow<'a, M>);

impl<M: Mmio + ?Sized> ChannelMemory for Reader<'_, '_, M> {
    fn write_u32(&mut self, _pa: u64, _v: u32) -> GpuResult<()> {
        Err(GpuError::NotPermitted("I10: scrierile VRAM doar prin colector"))
    }
    fn read_u32(&mut self, pa: u64) -> GpuResult<u32> {
        self.0.read_u32(pa)
    }
}

/// P6-173 (command-center note of 24 Nov 03:12): the marks of the last submission through [`kick_and_wait`] (us since
/// boot, 0 = no clock): 0 the submission starts (pushbuffer written), 1 pushbuffer written, 2 flush done, 3 TLB
/// invalidated, 4 doorbell rung, 5 the last record seen, 6 the records read back. Only read by the training probe.
pub(super) static KICK_MARKS: [core::sync::atomic::AtomicU64; 7] = [const { core::sync::atomic::AtomicU64::new(0) }; 7];

/// P6-173: sets mark `i` of [`KICK_MARKS`] to now.
pub(super) fn kick_mark(i: usize) {
    if let Some(m) = KICK_MARKS.get(i) {
        m.store(crate::time::since_boot_us().unwrap_or(0), core::sync::atomic::Ordering::Relaxed);
    }
}

/// P6-173: the six gaps between the marks of the last submission (us), `None` if a mark is missing or out of order.
pub(super) fn kick_gaps() -> Option<[u64; 6]> {
    let m: [u64; 7] = core::array::from_fn(|i| KICK_MARKS[i].load(core::sync::atomic::Ordering::Relaxed));
    if m.iter().any(|&v| v == 0) || m.windows(2).any(|w| w[1] < w[0]) {
        return None;
    }
    Some(core::array::from_fn(|i| m[i + 1] - m[i]))
}

/// Flush + TLB invalidate (window put back), the doorbell, then `wait` on the window (window put back on every path).
#[allow(clippy::too_many_arguments)]
pub(super) fn kick_and_wait<V: Mmio + ?Sized, K: Clock + ?Sized, T>(
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    permit: Option<&HardwareWritePermit>,
    zone: &VramZone,
    pending: &Pending,
    words: &mut u64,
    root: u64,
    bell: (u64, u32),
    ring: &Ring<'_>,
    doorbell: &mut dyn FnMut(&mut V, &mut Journal, u64, u32, &Ring<'_>) -> GpuResult<()>,
    wait: impl FnOnce(&mut Reader<'_, '_, V>, &mut K) -> GpuResult<T>,
) -> GpuResult<T> {
    kick(vbar, clock, journal, permit, zone, pending, words, root, bell, ring, doorbell)?;
    wait_window(vbar, clock, journal, permit, zone, wait)
}

/// P6-217 (cyber-gpu note C-157_P2zg step 2): the first half of [`kick_and_wait`] — the pending VRAM writes flushed, the
/// TLB invalidated, the doorbell rung — with no wait, so the CPU can prepare the next submission while the board works.
#[allow(clippy::too_many_arguments)]
pub(super) fn kick<V: Mmio + ?Sized, K: Clock + ?Sized>(
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    permit: Option<&HardwareWritePermit>,
    zone: &VramZone,
    pending: &Pending,
    words: &mut u64,
    root: u64,
    bell: (u64, u32),
    ring: &Ring<'_>,
    doorbell: &mut dyn FnMut(&mut V, &mut Journal, u64, u32, &Ring<'_>) -> GpuResult<()>,
) -> GpuResult<()> {
    flush(&mut *vbar, &mut *journal, permit, zone, pending, words)?;
    kick_mark(2);
    {
        let mut vw = VramWindow::new(&mut *vbar, &mut *journal, permit, zone.vram_size, &zone.protected)?;
        let r = vw.invalidate_tlb(&mut *clock, root);
        let back = vw.restore();
        r.and(back)?;
    }
    kick_mark(3);
    doorbell(&mut *vbar, &mut *journal, bell.0, bell.1, ring)?;
    kick_mark(4);
    Ok(())
}

/// P6-217: the second half of [`kick_and_wait`] — `wait` run with a reader over the VRAM window, the window restored.
pub(super) fn wait_window<V: Mmio + ?Sized, K: Clock + ?Sized, T>(
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    permit: Option<&HardwareWritePermit>,
    zone: &VramZone,
    wait: impl FnOnce(&mut Reader<'_, '_, V>, &mut K) -> GpuResult<T>,
) -> GpuResult<T> {
    let mut vw = VramWindow::new(&mut *vbar, &mut *journal, permit, zone.vram_size, &zone.protected)?;
    let r = wait(&mut Reader(&mut vw), clock);
    let back = vw.restore();
    r.and_then(|t| back.map(|_| t))
}

/// Step `i10-add64`. `vbar` = the VRAM-window fence; `doorbell` writes the work-channel doorbell (board: its own fence;
/// SIMULATION: the GPU model runs the channel).
#[allow(clippy::too_many_arguments)]
pub(super) fn add64_step<V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    st: &mut GpuState,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    doorbell: &mut dyn FnMut(&mut V, &mut Journal, u64, u32, &Ring<'_>) -> GpuResult<()>,
) -> GpuResult<Launched> {
    let words0 = st.vram_words;
    let r = (|| {
        let w = st.space.as_ref().map(|(_, w)| w.clone()).ok_or(GpuError::InvalidArgument("I10: lipseste canalul de lucru"))?;
        let k = buffers(st)?;
        let push = st.mem.alloc_mapped(push_bytes(), 0x1000)?;
        let mut wq = WorkQueue::new(&w, push)?;
        let mut buf = [0u32; 16];
        let mut pb = PushBuf::new(&mut buf);
        compute_setup(&mut pb, LOCAL_MEM_WINDOW, SHARED_MEM_WINDOW)?;
        let n = pb.len();
        wq.submit(st.mem.writer_mut(), &buf[..n])?;
        let bell = wq.launch_and_signal(st.mem.writer_mut(), k.qmd.va, k.sem.va, DONE)?;
        if bell.bar0_offset != DOORBELL || bell.value != w.doorbell_token {
            return Err(GpuError::InvalidArgument("I10: soneria nu e cea documentata sau jetonul difera"));
        }
        let root = st.mem.root();
        let maps = [w.ring, push, k.prog, k.cbuf, k.a, k.b, k.c, k.qmd, k.sem];
        let ring = Ring { root, ring_va: w.ring.va, entries: w.entries, userd_va: w.ring.va + w.userd_offset, maps: &maps, sys: &[] };
        let GpuState { pending, zone, vram_words, .. } = &mut *st;
        let (sem, c) = kick_and_wait(vbar, clock, journal, permit, zone, pending, vram_words, root, (bell.bar0_offset, bell.value), &ring, doorbell, |rd, clock| {
            let mut last = 0;
            let got = poll_until(clock, WAIT_US, 100, || {
                last = read_semaphore(rd, k.sem.pa).ok()?;
                (last == DONE).then_some(())
            });
            if got.is_err() {
                return Ok((last, Vec::new()));
            }
            let c = (0..64).map(|i| rd.read_u32(k.c.pa + 4 * i)).collect::<GpuResult<Vec<u32>>>()?;
            wq.update_get(rd)?;
            Ok((last, c))
        })?;
        if sem != DONE {
            lines.push(format!("{}: I10: semaforul = {:#x} dupa {} ms (asteptat {:#x}): placa nu a terminat", p, sem, WAIT_US / 1000, DONE));
            return Err(GpuError::Timeout { waited_us: WAIT_US });
        }
        let diff = c.iter().zip(&k.want).filter(|(a, b)| a != b).count();
        if diff != 0 {
            let first = c.iter().zip(&k.want).position(|(a, b)| a != b).unwrap_or(0);
            lines.push(format!(
                "{}: I10: add64: {} din 64 rezultate diferite de procesor (primul la {}: {:#010x}, asteptat {:#010x})",
                p, diff, first, c[first], k.want[first]
            ));
            return Err(GpuError::VerifyFailed { offset: first as u32 * 4, expected: k.want[first], actual: c[first] });
        }
        wq.retire(k.sem.va, DONE)?;
        Ok(Launched { k, push, wq })
    })();
    match r {
        Ok(l) => {
            lines.push(format!(
                "{}: pas I10 add64: ok (64 rezultate identice bit cu bit cu procesorul; semafor {:#x}; soneria canalului {:#x} o data; {} cuvinte VRAM scrise si recitite)",
                p,
                DONE,
                DOORBELL,
                st.vram_words - words0
            ));
            Ok(l)
        }
        Err(e) => {
            lines.push(format!("{}: pas I10 add64: ESEC: {} (oprit la prima eroare)", p, e));
            Err(e)
        }
    }
}

/// Step `i10-cost-lansare`: 16 launches with a timestamp release after each, one doorbell, the records analysed.
#[allow(clippy::too_many_arguments)]
pub(super) fn cost_step<V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    st: &mut GpuState,
    l: &mut Launched,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    doorbell: &mut dyn FnMut(&mut V, &mut Journal, u64, u32, &Ring<'_>) -> GpuResult<()>,
) -> GpuResult<u64> {
    let r = (|| {
        let w = st.space.as_ref().map(|(_, w)| w.clone()).ok_or(GpuError::InvalidArgument("I10: lipseste canalul de lucru"))?;
        let bytes = (u64::from(COST_LAUNCHES) + 1) * launch_cost::RECORD;
        let rec = st.mem.alloc_mapped(0x1000, 0x1000)?;
        put_bytes(st.mem.writer_mut(), rec.pa, &alloc::vec![0u8; bytes as usize])?;
        let mut words = alloc::vec![0u32; 256];
        let mut pb = PushBuf::new(&mut words);
        launch_cost::encode(&mut pb, l.k.qmd.va, rec.va, COST_LAUNCHES, COST_FIRST)?;
        let n = pb.len();
        let bell = l.wq.submit(st.mem.writer_mut(), &words[..n])?;
        if bell.bar0_offset != DOORBELL || bell.value != w.doorbell_token {
            return Err(GpuError::InvalidArgument("I10: soneria nu e cea documentata sau jetonul difera"));
        }
        let root = st.mem.root();
        let k = &l.k;
        let maps = [w.ring, l.push, k.prog, k.cbuf, k.a, k.b, k.c, k.qmd, k.sem, rec];
        let ring = Ring { root, ring_va: w.ring.va, entries: w.entries, userd_va: w.ring.va + w.userd_offset, maps: &maps, sys: &[] };
        let last_pa = rec.pa + launch_cost::RECORD * u64::from(COST_LAUNCHES);
        let want_last = COST_FIRST + COST_LAUNCHES;
        let wq = &mut l.wq;
        let GpuState { pending, zone, vram_words, .. } = &mut *st;
        let rec_bytes = kick_and_wait(vbar, clock, journal, permit, zone, pending, vram_words, root, (bell.bar0_offset, bell.value), &ring, doorbell, |rd, clock| {
            let mut last = 0;
            if poll_until(clock, WAIT_US, 100, || {
                last = rd.read_u32(last_pa).ok()?;
                (last == want_last).then_some(())
            })
            .is_err()
            {
                return Ok(Err(last));
            }
            let mut b = Vec::with_capacity(bytes as usize);
            for o in (0..bytes).step_by(4) {
                b.extend_from_slice(&rd.read_u32(rec.pa + o)?.to_le_bytes());
            }
            wq.update_get(rd)?;
            Ok(Ok(b))
        })?;
        let b = match rec_bytes {
            Ok(b) => b,
            Err(last) => {
                lines.push(format!(
                    "{}: I10 cost: ultima inregistrare = {:#x} dupa {} ms (asteptat {:#x}): placa nu a terminat",
                    p, last, WAIT_US / 1000, want_last
                ));
                return Err(GpuError::Timeout { waited_us: WAIT_US });
            }
        };
        let cost = launch_cost::analyze(&b, COST_LAUNCHES, COST_FIRST)?;
        lines.push(format!("{}: I10 {}", p, cost.line()));
        // P6-98 (C-147 stage 0 (b)): the cost of an empty launch also on the stick (`kl …` rows), not only on the screen.
        nvidia_ga104::kronos_perf::journal_launch_cost(&cost, journal);
        Ok(cost.median_ns)
    })();
    match r {
        Ok(m) => {
            lines.push(format!("{}: pas I10 cost lansare: ok (mediana {} ns, masurata de ceasul placii)", p, m));
            // P6-338 (C-173 3a): the gap probe, only when the cycle asked for it, right after the cost of an empty launch.
            if super::gpu_tur::GAP_PROBE_IN_CYCLE.load(core::sync::atomic::Ordering::SeqCst) {
                gap_step(p, vbar, clock, journal, st, l, permit, lines, doorbell)?;
            }
            Ok(m)
        }
        Err(e) => {
            lines.push(format!("{}: pas I10 cost lansare: ESEC: {} (oprit la prima eroare)", p, e));
            Err(e)
        }
    }
}

/// P6-338 (C-173 3a, cyber-gpu note `C-173_3a_proba-gol.md`, `69c93fe`): launches per series of the gap probe.
pub(super) const GAP_LAUNCHES: u32 = 64;
/// Payload of the gap probe's first record (series `s` starts at `GAP_FIRST + s · 0x1_0000`).
const GAP_FIRST: u32 = 0x600;

/// The `kl gol …` journal rows: per series G1…G4, the median, min and max ns of one launch.
const GAP_ROWS: [[&str; 3]; 4] = [
    ["kl gol g1 median (ns)", "kl gol g1 minim (ns)", "kl gol g1 maxim (ns)"],
    ["kl gol g2 median (ns)", "kl gol g2 minim (ns)", "kl gol g2 maxim (ns)"],
    ["kl gol g3 median (ns)", "kl gol g3 minim (ns)", "kl gol g3 maxim (ns)"],
    ["kl gol g4 median (ns)", "kl gol g4 minim (ns)", "kl gol g4 maxim (ns)"],
];

/// P6-338 (C-173 3a): the gap probe — the same `add64` QMD as `i10-cost-lansare`, four series of 64 launches in ONE
/// submission (G1 nothing before each launch, G2 the step's full cache invalidation bit for bit, G3 the global-data bit
/// alone, G4 nothing again = G1's witness), a timestamp record after each launch. Nothing new for the board: the
/// program, the invalidation method and the timestamp release are all already sent by the step. Every record must be
/// there (else an error, never a guessed number); the 5 lines of `GapProbe::lines` go to the screen and the stick, the
/// medians / min / max as `kl gol …` rows. Never in the step.
#[allow(clippy::too_many_arguments)]
pub(super) fn gap_step<V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    st: &mut GpuState,
    l: &mut Launched,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    doorbell: &mut dyn FnMut(&mut V, &mut Journal, u64, u32, &Ring<'_>) -> GpuResult<()>,
) -> GpuResult<()> {
    let n = GAP_LAUNCHES;
    let r = (|| {
        let w = st.space.as_ref().map(|(_, w)| w.clone()).ok_or(GpuError::InvalidArgument("proba golului: lipseste canalul de lucru"))?;
        let per = (u64::from(n) + 1) * launch_cost::RECORD;
        let bytes = per * launch_cost::GAP_SERIES.len() as u64;
        let rec = st.mem.alloc_mapped(0x2000, 0x1000)?;
        put_bytes(st.mem.writer_mut(), rec.pa, &alloc::vec![0u8; bytes as usize])?;
        let mut words = alloc::vec![0u32; launch_cost::gap_probe_words(n as usize)];
        let mut pb = PushBuf::new(&mut words);
        launch_cost::encode_gap_probe(&mut pb, l.k.qmd.va, rec.va, n, GAP_FIRST)?;
        let len = pb.len();
        let bell = l.wq.submit(st.mem.writer_mut(), &words[..len])?;
        if bell.bar0_offset != DOORBELL || bell.value != w.doorbell_token {
            return Err(GpuError::InvalidArgument("proba golului: soneria nu e cea documentata sau jetonul difera"));
        }
        let root = st.mem.root();
        let k = &l.k;
        let maps = [w.ring, l.push, k.prog, k.cbuf, k.a, k.b, k.c, k.qmd, k.sem, rec];
        let ring = Ring { root, ring_va: w.ring.va, entries: w.entries, userd_va: w.ring.va + w.userd_offset, maps: &maps, sys: &[] };
        let last_series = launch_cost::GAP_SERIES.len() - 1;
        let last_pa = rec.pa + per * last_series as u64 + launch_cost::RECORD * u64::from(n);
        let want_last = launch_cost::gap_first_payload(GAP_FIRST, last_series).wrapping_add(n);
        let wq = &mut l.wq;
        let GpuState { pending, zone, vram_words, .. } = &mut *st;
        let rec_bytes = kick_and_wait(vbar, clock, journal, permit, zone, pending, vram_words, root, (bell.bar0_offset, bell.value), &ring, doorbell, |rd, clock| {
            let mut last = 0;
            if poll_until(clock, WAIT_US, 100, || {
                last = rd.read_u32(last_pa).ok()?;
                (last == want_last).then_some(())
            })
            .is_err()
            {
                return Ok(Err(last));
            }
            let mut b = Vec::with_capacity(bytes as usize);
            for o in (0..bytes).step_by(4) {
                b.extend_from_slice(&rd.read_u32(rec.pa + o)?.to_le_bytes());
            }
            wq.update_get(rd)?;
            Ok(Ok(b))
        })?;
        let b = match rec_bytes {
            Ok(b) => b,
            Err(last) => {
                lines.push(format!(
                    "{}: proba golului: ultima inregistrare = {:#x} dupa {} ms (asteptat {:#x}): placa nu a terminat",
                    p, last, WAIT_US / 1000, want_last
                ));
                return Err(GpuError::Timeout { waited_us: WAIT_US });
            }
        };
        let g = launch_cost::analyze_gap_probe(&b, n, GAP_FIRST)?;
        for line in g.lines() {
            lines.push(format!("{}: {}", p, line));
            journal.push_text("proba golului", "proba golului (urmare)", &line);
        }
        for (s, rows) in g.series.iter().zip(GAP_ROWS.iter()) {
            for (what, v) in rows.iter().zip([s.median_ns, s.min_ns, s.max_ns]) {
                journal.push(gpu_core::diag::Event::Value { what, value: u32::try_from(v).unwrap_or(u32::MAX) });
            }
        }
        Ok(g.extra_ns())
    })();
    match r {
        Ok((g2, g3)) => {
            lines.push(format!(
                "{}: pas proba golului: ok ({} serii x {} lansari add64 intr-o trimitere; G2 - G1 = {} ns, G3 - G1 = {} ns pe lansare, ceasul placii)",
                p,
                launch_cost::GAP_SERIES.len(),
                n,
                g2,
                g3
            ));
            Ok(())
        }
        Err(e) => {
            lines.push(format!("{}: pas proba golului: ESEC: {} (oprit la prima eroare)", p, e));
            Err(e)
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// SIMULARE (test builds): the GPU behind the doorbell = Cyber-GPU's command processor on the VRAM model.
// ---------------------------------------------------------------------------------------------------------------

/// The simulated GPU: on the doorbell it checks the offset, the token and that the TLB was invalidated after the last
/// table write, fetches the ring, the pushbuffer and the buffers through the page tables, runs the channel and writes
/// back what it changed. `sim_launch_ns` = 4000 (the numbers of the cost step are the model's, only the method counts).
/// P6-94 (C-139): `gpu lant --sim --date-vechi` — the model's command processor serves stale data until an
/// invalidation (`CommandProcessor::model_stale_reads`, Cyber-GPU's hypothesis for os-305), 128-byte lines.
#[cfg(feature = "test-gpu-sim")]
pub static SIM_STALE_READS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "test-gpu-sim")]
pub(super) struct SimGpu {
    cp: gpu_sim::cmdproc::CommandProcessor,
    pub token: u32,
    pub rung: u32,
    pub launches: usize,
    pub invalidates_seen: usize,
    /// P6-62: the model of host RAM (the OS's DMA pages, indexed by bus address), as in Cyber-GPU's tests.
    sys: gpu_sim::vram::SimVram,
}

#[cfg(feature = "test-gpu-sim")]
impl SimGpu {
    pub(super) fn new(token: u32) -> Self {
        use gpu_sim::cmdproc as c;
        let mut cp = c::CommandProcessor::new();
        cp.register_program(ADD64, c::add64_on_cpu);
        // P6-62 (C-83): the programs of I11/I12 (Cyber-GPU's NAK builds) and their CPU stand-ins.
        cp.register_program(nvidia_ga104::transfer::COPY_B128, c::copy_b128_on_cpu);
        cp.register_program_with_needs(nvidia_ga104::q8_matvec::Q8_MATVEC, c::q8_matvec_on_cpu, c::Q8_MATVEC_NEEDS);
        {
            use nvidia_ga104::kronos_layer as kl;
            cp.register_program(kl::VADD, c::vadd_on_cpu);
            cp.register_program_with_needs(kl::LAYERNORM, c::layernorm_on_cpu, c::LAYERNORM_NEEDS);
            cp.register_program_with_needs(kl::ATTENTION, c::attention_on_cpu, c::ATTENTION_NEEDS);
            cp.register_program(kl::GELU, c::gelu_on_cpu);
            // I14: the embedding (token row + position row).
            cp.register_program(kl::EMBED, c::embed_on_cpu);
            // P6-110 (C-155 point 1): P3's glued program.
            cp.register_program_with_needs(nvidia_ga104::q8_fused::Q8_FUSED, c::q8_fused_on_cpu, c::Q8_FUSED_NEEDS);
            // P6-114 (C-155 point 2): the new LayerNorm (256 threads, shfl + barrier).
            cp.register_program_with_needs(nvidia_ga104::layernorm256::LAYERNORM256, c::layernorm256_on_cpu, c::LAYERNORM256_NEEDS);
            // P6-124 (C-155 point 4): the products on quarters (`q8_fused32`, `q8_matvec32`; 32 threads, 128 B shared).
            cp.register_program_with_needs(nvidia_ga104::q8_fused32::Q8_FUSED32, c::q8_fused32_on_cpu, c::Q8_FUSED32_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_matvec32::Q8_MATVEC32, c::q8_matvec32_on_cpu, c::Q8_MATVEC32_NEEDS);
            // P6-117 (C-161 point 2): P8's tensor-core program (`mma16_f16`).
            cp.register_program_with_needs(nvidia_ga104::mma16::MMA16_F16, c::mma16_f16_on_cpu, c::MMA16_F16_NEEDS);
            // P6-200 (pista B1): the int8 probe (`mma16_s8`).
            cp.register_program_with_needs(nvidia_ga104::mma16::MMA16_S8, c::mma16_s8_on_cpu, c::MMA16_S8_NEEDS);
            // P6-284 (C-169 I2): the int8 matmul on 128 x 128 tiles (`mm_s8`).
            cp.register_program_with_needs(nvidia_ga104::mm_s8::MM_S8, c::mm_s8_on_cpu, c::MM_S8_NEEDS);
            // P6-286 (C-169 I3, cyber-gpu `a66d508`): the int8 matmul on the v9 skeleton (both operands K-major, flags TB only).
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::MM_S8_V9N_NT, c::mm_s8_v9n_nt_on_cpu, c::MM_S8_V9N_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::MM_S8_V9_NT, c::mm_s8_v9_nt_on_cpu, c::MM_S8_V9_NEEDS);
            // P6-297 (C-169 S2, cyber-gpu `997b1cc`): the pieces of an 8-bit Linear (`q8_linear`) and the fused ending.
            cp.register_program_with_needs(nvidia_ga104::q8_step::ROWS.code, c::q8_rows_on_cpu, c::Q8_ROWS_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_step::COLMAX.code, c::q8_colmax_on_cpu, c::Needs::default());
            cp.register_program_with_needs(nvidia_ga104::q8_step::COLS_T.code, c::q8_cols_t_on_cpu, c::Q8_COLS_T_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_step::RESCALE.code, c::q8_rescale_on_cpu, c::Needs::default());
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::MM_S8_V9N_NT_RS, c::mm_s8_v9n_nt_rs_on_cpu, c::MM_S8_V9N_RS_NEEDS);
            // P6-301 (C-169 S4d / S2b, cyber-gpu `7a61c9e`): the rest of the 8-bit step (`--pas-q8`): `ln_fwd_q8`, the three
            // fused tails of `mm_s8_v9n_nt_rs`, and `q8_cols_t_v2` (`--pas-q8-v2`, the same model as `q8_cols_t`).
            cp.register_program_with_needs(nvidia_ga104::ln_fwd::LN_FWD_Q8, c::ln_fwd_q8_on_cpu, c::LN_FWD_Q8_NEEDS);
            // P6-663 (C-216 E, `--adunare-fara-acc`): the same program with the model that also takes `res = C` (a dW added
            // into `g`, Cyber-GPU T506a / T510a); without the option the strict model, as before.
            if crate::drivers::gpu_tur::TRAIN_513_NO_ACC.load(core::sync::atomic::Ordering::SeqCst) {
                cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::Tail::Res.program().code, c::mm_s8_v9n_nt_rs_res_acc_on_cpu, c::MM_S8_V9N_TAIL_NEEDS);
            } else {
                cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::Tail::Res.program().code, c::mm_s8_v9n_nt_rs_res_on_cpu, c::MM_S8_V9N_TAIL_NEEDS);
            }
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::Tail::GeluFwd.program().code, c::mm_s8_v9n_nt_rs_geluf_on_cpu, c::MM_S8_V9N_TAIL_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::Tail::GeluBack.program().code, c::mm_s8_v9n_nt_rs_gelu_on_cpu, c::MM_S8_V9N_TAIL_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_step::COLS_T_V2.code, c::q8_cols_t_on_cpu, c::Q8_COLS_T_V2_NEEDS);
            // P6-317 (C-169 S2c, cyber-gpu `cc7cbd5`): `q8_cols_t_v3` (`--pas-q8-v3`), the column maximum in its own order.
            cp.register_program_with_needs(nvidia_ga104::q8_step::COLS_T_V3.code, c::q8_cols_t_v3_on_cpu, c::Q8_COLS_T_V3_NEEDS);
            // P6-320 (C-169 S5-B, cyber-gpu `c65a349`): `q8_rows_cm` (`--pas-q8-rcm`), `q8_rows` + `q8_colmax` in one pass.
            cp.register_program_with_needs(nvidia_ga104::q8_step::ROWS_CM.code, c::q8_rows_cm_on_cpu, c::Q8_ROWS_CM_NEEDS);
            // P6-327 (C-169 S7, cyber-gpu `34e9463`): the `_pf` twins of the four 8-bit products (`--pas-q8-pf`): the same
            // arithmetic, only the ending's reads issued earlier, so the same CPU models and needs (as Cyber-GPU's T365a).
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_PF.code, c::mm_s8_v9n_nt_rs_on_cpu, c::MM_S8_V9N_RS_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_RES_PF.code, c::mm_s8_v9n_nt_rs_res_on_cpu, c::MM_S8_V9N_TAIL_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_GELUF_PF.code, c::mm_s8_v9n_nt_rs_geluf_on_cpu, c::MM_S8_V9N_TAIL_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_GELU_PF.code, c::mm_s8_v9n_nt_rs_gelu_on_cpu, c::MM_S8_V9N_TAIL_NEEDS);
            // P6-329 (C-173 1b, cyber-gpu `c8a8915`): the three programs of `--pas-q8-wq` (all the weight copies in 3
            // launches over one table), with the CPU models and needs the note names.
            cp.register_program_with_needs(nvidia_ga104::q8_step::WMAX.code, c::q8_wmax_on_cpu, c::Q8_WMAX_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_step::WSCALE.code, c::q8_wscale_on_cpu, c::Needs::default());
            cp.register_program_with_needs(nvidia_ga104::q8_step::WQ.code, c::q8_wq_on_cpu, c::Q8_WQ_NEEDS);
            // P6-335 (C-173 1a step 2, cyber-gpu `c1aac27`): `colsum_tab` (`--pas-q8-cst`), as in Cyber-GPU's sim_c173_colsum_tab.
            cp.register_program(nvidia_ga104::colsum_tab::COLSUM_TAB.code, c::colsum_tab_on_cpu);
            // P6-663 (C-216 E): `colsum_tab_add` (`--adunare-fara-acc`), as in Cyber-GPU's sim_c210_v5_colsum_tab_add.
            cp.register_program(nvidia_ga104::colsum_tab::COLSUM_TAB_ADD.code, c::colsum_tab_add_on_cpu);
            // P6-337 (C-169 §65 / §67, cyber-gpu `1421e46` / `0ff732d`): `q8_wmax_cs` / `q8_wscale_h` (`--pas-q8-csw`) and
            // `ln_back_res_cs` (`--pas-q8-lns`), as in Cyber-GPU's sim_c169_s65_wmax_cs / sim_c169_s67_ln_cs.
            cp.register_program_with_needs(nvidia_ga104::q8_step::WMAX_CS.code, c::q8_wmax_cs_on_cpu, c::Q8_WMAX_CS_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_step::WSCALE_H.code, c::q8_wscale_h_on_cpu, c::Needs::default());
            cp.register_program_with_needs(nvidia_ga104::ln_back_res_cs::LN_BACK_RES_CS, c::ln_back_res_cs_on_cpu, c::LN_BACK_RES_CS_NEEDS);
            // P6-336 (C-169 §63, cyber-gpu `42ea226`): the split probe's measuring program `mm_s8_v9n_nt_rs_ns` (`--mm-s8-desparte`).
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_NS.code, c::mm_s8_v9n_nt_rs_ns_on_cpu, c::MM_S8_V9N_RS_NS_NEEDS);
            // P6-340 (C-169 §70, cyber-gpu `f6c6318`): the persistent `mm_s8_v9n_nt_rs_pp` (`--mm-s8-d3`, `--pas-q8-pp`).
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_PP.code, c::mm_s8_v9n_nt_rs_pp_on_cpu, c::MM_S8_V9N_RS_PP_NEEDS);
            // P6-342 (C-169 §72, cyber-gpu `74edfa0`): `q8_wscale_u` (same model as `q8_wscale`) and `q8_wmax_sc`
            // (`--pas-q8-wsu` / `--pas-q8-wsf`).
            cp.register_program_with_needs(nvidia_ga104::q8_step::WSCALE_U.code, c::q8_wscale_on_cpu, c::Needs::default());
            cp.register_program_with_needs(nvidia_ga104::q8_step::WMAX_SC.code, c::q8_wmax_sc_on_cpu, c::Q8_WMAX_SC_NEEDS);
            // P6-343 (C-169 §75, cyber-gpu `d1c50c6`): `ln_fwd_q8_w` and `q8_rows_w`, one warp per row (`--pas-q8-rw`).
            cp.register_program_with_needs(nvidia_ga104::ln_fwd::LN_FWD_Q8_W, c::ln_fwd_q8_w_on_cpu, c::ROWS_W_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_step::ROWS_W.code, c::q8_rows_w_on_cpu, c::ROWS_W_NEEDS);
            // P6-345 (C-169 §77, cyber-gpu `a0abc4a`): the producers' `_pm` twins and `q8_wscale_g` (`--pas-q8-pmax`).
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_GELU_PM.code, c::mm_s8_v9n_nt_rs_gelu_pm_on_cpu, c::MM_S8_V9N_RS_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_s8_v9::V9N_NT_RS_GELUF_PM.code, c::mm_s8_v9n_nt_rs_geluf_pm_on_cpu, c::MM_S8_V9N_RS_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::q8_step::WSCALE_G.code, c::q8_wscale_g_on_cpu, c::Needs::default());
            // P6-346 (C-169 §81 / §83, cyber-gpu `ae0ea92`): the attention producers' `_pm` twins (`--pas-q8-pmax2`).
            cp.register_program_with_needs(nvidia_ga104::attn_fwd_tc::ATTN_FWD_TC_PM, c::attn_fwd_tc_pm_on_cpu, c::ATTN_FWD_TC_PM_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile_tc16_v4::ATTN_BACK_TILE_TC16_V4_PM, c::attn_back_tile_tc16_v4_pm_on_cpu, c::ATTN_BACK_TILE_TC16_V4_PM_NEEDS);
            // P6-622 (C-210 R-8, cyber-gpu `b6f38fa`): the three folded attention programs (`--p-impaturit`).
            cp.register_program_with_needs(nvidia_ga104::attn_fold::ATTN_FWD_TC_FOLD, c::attn_fwd_tc_fold_on_cpu, c::ATTN_FWD_TC_FOLD_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_fold::ATTN_BACK_TILE0_TC_V5_FOLD, c::attn_back_tile0_tc_v5_fold_on_cpu, c::ATTN_BACK_TILE0_TC_V5_FOLD_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_fold::ATTN_BACK_TILE_TC16_V4_FOLD, c::attn_back_tile_tc16_v4_fold_on_cpu, c::ATTN_BACK_TILE_TC16_V4_FOLD_NEEDS);
            // P6-290 (C-168 v10 F2, cyber-gpu `2a20086`): `mm_tc_v10n_nt` / `mm_tc_v10_nt` (A and B read as f16 copies, flags TB only).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v10::MM_TC_V10N_NT, c::mm_tc_v10n_nt_on_cpu, c::MM_TC_V10N_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v10::MM_TC_V10_NT, c::mm_tc_v10_nt_on_cpu, c::MM_TC_V10_NEEDS);
            // P6-294 (C-168 v10 F4a, cyber-gpu `34ef008`): dX / dW with the operands read as f16 copies.
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v10::MM_TC_V10_NN, c::mm_tc_v10_nn_on_cpu, c::MM_TC_V10_DXDW_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v10::MM_TC_V10N_NN, c::mm_tc_v10n_nn_on_cpu, c::MM_TC_V10N_DXDW_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v10::MM_TC_V10_TN, c::mm_tc_v10_tn_on_cpu, c::MM_TC_V10_DXDW_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v10::MM_TC_V10N_TN, c::mm_tc_v10n_tn_on_cpu, c::MM_TC_V10N_DXDW_NEEDS);
            // P6-293 (C-168 v10 F3b, cyber-gpu `43a11d3`): the producers of the f16 copies in the step (`--pas-v10`).
            cp.register_program_with_needs(nvidia_ga104::ln_fwd::LN_FWD_H16, c::ln_fwd_h16_on_cpu, c::LN_FWD_H16_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::f16_copy::F16_COPY, c::f16_copy_on_cpu, c::F16_COPY_NEEDS);
            // P6-309 (C-168 v10 F3d / F4d, cyber-gpu `52f81ea`): `opt_step_h16` (`--pas-v10-opt`) and `xent_h16`
            // (`--pas-v10-cap-x16`), registered as in Cyber-GPU's own tests (sim_c168_v10_f3c / sim_c168_v10_f4d).
            cp.register_program(nvidia_ga104::opt_step_h16::OPT_STEP_H16, c::opt_step_h16_on_cpu);
            // P6-318 (C-168 v10 F3e, cyber-gpu `4f764a4`): `opt_step_h16_v2` (`--pas-v10-opt2`), as in sim_c168_v10_f3e.
            cp.register_program(nvidia_ga104::opt_step_h16_v2::OPT_STEP_H16_V2, c::opt_step_h16_v2_on_cpu);
            cp.register_program_with_needs(nvidia_ga104::xent_h16::XENT_H16, c::xent_h16_on_cpu, c::XENT_NEEDS);
            // P6-310 (C-168 v10 F4e, cyber-gpu `91ae844`): `xent_o16` (`--pas-v10-cap-o16`), as in sim_c168_v10_f4e.
            cp.register_program_with_needs(nvidia_ga104::xent_o16::XENT_O16, c::xent_o16_on_cpu, c::XENT_NEEDS);
            // P6-315 (C-168 v10 F4f, cyber-gpu `d53c018`): `xent_r` (`--pas-v10-cap-r`), as in sim_c168_v10_f4f.
            cp.register_program_with_needs(nvidia_ga104::xent_r::XENT_R, c::xent_r_on_cpu, c::XENT_NEEDS);
            // P6-323 (C-168 v10 F4h, cyber-gpu `7f03562`): `xent_r3` (`--pas-v10-cap-r3`), as in sim_c168_v10_f4h.
            cp.register_program_with_needs(nvidia_ga104::xent_r3::XENT_R3, c::xent_r3_on_cpu, c::XENT_R3_NEEDS);
            // P6-218 (cyber-gpu `adc783c`): the grid-barrier probe's model.
            cp.register_program_with_needs(nvidia_ga104::grid_barrier::PROGRAM, c::grid_barrier_on_cpu, c::GRID_BARRIER_NEEDS);
            // P6-240 (cyber-gpu `ce8324a`): `token32`, the whole token in one launch (the list walked through the same models).
            cp.register_program_with_needs(nvidia_ga104::kronos_token::TOKEN32, c::token32_on_cpu, c::TOKEN32_NEEDS);
            // P6-243 (cyber-gpu `16a0cf5`): `token32_v2`, the same model (only its loads go through L1 on the board).
            cp.register_program_with_needs(nvidia_ga104::kronos_token::TOKEN32_V2, c::token32_on_cpu, c::TOKEN32_NEEDS);
            // P6-255 (cyber-gpu `e117394`): `token32_v2c`, the same model plus an invented clock area (SIMULARE).
            cp.register_program_with_needs(nvidia_ga104::token_clock::TOKEN32_V2C, c::token32c_on_cpu, c::TOKEN32_NEEDS);
            // P6-257 (cyber-gpu `b93e876`): `token32_v3`, the model with the layernorms folded (operations 13 / 14).
            cp.register_program_with_needs(nvidia_ga104::token_ln::TOKEN32_V3, c::token32v3_on_cpu, c::TOKEN32_NEEDS);
            // P6-123 (C-155 point 3): the argmax on the board (256 threads, shfl + barrier, 16 bytes written).
            cp.register_program_with_needs(nvidia_ga104::argmax::ARGMAX, c::argmax_on_cpu, c::ARGMAX_NEEDS);
            // P6-145 (C-157 point 7): the embedding that reads its token from the argmax slot before it (`embed_dev`).
            cp.register_program(nvidia_ga104::kronos_batch::EMBED_DEV, c::embed_dev_on_cpu);
            // P6-134 (C-161 point 4): the first backward program of the training (`colsum`, column sums).
            cp.register_program(nvidia_ga104::colsum::COLSUM, c::colsum_on_cpu);
            // P6-137 (C-161 point 4): the training matmul on the tensor cores (`mm_tc`, 24 KiB shared, one barrier).
            cp.register_program_with_needs(nvidia_ga104::mm_tc::MM_TC, c::mm_tc_on_cpu, c::MM_TC_NEEDS);
            // P6-197 (C-165, cyber-gpu `49efcbb`): the same job on 128×128 tiles (blocks of 256, 128 registers).
            cp.register_program_with_needs(nvidia_ga104::mm_tc128::MM_TC128, c::mm_tc128_on_cpu, c::MM_TC128_NEEDS);
            // P6-207 (C-157 p.2, cyber-gpu `835c6c9`): `mm_tc` with the reads in advance (248 registers, the same launch).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_pf::MM_TC_PF, c::mm_tc_pf_on_cpu, c::MM_TC_PF_NEEDS);
            // P6-210 (C-157 p.2, cyber-gpu `273a42b`): `mm_tc_v4`, 128-bit reads (refuses misaligned products).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v4::MM_TC_V4, c::mm_tc_v4_on_cpu, c::MM_TC_V4_NEEDS);
            // P6-242 (C-157 p.2, cyber-gpu `2b24cc7`): `mm_tc_v5`, `mm_tc_v4` with a 12 KiB block (refuses misaligned products).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v5::MM_TC_V5, c::mm_tc_v5_on_cpu, c::MM_TC_V5_NEEDS);
            // P6-246 (C-157 p.2, cyber-gpu `7f4eca5`): `mm_tc_v6`, `mm_tc_v5` with paired f16 writes (refuses misaligned products).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v6::MM_TC_V6, c::mm_tc_v6_on_cpu, c::MM_TC_V6_NEEDS);
            // P6-248 (C-157 p.2, cyber-gpu `8b6c068`): `mm_tc_v7`, `mm_tc_v6` with padded shared rows (refuses misaligned products).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v7::MM_TC_V7, c::mm_tc_v7_on_cpu, c::MM_TC_V7_NEEDS);
            // P6-258 (C-168 p.3, cyber-gpu `72ac8eb`): `mm_tc_v8` (128×128, 256 threads) and `mm_tc_v8n` (128×64, 128 threads).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v8::MM_TC_V8, c::mm_tc_v8_on_cpu, c::MM_TC_V8_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v8::MM_TC_V8N, c::mm_tc_v8n_on_cpu, c::MM_TC_V8N_NEEDS);
            // P6-263 (C-168 p.3 follow-up, cyber-gpu `35cdbd3`, note P3d): `mm_tc_v8r` (v8, fewer register copies, 120 registers).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_v8r::MM_TC_V8R, c::mm_tc_v8r_on_cpu, c::MM_TC_V8R_NEEDS);
            // P6-274 (C-168 p.3, cyber-gpu `5439742`, note P3h): the six `mm_tc_v9` programs (one per shape and block width).
            {
                use nvidia_ga104::mm_tc_v9 as v9;
                cp.register_program_with_needs(v9::MM_TC_V9_NN, c::mm_tc_v9_nn_on_cpu, c::MM_TC_V9_NEEDS);
                cp.register_program_with_needs(v9::MM_TC_V9_NT, c::mm_tc_v9_nt_on_cpu, c::MM_TC_V9_NEEDS);
                cp.register_program_with_needs(v9::MM_TC_V9_TN, c::mm_tc_v9_tn_on_cpu, c::MM_TC_V9_NEEDS);
                cp.register_program_with_needs(v9::MM_TC_V9N_NN, c::mm_tc_v9n_nn_on_cpu, c::MM_TC_V9N_NEEDS);
                cp.register_program_with_needs(v9::MM_TC_V9N_NT, c::mm_tc_v9n_nt_on_cpu, c::MM_TC_V9N_NEEDS);
                cp.register_program_with_needs(v9::MM_TC_V9N_TN, c::mm_tc_v9n_tn_on_cpu, c::MM_TC_V9N_NEEDS);
            }
            // P6-268 (C-168 p.5 P5b, cyber-gpu `ea9bfd9`): the GELU' variants of v7 / v8 / v8n (their K loop, `mm_tc_gelu`'s store; aligned only).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_gelu::MM_TC_V7_GELU, c::mm_tc_v7_gelu_on_cpu, c::MM_TC_V7_GELU_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_gelu::MM_TC_V8_GELU, c::mm_tc_v8_gelu_on_cpu, c::MM_TC_V8_GELU_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_gelu::MM_TC_V8N_GELU, c::mm_tc_v8n_gelu_on_cpu, c::MM_TC_V8N_GELU_NEEDS);
            // P6-271 (C-168 p.5 P5c, cyber-gpu `835e36b`): the `geluf` variants of v7 / v8 / v8n (C = u and act = GELU(u); aligned only).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_gelu_fwd::MM_TC_V7_GELUF, c::mm_tc_v7_geluf_on_cpu, c::MM_TC_V7_GELUF_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_gelu_fwd::MM_TC_V8_GELUF, c::mm_tc_v8_geluf_on_cpu, c::MM_TC_V8_GELUF_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_gelu_fwd::MM_TC_V8N_GELUF, c::mm_tc_v8n_geluf_on_cpu, c::MM_TC_V8N_GELUF_NEEDS);
            // P6-272 (C-168 p.5 P5d, cyber-gpu `85e2fc7`): the `_res` variants of v7 / v8 / v8n / v8r (C = (v + bias) + res; aligned only).
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_res::MM_TC_V7_RES, c::mm_tc_v7_res_on_cpu, c::MM_TC_V7_RES_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_res::MM_TC_V8_RES, c::mm_tc_v8_res_on_cpu, c::MM_TC_V8_RES_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_res::MM_TC_V8N_RES, c::mm_tc_v8n_res_on_cpu, c::MM_TC_V8N_RES_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_res::MM_TC_V8R_RES, c::mm_tc_v8r_res_on_cpu, c::MM_TC_V8R_RES_NEEDS);
            // P6-273 (C-168 p.5 P5e, cyber-gpu `8216512`): the `_pf` programs compute what the program they replace
            // computes (note: same arithmetic, reads issued ahead), so the simulator uses the same CPU model for them.
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_pf::MM_TC_V7_GELU_PF, c::mm_tc_v7_gelu_on_cpu, c::MM_TC_V7_GELU_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_pf::MM_TC_V8_GELU_PF, c::mm_tc_v8_gelu_on_cpu, c::MM_TC_V8_GELU_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_pf::MM_TC_V8N_GELU_PF, c::mm_tc_v8n_gelu_on_cpu, c::MM_TC_V8N_GELU_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_pf::MM_TC_V7_RES_PF, c::mm_tc_v7_res_on_cpu, c::MM_TC_V7_RES_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_pf::MM_TC_V8_RES_PF, c::mm_tc_v8_res_on_cpu, c::MM_TC_V8_RES_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_pf::MM_TC_V8N_RES_PF, c::mm_tc_v8n_res_on_cpu, c::MM_TC_V8N_RES_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::mm_tc_fast_pf::MM_TC_V8R_RES_PF, c::mm_tc_v8r_res_on_cpu, c::MM_TC_V8R_RES_NEEDS);
            // P6-212 (C-157 p.2, cyber-gpu `abb4f73`): `mm_tc128_v4`, `mm_tc128` with 128-bit reads (refuses misaligned).
            cp.register_program_with_needs(nvidia_ga104::mm_tc128_v4::MM_TC128_V4, c::mm_tc128_v4_on_cpu, c::MM_TC128_V4_NEEDS);
            // P6-141 (C-161 point 4): the three tiled training attention programs (blocks of 256, 32–37 KiB shared).
            cp.register_program(nvidia_ga104::attn_fwd_tile::ATTN_FWD_TILE, c::attn_fwd_tile_on_cpu);
            cp.register_program(nvidia_ga104::attn_back_tile0::ATTN_BACK_TILE0, c::attn_back_tile0_on_cpu);
            cp.register_program(nvidia_ga104::attn_back_tile::ATTN_BACK_TILE, c::attn_back_tile_on_cpu);
            // P6-149 (cyber-gpu note C-157_P2m): the second generation, the same operations in the same order — the same
            // CPU models as the first.
            cp.register_program(nvidia_ga104::attn_fwd_tile2::ATTN_FWD_TILE2, c::attn_fwd_tile_on_cpu);
            cp.register_program(nvidia_ga104::attn_back_tile0_2::ATTN_BACK_TILE0_2, c::attn_back_tile0_on_cpu);
            cp.register_program(nvidia_ga104::attn_back_tile_2::ATTN_BACK_TILE_2, c::attn_back_tile_on_cpu);
            // P6-160 (cyber-gpu note C-157_P2n): the third generation likewise (the same operations, branch-free loads).
            cp.register_program(nvidia_ga104::attn_fwd_tile3::ATTN_FWD_TILE3, c::attn_fwd_tile_on_cpu);
            cp.register_program(nvidia_ga104::attn_back_tile0_3::ATTN_BACK_TILE0_3, c::attn_back_tile0_on_cpu);
            cp.register_program(nvidia_ga104::attn_back_tile_3::ATTN_BACK_TILE_3, c::attn_back_tile_on_cpu);
            // P6-168 (cyber-gpu note C-157_P2q): the fourth generation's only new program (the same operations, the
            // whole diagonal on the unguarded loop); its fwd / back0 are the third's binaries, registered above.
            cp.register_program(nvidia_ga104::attn_back_tile_4::ATTN_BACK_TILE_4, c::attn_back_tile_on_cpu);
            // P6-227 (cyber-gpu note C-157_P2zm): dQ, dK, dV on the tensor cores (arguments at 0x700 of a 0x800 cbuf);
            // both stand-ins are `gpu_compute::attn_tc::model` (a hypothesis until the board runs them).
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile_tc::ATTN_BACK_TILE_TC, c::attn_back_tile_tc_on_cpu, c::ATTN_BACK_TILE_TC_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile_tc16::ATTN_BACK_TILE_TC16, c::attn_back_tile_tc16_on_cpu, c::ATTN_BACK_TILE_TC16_NEEDS);
            // P6-233 (cyber-gpu note C-157_P2zq): tc16 with 128-bit loads (the stand-ins refuse unaligned launches).
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile_tc16_v4::ATTN_BACK_TILE_TC16_V4, c::attn_back_tile_tc16_v4_on_cpu, c::ATTN_BACK_TILE_TC16_V4_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile_tc16_v4pf::ATTN_BACK_TILE_TC16_V4PF, c::attn_back_tile_tc16_v4pf_on_cpu, c::ATTN_BACK_TILE_TC16_V4PF_NEEDS);
            // P6-234 (cyber-gpu note C-157_P2zs): dS with dP on the tensor cores (the stand-in is `attn_tc::back0_model`).
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile0_tc::ATTN_BACK_TILE0_TC, c::attn_back_tile0_tc_on_cpu, c::ATTN_BACK_TILE0_TC_NEEDS);
            // P6-235 (cyber-gpu note C-157_P2zt): the same dS with 128-bit loads / stores (refuses unaligned launches).
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile0_tc_v4::ATTN_BACK_TILE0_TC_V4, c::attn_back_tile0_tc_v4_on_cpu, c::ATTN_BACK_TILE0_TC_V4_NEEDS);
            // P6-331 (C-173 A1, cyber-gpu `c2755d5`): v4 without the zeros right of the diagonal tile (`--pas-atentie-v5`).
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile0_tc_v5::ATTN_BACK_TILE0_TC_V5, c::attn_back_tile0_tc_v5_on_cpu, c::ATTN_BACK_TILE0_TC_V5_NEEDS);
            // P6-333 (C-173 A2, cyber-gpu `61ffcc8`): v5 without dP in memory (`--pas-atentie-v6`).
            cp.register_program_with_needs(nvidia_ga104::attn_back_tile0_tc_v6::ATTN_BACK_TILE0_TC_V6, c::attn_back_tile0_tc_v6_on_cpu, c::ATTN_BACK_TILE0_TC_V6_NEEDS);
            // P6-262 (cyber-gpu note C-168_P4a): the attention forward on the tensor cores (the stand-in is
            // `gpu_compute::attn_fwd_tc::fwd_tile`, a hypothesis until the board runs it).
            cp.register_program_with_needs(nvidia_ga104::attn_fwd_tc::ATTN_FWD_TC, c::attn_fwd_tc_on_cpu, c::ATTN_FWD_TC_NEEDS);
            // P6-398 (C-173 F1, cyber-gpu `cc77361`): S kept from pass 1 — the same bits as `attn_fwd_tc` / `_pm`, so the
            // same stand-ins (as cyber-gpu's T437 binds it), `--pas-atentie-f1`.
            cp.register_program_with_needs(nvidia_ga104::attn_fwd_tc_f1::ATTN_FWD_TC_F1, c::attn_fwd_tc_on_cpu, c::ATTN_FWD_TC_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_fwd_tc_f1::ATTN_FWD_TC_F1_PM, c::attn_fwd_tc_pm_on_cpu, c::ATTN_FWD_TC_PM_NEEDS);
            // P6-398 (C-173 D1, cyber-gpu `ff742c6`): dS in f16 half-rows and the dQKV pair reading them (`--pas-atentie-h16`).
            cp.register_program_with_needs(nvidia_ga104::attn_back_h16::ATTN_BACK_TILE0_TC_H16, c::attn_back_tile0_tc_h16_on_cpu, c::ATTN_BACK_TILE0_TC_H16_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_back_h16::ATTN_BACK_TILE_TC16_H16, c::attn_back_tile_tc16_h16_on_cpu, c::ATTN_BACK_TILE_TC16_H16_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_back_h16::ATTN_BACK_TILE_TC16_H16_PM, c::attn_back_tile_tc16_h16_pm_on_cpu, c::ATTN_BACK_TILE_TC16_H16_PM_NEEDS);
            // P6-405 (C-173 F-e, cyber-gpu `7501050`): FlashAttention F7's four programs (`--pas-atentie-fa`); the stand-ins are
            // `gpu_compute::attn_flash` (bit for bit in cyber-gpu T442 / T445–T447), a hypothesis until the board runs them.
            cp.register_program_with_needs(nvidia_ga104::attn_fwd_fa::ATTN_FWD_FA, c::attn_fwd_fa_on_cpu, c::ATTN_FWD_FA_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_dsum::ATTN_DSUM, c::attn_dsum_on_cpu, c::ATTN_DSUM_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_back_kv_fa::ATTN_BACK_KV_FA, c::attn_back_kv_fa_on_cpu, c::ATTN_BACK_KV_FA_NEEDS);
            cp.register_program_with_needs(nvidia_ga104::attn_back_h16::ATTN_BACK_TILE_TC16_H16_DQ, c::attn_back_tile_tc16_h16_dq_on_cpu, c::ATTN_BACK_TILE_TC16_H16_DQ_NEEDS);
            // P6-188 (cyber-gpu note C-157_P2x step 2): the tiled training matmul (`mm_train_tile`, the same cbuf as
            // `mm_train`, 8 KiB shared, one barrier).
            cp.register_program_with_needs(nvidia_ga104::mm_train_tile::MM_TRAIN_TILE, c::mm_train_tile_on_cpu, c::MM_TRAIN_TILE_NEEDS);
            // P6-189 (cyber-gpu note C-157_P2y): the row-split column sum (`colsum_part`, no needs).
            cp.register_program(nvidia_ga104::colsum_part::COLSUM_PART, c::colsum_part_on_cpu);
            // P6-193 (cyber-gpu note C-165_mm-tile-gelu): the tiled glued "proj-dX+gelu" product (`mm_train_tile_gelu`,
            // the same cbuf as `mm_train_gelu`, 8 KiB shared, one barrier).
            cp.register_program_with_needs(nvidia_ga104::mm_train_tile_gelu::MM_TRAIN_TILE_GELU, c::mm_train_tile_gelu_on_cpu, c::MM_TRAIN_TILE_GELU_NEEDS);
            // P6-190 (cyber-gpu note C-165_cursa-mm): the race's 4 new variants of `mm_train_tile` (index 0 is
            // `mm_train_tile` itself, registered above), each with its own tiles' CPU model.
            {
                use nvidia_ga104::mm_train_variants as mv;
                cp.register_program_with_needs(mv::MM_TV_128X64, c::mm_tv_128x64_on_cpu, c::MM_TV_128X64.needs());
                cp.register_program_with_needs(mv::MM_TV_64X128, c::mm_tv_64x128_on_cpu, c::MM_TV_64X128.needs());
                cp.register_program_with_needs(mv::MM_TV_128X128, c::mm_tv_128x128_on_cpu, c::MM_TV_128X128.needs());
                cp.register_program_with_needs(mv::MM_TV_64X64K8, c::mm_tv_64x64k8_on_cpu, c::MM_TV_64X64K8.needs());
            }
            // P6-136 (C-161 point 4): the 11 new programs of the small golden step (`train_step`; `colsum` and `vadd`
            // are registered above).
            {
                use nvidia_ga104::train_step::Prog as T;
                for prog in nvidia_ga104::train_step::PROGRAMS {
                    let code = prog.code();
                    let _ = match prog {
                        T::MmTrain => cp.register_program_with_needs(code, c::mm_train_on_cpu, c::MM_TRAIN_NEEDS),
                        T::Xent => cp.register_program_with_needs(code, c::xent_on_cpu, c::XENT_NEEDS),
                        T::LnFwd => cp.register_program_with_needs(code, c::ln_fwd_on_cpu, c::LN_FWD_NEEDS),
                        T::LnBack => cp.register_program_with_needs(code, c::ln_back_on_cpu, c::LN_BACK_NEEDS),
                        T::GeluTr => cp.register_program(code, c::gelu_tr_on_cpu),
                        T::AttnFwd => cp.register_program(code, c::attn_fwd_on_cpu),
                        T::AttnBack => cp.register_program(code, c::attn_back_on_cpu),
                        T::EmbFwd => cp.register_program(code, c::emb_fwd_on_cpu),
                        T::EmbBack => cp.register_program(code, c::emb_back_on_cpu),
                        T::Gnorm => cp.register_program_with_needs(code, c::gnorm_on_cpu, c::GNORM_NEEDS),
                        T::OptStep => cp.register_program(code, c::opt_step_on_cpu),
                        T::Colsum | T::Vadd => 0,
                        // P6-152 (cyber-gpu note C-160_P7_attn_p-in-pas): `attn_p` rebuilds only P (no P·V) for
                        // `Plan::new_p_only`; it is not in `PROGRAMS`, so it is registered below.
                        T::AttnP => 0,
                        #[allow(unreachable_patterns)]
                        _ => 0,
                    };
                }
                // P6-519 step 2 (cyber-gpu `e475dbb`): the patch phase's four programs, as in Cyber-GPU's T485f.
                let _ = cp.register_program(T::EmbFwdK.code(), c::emb_fwd_k_on_cpu);
                let _ = cp.register_program(T::EmbBackK.code(), c::emb_back_k_on_cpu);
                let _ = cp.register_program_with_needs(T::XentK.code(), c::xent_k_on_cpu, c::XENT_NEEDS);
                let _ = cp.register_program_with_needs(nvidia_ga104::xent_ko16::XENT_KO16, c::xent_ko16_on_cpu, c::XENT_NEEDS);
                let _ = cp.register_program(T::AttnP.code(), c::attn_p_on_cpu);
                // P6-155 (cyber-gpu note C-160_P7_placi-in-pas, 1b9f79d): `Plan::new_p_only_tiles` rebuilds P with
                // `attn_p_tile`; the three `attn_*_2` programs of `Plan::new_tiles` are registered with the tile probe.
                let _ = cp.register_program(T::AttnPTile.code(), c::attn_p_tile_on_cpu);
                // P6-175 (cyber-gpu `d3d1ddd`, `f170042`): the two glued programs of the step (`--pas-lipit`).
                let _ = cp.register_program_with_needs(T::LnBackRes.code(), c::ln_back_res_on_cpu, c::LN_BACK_RES_NEEDS);
                let _ = cp.register_program_with_needs(T::MmTrainGelu.code(), c::mm_train_gelu_on_cpu, c::MM_TRAIN_GELU_NEEDS);
            }
        }
        cp.sim_launch_ns = 4000;
        // P6-161 (C-157): the copy engine model's speed (SIMULARE numbers, as Cyber-GPU's T192), so the probe's times grow.
        cp.sim_ce_mb_s = 12_000;
        cp.sim_ce_copy_ns = 5_000;
        if SIM_STALE_READS.load(core::sync::atomic::Ordering::Relaxed) {
            // 128 is a power of two below a page: accepted by the model.
            let _ = cp.model_stale_reads(128);
        }
        let sys = gpu_sim::vram::SimVram::new(crate::mem::frame::top_of_ram().next_multiple_of(0x1000));
        SimGpu { cp, token, rung: 0, launches: 0, invalidates_seen: 0, sys }
    }

    /// The OS's DMA pages of `m` (real RAM, the arena of `gpu_i11`) copied into the model's host memory, or back.
    fn sys_sync(&mut self, m: &SysMapping, to_model: bool) -> GpuResult<()> {
        for (page, &bus) in super::gpu_i11::ram(m).zip(&m.pages) {
            for (i, w) in page.chunks_exact_mut(8).enumerate() {
                let a = bus + 8 * i as u64;
                if to_model {
                    let mut b = [0u8; 8];
                    b.copy_from_slice(w);
                    self.sys.write_u64(a, u64::from_le_bytes(b)).map_err(GpuError::InvalidArgument)?;
                } else {
                    w.copy_from_slice(&self.sys.read_u64(a).map_err(GpuError::InvalidArgument)?.to_le_bytes());
                }
            }
        }
        Ok(())
    }

    pub(super) fn ring(&mut self, v: &mut gpu_sim::pramin::SimBar0Vram, off: u64, value: u32, r: &Ring<'_>) -> GpuResult<()> {
        if off != DOORBELL || value != self.token {
            return Err(GpuError::NotPermitted("SIM: alta sonerie sau alt jeton"));
        }
        if v.invalidates.len() <= self.invalidates_seen {
            return Err(GpuError::InvalidArgument("SIM: soneria fara invalidarea TLB inainte"));
        }
        self.invalidates_seen = v.invalidates.len();
        self.rung += 1;
        for m in r.sys {
            self.sys_sync(m, true)?;
        }
        let spans: Vec<(u64, u64)> =
            r.maps.iter().map(|m| (m.va, m.size.next_multiple_of(0x1000))).chain(r.sys.iter().map(|m| (m.va, m.size))).collect();
        for &(va, len) in &spans {
            self.cp.mem.load_from(&v.vram, &self.sys, r.root, va, len)?;
        }
        self.cp.run_channel(r.ring_va, r.entries, r.userd_va)?;
        for &(va, len) in &spans {
            self.cp.mem.store_to(&mut v.vram, &mut self.sys, r.root, va, len)?;
        }
        for m in r.sys {
            self.sys_sync(m, false)?;
        }
        self.launches = self.cp.events.iter().filter(|e| matches!(e, gpu_sim::cmdproc::Event::Launch { .. })).count();
        Ok(())
    }
}
