//! P6-56 step 2b/3 (command C-72, Adrian's "da i7-i10"): the golden image (`i8e-golden`) and the work channel
//! (`i9-canal-lucru`) of the window chain, in the OS.
//!
//! Both steps are conversations with GSP-RM over the queues prepared at I7 (`gsp::golden::QueueTransportBell`: the GSP
//! doorbell after every message, as C-71 asks) plus VRAM the driver allocates: page tables, the GR context buffers,
//! the ring, USERD. The VRAM writes go through the BAR0 VRAM window (`vram_window::VramWindow`, Cyber-GPU's write
//! policy: the window register, the PRAMIN range, never a protected range). They are collected while the library
//! builds its plan and written **before the next RM message** (and at the end of the step), so GSP-RM never hears of a
//! table before it is in VRAM.
//!
//! The VRAM zone the driver may use (DEDUS, conservative): above the whole BAR1 aperture (256 MiB, everything the
//! UEFI screen could show; the screen's own range from `vram_window::screen_vram_range` must be inside it) and below
//! GSP-RM's regions (`FbLayout::free_after_i7`: the I6/I7 layout, checked against WPR2 read back after I7, P6-58).
//! Everything else is protected.
//!
//! I10 (`add64`, the launch cost) is in `gpu_i10.rs`: it adds the VRAM reads, the TLB invalidate and the work-channel
//! doorbell on top of the memory kept here.
//!
//! Written and tested by Cyber-GPU only in SIMULATION; in the OS tested in QEMU against `gpu_sim::fake_rm::FakeRm`
//! behind a small queue peer (test builds). On the board it is a first try.
//!
//! Sources: Cyber-GPU (our library, pinned in kernel/Cargo.toml): `gsp::golden`, `gsp::user_space`, `mmu`,
//! `vram_window`; notes C-71 (`integration/cyber-universe/`). Nothing copied from other projects.

#![cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]

use alloc::{borrow::Cow, format, rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;
use gpu_core::diag::{Event, Journal};
use gpu_core::error::{GpuError, GpuResult};
use gpu_core::hal::{checked_read32, Clock, Mmio};
use nvidia_ga104::fb_layout::FbLayout;
use nvidia_ga104::gsp::falcon::{self, GuardedBar0};
use nvidia_ga104::gsp::golden::{self, GoldenImage, QueueTransportBellKeep, RmTransport, RM_REPLY_US};
use nvidia_ga104::gsp::msgq::SharedMem;
use nvidia_ga104::gsp::user_space::{self, C133Report, C135Report, I9Options, I9Report, UserSpace, WorkChannel};
use nvidia_ga104::gsp::work_queue::ChannelMemory;
use nvidia_ga104::gsp::HardwareWritePermit;
use nvidia_ga104::mmu::{GpuMemory, VramWrite};
use nvidia_ga104::regs::is_priv_error;
use nvidia_ga104::vram_window::VramWindow;

use super::gpu_i7::I7Prep;

/// BAR1 of the workstation board (FAPT, K0 inventory and os-195 `hw`: 256 MiB at 0xe0000000, the screen at its start).
pub(super) const BAR1_LEN: u64 = 256 << 20;

/// 32-bit VRAM words waiting to be written (address, value), shared by the memory manager and the transport.
pub(super) type Pending = Rc<RefCell<Vec<(u64, u32)>>>;

/// The memory manager's sink: it only collects the words; [`flush`] writes them through the VRAM window.
pub(super) struct PendingVram(Pending);

impl VramWrite for PendingVram {
    fn write_u64(&mut self, pa: u64, value: u64) -> GpuResult<()> {
        if !pa.is_multiple_of(8) {
            return Err(GpuError::InvalidArgument("VRAM: scriere de 8 octeti nealiniata"));
        }
        let mut w = self.0.borrow_mut();
        w.push((pa, value as u32));
        w.push((pa + 4, (value >> 32) as u32));
        Ok(())
    }
}

impl ChannelMemory for PendingVram {
    fn write_u32(&mut self, pa: u64, v: u32) -> GpuResult<()> {
        self.0.borrow_mut().push((pa, v));
        Ok(())
    }
    /// The collector never reads: I10 reads VRAM back through the window itself (`gpu_i10.rs`).
    fn read_u32(&mut self, _pa: u64) -> GpuResult<u32> {
        Err(GpuError::NotPermitted("citirea VRAM doar prin fereastra VRAM (I10)"))
    }
}

/// The VRAM the driver may use and the ranges it must never write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct VramZone {
    pub start: u64,
    pub end: u64,
    pub vram_size: u64,
    pub protected: Vec<(u64, u64)>,
}

/// `NV_PFB_PRI_MMU_WPR2_ADDR_LO/HI` (Cyber-GPU's `tu102_dev_fb`; the same two registers the tour and `i6-wpr2-citit`
/// read).
const WPR2_LO: u64 = 0x1f_a824;
const WPR2_HI: u64 = 0x1f_a828;

/// P6-58: WPR2 read back after I7 with reads only (no permit, each read journaled), as `(start, end)`. HI = 0 (WPR2
/// down: Booter did not run, or the board was reset) stops golden before any VRAM write.
pub(super) fn read_wpr2_after_i7<M: Mmio + ?Sized>(mmio: &mut M, journal: &mut Journal) -> GpuResult<(u64, u64)> {
    let mut read = |off: u64| -> GpuResult<u32> {
        let v = checked_read32(mmio, off)?;
        journal.push(Event::MmioRead { bar: 0, offset: off, value: v });
        if is_priv_error(v) {
            return Err(GpuError::HardwareFault { code: v });
        }
        Ok(v)
    };
    let hi = read(WPR2_HI)?;
    if hi == 0 {
        return Err(GpuError::Blocked("WPR2 coborat dupa I7: zona VRAM necunoscuta, nimic scris"));
    }
    let lo = read(WPR2_LO)?;
    let w = falcon::decode_wpr2(lo, hi);
    Ok((w.start, w.end))
}

/// The zone from the I6/I7 layout, WPR2 as read after I7 and the screen. `wpr2` must be where `GspFwWprMeta` asked
/// (`FbLayout::free_after_i7`, P6-58), `screen` = the screen's VRAM range (`screen_vram_range`); otherwise (or
/// framebuffer not inside BAR1) the step stops before any write.
pub(super) fn zone(
    fb: &FbLayout,
    wpr2: (u64, u64),
    vram_size: u64,
    screen: Option<(u64, u64)>,
    bar1_len: u64,
) -> GpuResult<VramZone> {
    let free = fb.free_after_i7(wpr2)?;
    let Some((_, screen_end)) = screen else {
        return Err(GpuError::NotPermitted("ecranul nu e in BAR1: zona VRAM a ecranului necunoscuta, nimic scris"));
    };
    let start = screen_end.max(bar1_len).next_multiple_of(2 << 20);
    let end = free.end & !0xFFF;
    if end <= start || end > vram_size {
        return Err(GpuError::InvalidArgument("zona VRAM pentru golden: goala sau in afara memoriei"));
    }
    Ok(VramZone { start, end, vram_size, protected: alloc::vec![(0, start), (end, vram_size)] })
}

/// What golden + I9 keep between steps.
pub(super) struct GpuState {
    pub mem: GpuMemory<PendingVram>,
    pub(super) pending: Pending,
    pub zone: VramZone,
    pub golden: Option<GoldenImage>,
    pub space: Option<(UserSpace, WorkChannel)>,
    /// RM messages sent (one GSP doorbell each) and VRAM words written + read back.
    pub rm_calls: u32,
    pub vram_words: u64,
    /// P6-161 (C-157, cyber-gpu `9359f21`): the copy engine object on the work channel (`AMPERE_DMA_COPY_B`), allocated
    /// only when the cycle asks for the RAM ↔ VRAM probe (`copy_object_step`).
    pub copy_obj: Option<u32>,
    /// P6-218 (cyber-gpu `adc783c`): GR0's shape as GSP-RM reported it in I9 (`query_gr_info`), for the grid-barrier
    /// probe's group count; `None` before I9.
    pub gr: Option<nvidia_ga104::gsp::work_queue::GrShape>,
    /// P6-228 (cyber-gpu `aa94bea`, after os-456): what GR0 really has (enabled TPCs, SMs) from the same I9 answer;
    /// the `LITTER_*` product in `gr` is the chip family's design maximum (84), not the board's SM count (48).
    pub gr_counts: Option<nvidia_ga104::gsp::rmapi::GrCounts>,
}

impl GpuState {
    pub(super) fn new(zone: VramZone) -> GpuResult<Self> {
        let pending: Pending = Rc::new(RefCell::new(Vec::new()));
        // The root table is allocated and cleared here (collected, written before the first RM message).
        let mem = GpuMemory::new(zone.start, zone.end, PendingVram(pending.clone()))?;
        Ok(GpuState { mem, pending, zone, golden: None, space: None, rm_calls: 0, vram_words: 0, copy_obj: None, gr: None, gr_counts: None })
    }
}

/// Writes every collected word through the VRAM window (each read back), then puts the window register back.
pub(super) fn flush<V: Mmio + ?Sized>(
    vbar: &mut V,
    journal: &mut Journal,
    permit: Option<&HardwareWritePermit>,
    zone: &VramZone,
    pending: &Pending,
    words: &mut u64,
) -> GpuResult<()> {
    let w = core::mem::take(&mut *pending.borrow_mut());
    if w.is_empty() {
        return Ok(());
    }
    let mut vw = VramWindow::new(vbar, journal, permit, zone.vram_size, &zone.protected)?;
    let r = w.iter().try_for_each(|&(pa, v)| vw.write_u32(pa, v));
    *words += vw.words;
    let back = vw.restore();
    r.and(back)
}

/// One RM conversation: flush the VRAM words, send, ring the GSP doorbell (GSP window only), wait for the reply.
struct OsRm<'a, B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized, P: FnMut(&mut dyn SharedMem)> {
    bar: &'a mut B,
    vbar: &'a mut V,
    journal: &'a mut Journal,
    permit: Option<&'a HardwareWritePermit>,
    prep: &'a mut I7Prep,
    clock: &'a mut K,
    poll: P,
    zone: &'a VramZone,
    pending: &'a Pending,
    calls: &'a mut u32,
    words: &'a mut u64,
}

impl<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized, P: FnMut(&mut dyn SharedMem)> RmTransport
    for OsRm<'_, B, V, K, P>
{
    fn call(&mut self, function: u32, payload: &[u8]) -> GpuResult<Vec<u8>> {
        flush(&mut *self.vbar, &mut *self.journal, self.permit, self.zone, self.pending, &mut *self.words)?;
        // P6-85 (cyber-gpu note os-295_i9-motiv-in-jurnal.md, item 2): `QueueTransportBellKeep` keeps the GSP-RM
        // messages skipped while waiting for the reply, so they can be journaled after the call (the journal is no
        // longer borrowed by `GuardedBar0` then). Same doorbell, same queue protocol, no new write.
        let (r, rung, skipped) = {
            let mut b = GuardedBar0::new(&mut *self.bar, &mut *self.journal, self.permit)?;
            let poll = &mut self.poll;
            let prep = &mut *self.prep;
            let mut t = QueueTransportBellKeep {
                q: &mut prep.queues,
                mem: &mut prep.shared,
                clock: &mut *self.clock,
                timeout_us: RM_REPLY_US,
                poll: |m: &mut dyn SharedMem| poll(m),
                events: Vec::new(),
                bell: || falcon::ring_doorbell(&mut b),
                rung: 0,
                skipped: Vec::new(),
            };
            let r = t.call(function, payload);
            (r, t.rung, t.skipped)
        };
        *self.calls += rung;
        golden::journal_skipped(&mut *self.journal, "apel RM", &skipped);
        r
    }
}

/// Step `i8e-golden`. `bar` = the GSP-only fence (the doorbell), `vbar` = the VRAM-window fence.
#[allow(clippy::too_many_arguments)]
pub(super) fn golden_step<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<()> {
    let (calls0, words0) = (st.rm_calls, st.vram_words);
    let GpuState { mem, pending, zone, rm_calls, vram_words, .. } = st;
    let r = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        golden::init_golden_image(&mut t, mem)
    }
    .and_then(|g| flush(vbar, journal, permit, zone, pending, vram_words).map(|_| g));
    match r {
        Ok(g) => {
            lines.push(format!(
                "{}: pas golden: ok (VRAM {:#x}-{:#x}; {} buffere GR; {} mesaje RM, fiecare cu soneria GSP; {} cuvinte VRAM scrise si recitite)",
                p,
                st.zone.start,
                st.zone.end,
                g.gr_bufs.len(),
                st.rm_calls - calls0,
                st.vram_words - words0
            ));
            st.golden = Some(g);
            Ok(())
        }
        Err(e) => {
            lines.push(format!("{}: pas golden: ESEC: {} (dupa {} mesaje RM; oprit la prima eroare)", p, e, st.rm_calls - calls0));
            Err(e)
        }
    }
}

/// Step `i9-canal-lucru`: the user client on our page directory, the compute group, the work channel (USERD cleared),
/// and the GR facts (SM 8.6).
#[allow(clippy::too_many_arguments)]
pub(super) fn channel_step<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    i9: I9Choice,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<()> {
    let calls0 = st.rm_calls;
    let GpuState { mem, pending, zone, rm_calls, vram_words, golden: gi, .. } = st;
    let Some(gi) = gi.as_ref() else { return Err(GpuError::InvalidArgument("I9: lipseste imaginea golden")) };
    let mut rep = I9Report::default();
    let mut rep133 = C133Report::default();
    let mut rep135 = C135Report::default();
    let r = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        (|| {
            let u = user_space::open_user_space(&mut t, gi.next_handle(), mem.root())?;
            let w = match i9 {
                I9Choice::Opts(o) => {
                    let cg = user_space::open_compute_group(&mut t, &u)?;
                    // P6-91 (C-125): `I9Options::OS_302` sends exactly what os-302 sent (cyber-gpu test
                    // `c125_off_sends_exactly_what_os302_sent`); `C125` = V2 (privileged ctx buffers) + V3 (RM's buffer list).
                    user_space::open_work_channel_with(&mut t, &mut *mem, &u, &cg, gi, o, &mut rep)?
                }
                // P6-92 (C-133): one PROMOTE_CTX (PA + VA) before the compute object (try A, then B in a new group);
                // it makes its own channel group, replacing open_compute_group + open_work_channel_with.
                I9Choice::C133 => user_space::open_work_channel_c133(&mut t, &mut *mem, &u, gi, &mut rep133)?.1,
                // P6-93 (C-135): straight to form B; try N = channel without error notifier, then F = fixed ChID +
                // computed token (only if GSP-RM refuses N's token). Makes its own channel group, like C133.
                I9Choice::C135 => user_space::open_work_channel_c135(&mut t, &mut *mem, &u, gi, &mut rep135)?.1,
            };
            let (info, counts) = user_space::query_gr_counts(&mut t, &u)?;
            info.check_sm86()?;
            Ok::<_, GpuError>((u, w, info.shape, counts))
        })()
    }
    .and_then(|x| flush(vbar, journal, permit, zone, pending, vram_words).map(|_| x));
    // The journal is free again (`t` ended): the report reaches the stick also when I9 fails (the os-302 case).
    match i9 {
        I9Choice::Opts(o) if o == I9Options::OS_302 => {}
        I9Choice::Opts(_) => {
            rep.journal(journal);
            lines.push(format!("{}: {}", p, i9_report_line(&rep)));
        }
        I9Choice::C133 => {
            rep133.journal(journal);
            lines.push(format!("{}: {}", p, c133_report_line(&rep133)));
        }
        I9Choice::C135 => {
            rep135.journal(journal);
            lines.push(format!("{}: {}", p, c135_report_line(&rep135)));
        }
    }
    match r {
        Ok((u, w, gr, counts)) => {
            lines.push(format!("{}: pas I9 canal de lucru: ok (SM 8.6; {} mesaje RM)", p, st.rm_calls - calls0));
            st.space = Some((u, w));
            st.gr = Some(gr);
            st.gr_counts = Some(counts);
            Ok(())
        }
        Err(e) => {
            lines.push(format!("{}: pas I9 canal de lucru: ESEC: {} (oprit la prima eroare)", p, e));
            Err(e)
        }
    }
}

/// P6-98 (C-147 stage 0 (c), C-148 point 3): at the end of the chain — after `i14-simbol` and `kronos --gpu`, with their
/// rows already on the stick — the board's current performance state is READ once on the work channel's client and
/// subdevice (`PERF_GET_CURRENT_PSTATE`, nothing set), one `ks …` row. A refusal by GSP-RM is a row (`8000xxxx`), not a
/// failure of the chain; only a transport error or a reply for another command is an error. The levels and the
/// temperature have no documented way in 570.144 (cyber-gpu `docs/C-147_ETAPA0.md` §2): a row says so.
#[allow(clippy::too_many_arguments)]
pub(super) fn pstate_step<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<()> {
    use nvidia_ga104::gsp::perf::{self as gp, Pstate, When};
    let Some((u, _)) = st.space.as_ref() else { return Err(GpuError::InvalidArgument("ks: lipseste canalul de lucru")) };
    let sent = gp::encode_get_pstate(u.client, u.subdevice);
    let GpuState { pending, zone, rm_calls, vram_words, .. } = st;
    let reply = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        t.call(nvidia_ga104::gsp::rpc::function::GSP_RM_CONTROL, &sent)
    }?;
    let ps = gp::read_pstate(&sent, &reply)?;
    gp::journal_pstate(journal, When::End, ps);
    journal.push(Event::Note(gp::rows::NO_LEVELS));
    lines.push(format!(
        "{}: ks: starea de performanta a placii la final: {} (doar citire; nivelurile si temperatura nu au cale documentata)",
        p,
        match ps {
            Pstate::P(n) => format!("P{}", n),
            Pstate::Odd(m) => format!("masca neobisnuita {:#x}", m),
            Pstate::Refused(st) => format!("refuzata de GSP-RM (NV_STATUS {:#x})", st),
        }
    ));
    Ok(())
}

/// P6-161 (C-157, Adrian's point of 23 Nov a; cyber-gpu note `C-157_RAM_VRAM_proba-motor-copiere.md`, `9359f21`): ONLY
/// when the cycle asks for the RAM ↔ VRAM probe (`test-placa … --ram-vram`), once, right after the work channel is open:
/// one RM message allocating the copy engine object (`AMPERE_DMA_COPY_B`, no parameters) on the work channel, with its
/// first free handle (the same class the golden image allocates on its own channel). The channel's `next_handle` moves
/// past it. Nothing is written to the board's registers. A refusal is an `Err` (the probe then does not run).
#[allow(clippy::too_many_arguments)]
pub(super) fn copy_object_step<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<()> {
    let Some((u, w)) = st.space.clone() else { return Err(GpuError::InvalidArgument("kc: lipseste canalul de lucru")) };
    let GpuState { pending, zone, rm_calls, vram_words, .. } = st;
    let r = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        user_space::alloc_copy_object(&mut t, &u, &w)
    };
    let (h, next) = r?;
    if let Some((_, w)) = st.space.as_mut() {
        w.next_handle = next;
    }
    st.copy_obj = Some(h);
    lines.push(format!("{}: motorul de copiere (AMPERE_DMA_COPY_B) alocat pe canalul de lucru: obiectul {:#x} (un mesaj RM)", p, h));
    Ok(())
}

fn pstate_text(ps: nvidia_ga104::gsp::perf::Pstate) -> String {
    use nvidia_ga104::gsp::perf::Pstate;
    match ps {
        Pstate::P(n) => format!("P{}", n),
        Pstate::Odd(m) => format!("masca neobisnuita {:#x}", m),
        Pstate::Refused(st) => format!("refuzata de GSP-RM (NV_STATUS {:#x})", st),
    }
}

/// P6-106 (C-148 completion 1, C-147 point 4): ONLY in the cycle, once, right after the work channel is open: the board
/// is asked for its maximum speed (`gp::boost_start`, NVIDIA's form, 600 s). The `ks` rows go to the journal right after
/// the GSP-RM calls they come from. A refusal is a row; only a transport error is `Err`.
pub(super) fn boost_begin<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<nvidia_ga104::gsp::perf::BoostStart> {
    use nvidia_ga104::gsp::perf as gp;
    let Some((u, _)) = st.space.as_ref() else { return Err(GpuError::InvalidArgument("ks: lipseste canalul de lucru")) };
    let (client, sub) = (u.client, u.subdevice);
    let plan = cycle_boost_plan();
    let GpuState { pending, zone, rm_calls, vram_words, .. } = st;
    let mut rows = Journal::new(16);
    let r = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        let mut rm = |sent: &[u8]| t.call(nvidia_ga104::gsp::rpc::function::GSP_RM_CONTROL, sent);
        gp::boost_start(&plan, client, sub, &mut rm, &mut rows)
    };
    for e in rows.events() {
        journal.push(*e);
    }
    let start = r?;
    // P6-250 (C-157 P2zzl): from here the window of the request, so later times can say when they fall outside it.
    if matches!(start.answer, gp::BoostAnswer::Accepted) {
        speed_window_mark(clock.now_us(), plan);
    }
    lines.push(format!(
        "{}: ks: viteza maxima ceruta (doar in ciclu, {} s): inainte {}, cererea {}, dupa {}; verdict {} ({:?})",
        p,
        plan.duration_s,
        pstate_text(start.before),
        match start.answer {
            gp::BoostAnswer::Off => String::from("netrimisa"),
            gp::BoostAnswer::Accepted => String::from("acceptata"),
            gp::BoostAnswer::Refused(v) => format!("refuzata (NV_STATUS {:#x})", v),
        },
        start.after.map_or_else(|| String::from("-"), pstate_text),
        start.verdict() as u32,
        start.verdict()
    ));
    Ok(start)
}

/// P6-106: the end of the cycle's test, in place of `pstate_step`: the boost cleared when it holds, then `ks la final`.
pub(super) fn boost_end<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    start: &nvidia_ga104::gsp::perf::BoostStart,
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<()> {
    use nvidia_ga104::gsp::perf as gp;
    let Some((u, _)) = st.space.as_ref() else { return Err(GpuError::InvalidArgument("ks: lipseste canalul de lucru")) };
    let (client, sub) = (u.client, u.subdevice);
    let plan = cycle_boost_plan();
    let GpuState { pending, zone, rm_calls, vram_words, .. } = st;
    let mut rows = Journal::new(16);
    let r = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        let mut rm = |sent: &[u8]| t.call(nvidia_ga104::gsp::rpc::function::GSP_RM_CONTROL, sent);
        gp::boost_finish(start, &plan, client, sub, &mut rm, &mut rows)
    };
    for e in rows.events() {
        journal.push(*e);
    }
    let end = r?;
    journal.push(Event::Note(gp::rows::NO_LEVELS));
    // P6-250 (C-157 P2zzl): how long the chain ran after the request, and how many timed sets fell outside its window.
    if let Some(l) = speed_window_summary(p, clock.now_us(), journal) {
        lines.push(l);
    }
    lines.push(format!(
        "{}: ks: inainte de stergere {}, stergerea {}, starea de performanta la final: {}",
        p,
        end.before_clear.map_or_else(|| String::from("-"), pstate_text),
        end.clear.map_or_else(|| String::from("nu era nevoie"), |c| if c == 0 { String::from("acceptata") } else { format!("refuzata ({:#x})", c) }),
        pstate_text(end.end)
    ));
    Ok(())
}

/// P6-105 (C-152 point 5, C-151 point 1): the board's dashboard (RM User Shared Data), ONLY when armed
/// (`gpu_tur::RUSD_ARMED`), at the end of the chain — after I14 and the `ks` rows, with everything before already on the
/// stick. Step 1: the page given to GSP-RM and the polling asked (`kd::rusd_start`). A refusal is a `kd` row (8000xxxx),
/// after which nothing else is sent; only a transport error is `Err`. The caller then waits (3 x the interval) and calls
/// [`dashboard_finish`].
#[allow(clippy::too_many_arguments)]
pub(super) fn dashboard_begin<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    plan: &nvidia_ga104::gsp::rusd::RusdPlan,
    phys: u64,
    note: &'static str,
    permit: Option<&HardwareWritePermit>,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<nvidia_ga104::gsp::rusd::RusdStart> {
    use nvidia_ga104::gsp::rusd as kd;
    let Some((u, _)) = st.space.as_ref() else { return Err(GpuError::InvalidArgument("kd: lipseste canalul de lucru")) };
    let (client, sub) = (u.client, u.subdevice);
    // An important row: everything held so far (I14, kronos, ks) goes to the stick before the first new command.
    journal.push(Event::Note(note));
    let GpuState { pending, zone, rm_calls, vram_words, .. } = st;
    let mut rows = Journal::new(16);
    let r = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        let mut rm = |sent: &[u8]| t.call(nvidia_ga104::gsp::rpc::function::GSP_RM_CONTROL, sent);
        kd::rusd_start(plan, phys, client, sub, &mut rm, &mut rows)
    };
    for e in rows.events() {
        journal.push(*e);
    }
    r
}

/// The note written right before the dashboard's first command (the rows before it are flushed to the stick).
pub(super) const DASHBOARD_BEGIN: &str = "kd tabloul de bord (C-151 punctul 1): rezultatele lantului sunt pe stick; pornesc zona comuna";

/// P6-105 step 2: the page read (only when GSP-RM accepted all three commands), then the polling and the page stopped.
/// `Ok((dashboard, stop))`; `stop.page_free(&start)` false = the page stays reserved until the next power-on.
#[allow(clippy::too_many_arguments)]
pub(super) fn dashboard_finish<B: Mmio + ?Sized, V: Mmio + ?Sized, K: Clock + ?Sized>(
    bar: &mut B,
    vbar: &mut V,
    clock: &mut K,
    journal: &mut Journal,
    prep: &mut I7Prep,
    st: &mut GpuState,
    start: &nvidia_ga104::gsp::rusd::RusdStart,
    mem: &mut dyn nvidia_ga104::gsp::rusd::RusdMem,
    permit: Option<&HardwareWritePermit>,
    poll: impl FnMut(&mut dyn SharedMem),
) -> GpuResult<(Option<nvidia_ga104::gsp::rusd::Dashboard>, nvidia_ga104::gsp::rusd::RusdStop)> {
    use nvidia_ga104::gsp::rusd as kd;
    let Some((u, _)) = st.space.as_ref() else { return Err(GpuError::InvalidArgument("kd: lipseste canalul de lucru")) };
    let (client, sub) = (u.client, u.subdevice);
    let dash = start.polling().then(|| kd::read_dashboard(mem, journal));
    let GpuState { pending, zone, rm_calls, vram_words, .. } = st;
    let mut rows = Journal::new(16);
    let r = {
        let mut t = OsRm { bar, vbar: &mut *vbar, journal: &mut *journal, permit, prep, clock, poll, zone, pending, calls: rm_calls, words: vram_words };
        let mut rm = |sent: &[u8]| t.call(nvidia_ga104::gsp::rpc::function::GSP_RM_CONTROL, sent);
        // P6-115 (cyber-gpu `fb22ffb`, after os-323): the stop without `INIT(0)` — the board refused it (0x8000001f + an
        // ASSERT) and NVIDIA's own driver never sends it. Polling off only; the page stays reserved until FLR / power-on.
        kd::rusd_stop_poll_only(start, client, sub, &mut rm, &mut rows)
    };
    for e in rows.events() {
        journal.push(*e);
    }
    Ok((dash, r?))
}

fn kd_answer(v: Option<u32>) -> String {
    match v {
        None => String::from("nu s-a trimis"),
        Some(0) => String::from("da"),
        Some(x) => format!("refuz {:#x}", x),
    }
}

/// P6-105: the dashboard's screen / report lines (also kept for `gpu stare`).
pub(super) fn dashboard_lines(
    p: &str,
    start: &nvidia_ga104::gsp::rusd::RusdStart,
    dash: Option<&nvidia_ga104::gsp::rusd::Dashboard>,
    stop: &nvidia_ga104::gsp::rusd::RusdStop,
) -> Vec<String> {
    let mut l = Vec::new();
    l.push(format!(
        "{}: kd tabloul de bord, raspunsurile placii: pornirea zonei = {}, intervalul = {}, cererea datelor = {}",
        p,
        kd_answer(start.init),
        kd_answer(start.interval),
        kd_answer(start.mask)
    ));
    match dash {
        Some(d) => {
            let opt = |v: Option<u32>, unit: &str| v.map_or_else(|| String::from("necitit"), |x| format!("{} {}", x, unit));
            l.push(format!(
                "{}: kd temperatura placii: {}; ceasul nucleului {}, al memoriei {}; stare {}",
                p,
                d.temp_c().map_or_else(|| String::from("necitita"), |c| format!("{} grade C", c)),
                opt(d.clk_graphics_mhz, "MHz"),
                opt(d.clk_memory_mhz, "MHz"),
                d.pstate().map_or_else(|| String::from("necitita"), pstate_text)
            ));
            l.push(format!(
                "{}: kd incarcare nucleu {} / memorie {} (valori brute); motive {}{}; puterea medie {}, limita {}",
                p,
                d.load_gpu.map_or_else(|| String::from("-"), |x| format!("{}", x)),
                d.load_mem.map_or_else(|| String::from("-"), |x| format!("{}", x)),
                d.reasons.map_or_else(|| String::from("necitite"), |x| format!("{:#x}", x)),
                if d.thermal_slowdown() { " (INCETINIRE TERMICA)" } else { "" },
                opt(d.avg_power_mw, "mW"),
                opt(d.power_limit_mw, "mW")
            ));
            l.push(format!("{}: kd sectiuni citite {:#x} (0x7f = toate), ocupate {:#x}", p, d.sections, d.busy));
        }
        None => l.push(format!("{}: kd tabloul nu s-a citit (placa nu a acceptat toate comenzile)", p)),
    }
    // P6-115: the zone is left on on purpose (no `INIT(0)`, as NVIDIA's driver); said as such, not as "not sent".
    let zone = if start.page_given() && stop.deinit.is_none() {
        String::from("nu se trimite (zona lasata pornita, ca driverul NVIDIA, fara INIT(0))")
    } else {
        kd_answer(stop.deinit)
    };
    l.push(format!(
        "{}: kd oprirea citirilor = {}, oprirea zonei = {}{}",
        p,
        kd_answer(stop.mask),
        zone,
        if stop.page_free(start) { "" } else { "; pagina ramane rezervata pana la FLR sau repornire" }
    ));
    l
}

/// P6-142 (C-157 point 5, cyber-gpu `1922eb2`): the dashboard kept on from before the max-speed request until the end
/// of the chain (`test-placa … --tablou-viteza`). Every read goes through the thermal watch (the proposed limits:
/// warn 80 °C, stop 85 °C, start again at 70 °C or below, silent dashboard > 10 s = stop).
pub(super) struct EarlyDashboard<M> {
    pub start: nvidia_ga104::gsp::rusd::RusdStart,
    pub plan: nvidia_ga104::gsp::rusd::RusdPlan,
    pub page: M,
    pub phys: u64,
    pub watch: nvidia_ga104::gsp::rusd_watch::Watch,
    /// The clock (µs) when the dashboard was started: the watch's times are ms from here.
    pub t0_us: u64,
    /// The "before" reading (for `compare_boost`).
    pub before: Option<nvidia_ga104::gsp::rusd::Dashboard>,
    /// The verdict of the last reading.
    pub last: Option<nvidia_ga104::gsp::rusd_watch::Verdict>,
    /// P6-303 (Cyber-GPU after os-545, `6f0e19f`): the temperature mark seen last by `read_at` and the time (ms from
    /// `t0_us`) it changed — the page is refreshed every ~0.5 s, so a reading after a ~108 ms step may be older.
    pub mark: Option<u64>,
    pub mark_since_ms: u64,
    /// P6-438 (C-197, centre's note 11 Dec 15:30): the watch uses Cyber-GPU's C-197 rule (`Watch::observe_c197`, 0x20
    /// noted instead of an immediate stop) in place of the C-174 second reading. Taken from [`C197_ON`] at `new`.
    pub c197: bool,
    /// P6-583 (C-206 p. 5): a dashboard of the REAL card: every reading leaves its copy for the bridge's `placa`
    /// (`gpu_card::note`) and, while it lives and polls, `gpu_card::POLLING` is on. Off by default (the SIMULARE ones).
    pub bridge: bool,
}

impl<M> EarlyDashboard<M> {
    /// P6-583: marks this dashboard as the real card's (set right after `new` on the board, never in SIMULARE).
    pub fn for_bridge(&mut self) {
        self.bridge = true;
        if self.start.polling() {
            super::gpu_card::POLLING.store(true, core::sync::atomic::Ordering::Release);
        }
    }
}

/// P6-583: however the chain ends (finished, stopped, an error), the bridge no longer sees a polled dashboard.
impl<M> Drop for EarlyDashboard<M> {
    fn drop(&mut self) {
        if self.bridge {
            super::gpu_card::POLLING.store(false, core::sync::atomic::Ordering::Release);
        }
    }
}

/// P6-438: Adrian's key for the C-197 rule of the thermal watch (changing a stop rule = his separate "da",
/// `REGULI.md` §7 of the hub). Without it nothing changes: 0x20 at 60 °C or above stops at once, as today.
pub const C197_KEY: &str = "/usb/hub/permite-0x20-notat";
/// P6-438: set by the cycle when [`C197_KEY`] is on the stick (or by a SIMULARE test); read by `EarlyDashboard::new`.
pub static C197_ON: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-438: the report's line about the rule in force.
pub fn c197_line(on: bool) -> String {
    if on {
        c197_rule_text(&format!("cheia {}", C197_KEY))
    } else {
        format!("ceasul termic: regula de azi (C-174: 0x20 la 60 grade C sau peste opreste imediat); regula C-197 doar cu cheia lui Adrian {} sau pe o rulare lunga (peste {} pasi)", C197_KEY, C197_LONG_RUN_STEPS)
    }
}

/// P6-441 (C-197, centre's note 11 Dec 21:30; Adrian's "da" of 11 Dec 21:25 in the hub's `DECIZII.md`): on a long run
/// (`--pasi-513 N` with N above this, the "held" runs of C191-7 steps 2-4) the C-197 rule is on by default, key or not.
/// Same number as `shell::ciclu::TRAIN_513_STEPS_SHORT` (checked by the cycle's self-test).
pub const C197_LONG_RUN_STEPS: usize = 4000;

/// P6-441: the C-197 rule for this board test: Adrian's key (every test) or a long run of more than
/// [`C197_LONG_RUN_STEPS`] steps (`steps` = `--pasi-513 N`).
pub fn c197_on(key: bool, steps: Option<usize>) -> bool {
    key || steps.is_some_and(|n| n > C197_LONG_RUN_STEPS)
}

/// P6-441: the report's line for the rule in force: which of the two turned it on.
pub fn c197_line_for(key: bool, steps: Option<usize>) -> String {
    match (key, steps.filter(|&n| n > C197_LONG_RUN_STEPS)) {
        (true, _) => c197_line(true),
        (false, Some(n)) => c197_rule_text(&format!("implicit pe rularea lunga de {} pasi, da-ul lui Adrian din 11 dec 21:25", n)),
        (false, None) => c197_line(false),
    }
}

fn c197_rule_text(why: &str) -> String {
    format!(
        "ceasul termic: regula C-197 PORNITA ({}): 0x20 doar notat; oprire la 0x20 tinut {} s la rand, la ceasul nucleului sub {} la mie din maximul fara 0x20 sau fara temperatura; 0x08 / 0x40 / 0x80 si 85 grade C opresc imediat",
        why,
        nvidia_ga104::gsp::rusd_watch::Watch::C197_MAX_0X20_MS / 1000,
        nvidia_ga104::gsp::rusd_watch::Watch::C197_CLOCK_FLOOR_PERMILLE
    )
}

/// The note written right before the early dashboard's first command.
pub(super) const DASHBOARD_EARLY: &str =
    "kd tabloul de bord pornit devreme (C-157 punctul 5): inainte de cererea de viteza maxima, tinut pornit pana la sfarsitul lantului";

/// C-174 (Adrian, 3 dec 19:05): the wait before the second reading when 0x20 is seen below 60 °C.
pub(super) const SECOND_LOOK_MS: u64 = 500;
/// C-174: 0x20 gets a second reading only below this temperature (whole °C as the page gives it).
pub(super) const SECOND_LOOK_BELOW_C: i32 = 60;
/// C-174: journal rows for every 0x20 seen (temperature, second reading's reasons, decision).
pub(super) const KW_0X20_TEMP: &str = "kw 0x20 vazut temperatura grade C";
pub(super) const KW_0X20_SECOND: &str = "kw 0x20 a doua citire motive";
pub(super) const KW_0X20_STOP: &str = "kw 0x20 hotarare oprire (1/0)";

/// C-174: true when the page shows 0x20 as the only stop reason and a temperature below 60 °C (then a second reading
/// after 0.5 s decides); every other stop stays immediate.
pub(super) fn second_look_wanted(d: &nvidia_ga104::gsp::rusd::Dashboard) -> bool {
    use nvidia_ga104::gsp::rusd::reason::SW_THERMAL_SLOWDOWN;
    d.reasons.is_some_and(|r| r & nvidia_ga104::gsp::rusd_watch::STOP_REASONS == SW_THERMAL_SLOWDOWN)
        && d.temp_c().is_some_and(|t| t < SECOND_LOOK_BELOW_C)
}

/// P6-444 (C-197 note of 13 Dec 04:15): a `Cow`, so the common verdicts ("continua", the warning) cost no heap block.
/// A long #513 run keeps one sample per step in `step_dash` and one in `load_dash` (800 000 for a night of 400 000
/// steps); with a `String` each held a 16-byte block between the step's other allocations, and releasing them all at
/// the end walked the kernel's free list ~N^2 / 2 times with the interrupts off (the night stopped without a report).
fn verdict_text(v: nvidia_ga104::gsp::rusd_watch::Verdict) -> Cow<'static, str> {
    use nvidia_ga104::gsp::rusd_watch::{StopReason, Verdict};
    match v {
        Verdict::Continue => Cow::Borrowed("continua"),
        Verdict::Warn => Cow::Borrowed("AVERTIZARE (80 grade C sau peste)"),
        Verdict::Stop(StopReason::Hot(t)) => Cow::Owned(format!("OPRIRE: {} grade C (pragul 85)", t)),
        // P6-245 (Cyber-GPU P2zzf, ciclul 01:44): the reasons by name (0x20 = thermal slow-down from software, not the
        // hardware emergency 0x40 nor the power brake 0x80).
        Verdict::Stop(StopReason::Slowdown(b)) => Cow::Owned(format!("OPRIRE: incetinire termica / de urgenta (motive {})", reasons_text(b))),
        Verdict::Stop(StopReason::Silent(ms)) => Cow::Owned(format!("OPRIRE: tabloul neschimbat de {} ms", ms)),
        Verdict::Stop(StopReason::NoTemperature) => Cow::Borrowed("OPRIRE: temperatura necitita"),
    }
}

impl<M: nvidia_ga104::gsp::rusd::RusdMem> EarlyDashboard<M> {
    /// The page after `rusd_start`: the watch with the proposed limits, read every 5 s.
    pub fn new(start: nvidia_ga104::gsp::rusd::RusdStart, plan: nvidia_ga104::gsp::rusd::RusdPlan, page: M, phys: u64, t0_us: u64) -> Option<Self> {
        use nvidia_ga104::gsp::rusd_watch::{ThermalLimits, Watch};
        let watch = Watch::new(ThermalLimits::PROPOSED, Watch::EVERY_MS_DEFAULT).ok()?;
        let c197 = C197_ON.load(core::sync::atomic::Ordering::Acquire);
        Some(EarlyDashboard { start, plan, page, phys, watch, t0_us, before: None, last: None, mark: None, mark_since_ms: 0, c197, bridge: false })
    }

    /// One reading (only when GSP-RM accepted the three commands): the dashboard, its temperature mark and the
    /// thermal watch; one screen line. `None` = not polling.
    pub fn read<K: Clock + ?Sized>(
        &mut self,
        p: &str,
        what: &str,
        clock: &mut K,
        journal: &mut Journal,
        lines: &mut Vec<String>,
    ) -> Option<(nvidia_ga104::gsp::rusd::Dashboard, nvidia_ga104::gsp::rusd_watch::Verdict)> {
        use nvidia_ga104::gsp::{rusd as kd, rusd_watch as kw};
        if !self.start.polling() {
            return None;
        }
        let d = kd::read_dashboard(&mut self.page, journal);
        let stamp = kw::temp_stamp(&mut self.page);
        let t_ms = clock.now_us().saturating_sub(self.t0_us) / 1000;
        // C-174: 0x20 alone below 60 °C gets a second reading after 0.5 s (the clock waits; the page is ours, in RAM).
        let (d, stamp, t_ms) = if self.c197 {
            (d, stamp, t_ms)
        } else {
            self.confirm_0x20(p, d, stamp, t_ms, &mut |_, ms| {
                clock.delay_us((ms * 1000) as u32);
                clock.now_us()
            }, journal, lines)
        };
        let v = self.observe(p, t_ms, &d, stamp, journal, lines);
        self.last = Some(v);
        if self.bridge {
            // The age as `age_of` would give it, without moving the mark (`read_at`'s report lines stay exactly as before).
            let age_ms = stamp.map(|s| if self.mark == Some(s) { t_ms.saturating_sub(self.mark_since_ms) } else { 0 });
            super::gpu_card::note(d, age_ms, matches!(v, nvidia_ga104::gsp::rusd_watch::Verdict::Stop(_)));
        }
        lines.push(format!(
            "{}: kw tabloul {} (la {} ms): temperatura {}, ceasul nucleului {}, stare {}; ceasul termic: {}; puterea {} din limita {}, motivele incetinirii {}",
            p,
            what,
            t_ms,
            d.temp_c().map_or_else(|| String::from("necitita"), |c| format!("{} grade C", c)),
            d.clk_graphics_mhz.map_or_else(|| String::from("necitit"), |x| format!("{} MHz", x)),
            d.pstate().map_or_else(|| String::from("necitita"), pstate_text),
            verdict_text(v),
            // P6-300 (centre 1 dec 13:27): the power at the start of each row (and at every early read), after the
            // verdict so the older lines' text stays a prefix.
            d.avg_power_mw.map_or_else(|| String::from("necitita"), |x| format!("{}.{} W", x / 1000, (x % 1000) / 100)),
            d.power_limit_mw.map_or_else(|| String::from("necitita"), |x| format!("{} W", x / 1000)),
            d.reasons.map_or_else(|| String::from("necitite"), reasons_text)
        ));
        Some((d, v))
    }

    /// P6-192 (A4): one reading at `now_us` (the caller's clock) with the long line: both clocks, the P-state, the load,
    /// the power against its limit, the slow-down reasons by name, the temperature and the thermal watch's verdict.
    /// Only reads our own RAM page (no command). `None` = not polling.
    ///
    /// C-174: `wait(page, ms)` waits `ms` milliseconds and returns the clock (µs) after it (in SIMULARE it also renders
    /// the page again); it is called only for the second reading after 0x20 below 60 °C.
    pub fn read_at(
        &mut self,
        p: &str,
        what: &str,
        now_us: u64,
        journal: &mut Journal,
        lines: &mut Vec<String>,
        wait: &mut dyn FnMut(&mut M, u64) -> u64,
    ) -> Option<StepSample> {
        use nvidia_ga104::gsp::{rusd as kd, rusd_watch as kw};
        if !self.start.polling() {
            return None;
        }
        let d = kd::read_dashboard(&mut self.page, journal);
        let stamp = kw::temp_stamp(&mut self.page);
        let t_ms = now_us.saturating_sub(self.t0_us) / 1000;
        let (d, stamp, t_ms) = if self.c197 { (d, stamp, t_ms) } else { self.confirm_0x20(p, d, stamp, t_ms, wait, journal, lines) };
        let v = self.observe(p, t_ms, &d, stamp, journal, lines);
        self.last = Some(v);
        let age_ms = self.age_of(stamp, t_ms);
        if self.bridge {
            super::gpu_card::note(d, age_ms, matches!(v, nvidia_ga104::gsp::rusd_watch::Verdict::Stop(_)));
        }
        lines.push(format!("{}: kw tabloul {} (la {} ms): {}; ceasul termic: {}; {}", p, what, t_ms, dash_text(&d), verdict_text(v), age_text(age_ms)));
        Some(StepSample { dash: d, stop: matches!(v, nvidia_ga104::gsp::rusd_watch::Verdict::Stop(_)), verdict: verdict_text(v), age_ms })
    }

    /// The thermal watch on one reading: C-174 (`observe`, after `confirm_0x20`) or, with Adrian's key, P6-438 / C-197
    /// (`observe_c197`, Cyber-GPU `e967e32`). With C-197 the first reading of each stretch of 0x20 gets one screen line.
    fn observe(
        &mut self,
        p: &str,
        t_ms: u64,
        d: &nvidia_ga104::gsp::rusd::Dashboard,
        stamp: Option<u64>,
        journal: &mut Journal,
        lines: &mut Vec<String>,
    ) -> nvidia_ga104::gsp::rusd_watch::Verdict {
        if !self.c197 {
            return self.watch.observe(t_ms, d, stamp, journal);
        }
        let before = self.watch.c197_stretches;
        let v = self.watch.observe_c197(t_ms, d, stamp, journal);
        if self.watch.c197_stretches != before {
            lines.push(format!(
                "{}: kw 0x20 notat (C-197) la {} ms ({}, ceasul nucleului {}, motivele {}): {}",
                p,
                t_ms,
                d.temp_c().map_or_else(|| String::from("temperatura necitita"), |t| format!("{} grade C", t)),
                d.clk_graphics_mhz.map_or_else(|| String::from("necitit"), |x| format!("{} MHz", x)),
                d.reasons.map_or_else(|| String::from("necitite"), reasons_text),
                if matches!(v, nvidia_ga104::gsp::rusd_watch::Verdict::Stop(_)) { "OPRIRE (garda C-197 sau alt motiv)" } else { "lucrul continua" }
            ));
        }
        v
    }

    /// C-174 (Adrian, 3 dec 19:05; `cyber-gpu/docs/C-157_OS545.md` §2): the reading handed to the thermal watch. When
    /// the page shows 0x20 (thermal slow-down, software) as the only stop reason and the temperature is read and below
    /// 60 °C, the page is read again after 0.5 s and the watch decides on that second reading: it stops only if 0x20
    /// is still there (or the reasons cannot be read). 0x08 / 0x40 / 0x80, 0x20 at 60 °C or above (or with the
    /// temperature unread) and 85 °C stay an immediate stop; the watch and its limits are unchanged. Every 0x20 seen
    /// goes to the journal (temperature, second reading, decision) and to one screen line.
    #[allow(clippy::too_many_arguments)]
    fn confirm_0x20(
        &mut self,
        p: &str,
        d: nvidia_ga104::gsp::rusd::Dashboard,
        stamp: Option<u64>,
        t_ms: u64,
        wait: &mut dyn FnMut(&mut M, u64) -> u64,
        journal: &mut Journal,
        lines: &mut Vec<String>,
    ) -> (nvidia_ga104::gsp::rusd::Dashboard, Option<u64>, u64) {
        use nvidia_ga104::gsp::rusd::reason::SW_THERMAL_SLOWDOWN;
        use nvidia_ga104::gsp::{rusd as kd, rusd_watch as kw};
        let Some(r) = d.reasons.filter(|r| r & SW_THERMAL_SLOWDOWN != 0) else {
            return (d, stamp, t_ms);
        };
        if self.says_stop() {
            return (d, stamp, t_ms);
        }
        let temp = d.temp_c();
        journal.push(Event::Value { what: KW_0X20_TEMP, value: temp.map_or(u32::MAX, |t| t.max(0) as u32) });
        let head = format!(
            "{}: kw 0x20 vazut la {} ms ({}, motivele {})",
            p,
            t_ms,
            temp.map_or_else(|| String::from("temperatura necitita"), |t| format!("{} grade C", t)),
            reasons_text(r)
        );
        if !second_look_wanted(&d) {
            journal.push(Event::Value { what: KW_0X20_STOP, value: 1 });
            let why = if r & kw::STOP_REASONS != SW_THERMAL_SLOWDOWN {
                "impreuna cu 0x08 / 0x40 / 0x80"
            } else if temp.is_none() {
                "temperatura necitita"
            } else {
                "60 grade C sau peste"
            };
            lines.push(format!("{}: oprire imediata, fara a doua citire ({}; C-174)", head, why));
            return (d, stamp, t_ms);
        }
        let now_us = wait(&mut self.page, SECOND_LOOK_MS);
        let d2 = kd::read_dashboard(&mut self.page, journal);
        let stamp2 = kw::temp_stamp(&mut self.page);
        let t2 = now_us.saturating_sub(self.t0_us) / 1000;
        // Unreadable reasons on the second page = 0x20 not shown gone: keep the first reading's reasons (stop).
        let d2 = if d2.reasons.is_none() { nvidia_ga104::gsp::rusd::Dashboard { reasons: d.reasons, ..d2 } } else { d2 };
        let stays = d2.reasons.is_some_and(|x| x & SW_THERMAL_SLOWDOWN != 0);
        journal.push(Event::Value { what: KW_0X20_SECOND, value: d2.reasons.unwrap_or(u32::MAX) });
        journal.push(Event::Value { what: KW_0X20_STOP, value: u32::from(stays) });
        lines.push(format!(
            "{}: a doua citire dupa {} ms (la {} ms, {}; {}): motivele {} -> {} (C-174)",
            head,
            SECOND_LOOK_MS,
            t2,
            if stamp2.is_some() && stamp2 != stamp { "marca noua" } else { "marca neschimbata" },
            d2.temp_c().map_or_else(|| String::from("temperatura necitita"), |t| format!("{} grade C", t)),
            d2.reasons.map_or_else(|| String::from("necitite"), reasons_text),
            if stays { "0x20 ramane: oprire" } else { "0x20 a disparut: continua (ceasul termic decide pe a doua citire)" }
        ));
        (d2, stamp2, t2)
    }

    /// P6-303: the age (ms) of the value just read: 0 when the temperature mark changed since the previous reading
    /// (a new page), else the time since it changed; `None` when the mark was not read.
    fn age_of(&mut self, stamp: Option<u64>, t_ms: u64) -> Option<u64> {
        let s = stamp?;
        if self.mark != Some(s) {
            self.mark = Some(s);
            self.mark_since_ms = t_ms;
        }
        Some(t_ms.saturating_sub(self.mark_since_ms))
    }

    /// True when the last reading said "stop" (the max-speed request is then not sent).
    pub fn says_stop(&self) -> bool {
        matches!(self.last, Some(nvidia_ga104::gsp::rusd_watch::Verdict::Stop(_)))
    }
}

/// P6-192 (A4): one dashboard reading taken during a long job (#513's steps, the race).
#[derive(Clone, Debug)]
pub(super) struct StepSample {
    pub dash: nvidia_ga104::gsp::rusd::Dashboard,
    /// The thermal watch said "stop" (the job stops there).
    pub stop: bool,
    /// The watch's verdict, in words (P6-444: borrowed for the common verdicts, no heap block per step).
    pub verdict: Cow<'static, str>,
    /// P6-303: the age of the value (ms since the temperature mark changed; 0 = a new page), `None` = mark not read.
    pub age_ms: Option<u64>,
}

/// P6-303: the age of a reading in words (at the end of the per-step row and of the stop row).
pub(super) fn age_text(age_ms: Option<u64>) -> String {
    match age_ms {
        Some(0) => String::from("varsta valorii 0 ms (marca noua)"),
        Some(a) => format!("varsta valorii {} ms (marca neschimbata)", a),
        None => String::from("marca temperaturii necitita (varsta valorii necunoscuta)"),
    }
}

/// P6-192: the slow-down reasons by name (NVIDIA's `NV2080_CTRL_PERF_..._REASON` bits, `rusd::reason`).
pub(super) fn reasons_text(r: u32) -> String {
    use nvidia_ga104::gsp::rusd::reason as rr;
    const NAMES: [(u32, &str); 9] = [
        (rr::GPU_IDLE, "repaus"),
        (rr::APPLICATION_CLOCK_SETTING, "ceas fixat de aplicatie"),
        (rr::SW_POWER_CAP, "plafonul de putere"),
        (rr::HW_SLOWDOWN, "incetinire hardware"),
        (rr::SYNC_BOOST, "sync boost"),
        (rr::SW_THERMAL_SLOWDOWN, "incetinire termica (software)"),
        (rr::HW_THERMAL_SLOWDOWN, "incetinire termica (hardware, de urgenta)"),
        (rr::HW_POWER_BRAKES_SLOWDOWN, "franele de putere"),
        (rr::DISPLAY_CLOCK_SETTING, "ceasul ecranului"),
    ];
    if r == 0 {
        return String::from("niciunul");
    }
    let mut v: Vec<String> = NAMES.iter().filter(|(b, _)| r & b != 0).map(|(_, n)| String::from(*n)).collect();
    let known = NAMES.iter().fold(0u32, |a, (b, _)| a | b);
    if r & !known != 0 {
        v.push(format!("alti biti {:#x}", r & !known));
    }
    format!("{:#x} = {}", r, v.join(", "))
}

/// P6-192: a dashboard in one line (every field; "necitit" when the section was not read).
pub(super) fn dash_text(d: &nvidia_ga104::gsp::rusd::Dashboard) -> String {
    let n = || String::from("necitit");
    format!(
        "ceasul nucleului {}, memoria {}, stare {}, incarcarea nucleului {} / memoriei {}, puterea {} din limita {}, motivele incetinirii {}, temperatura {}",
        d.clk_graphics_mhz.map_or_else(n, |x| format!("{} MHz", x)),
        d.clk_memory_mhz.map_or_else(n, |x| format!("{} MHz", x)),
        d.pstate().map_or_else(n, pstate_text),
        d.load_gpu.map_or_else(n, |x| format!("{} %", x)),
        d.load_mem.map_or_else(n, |x| format!("{} %", x)),
        d.avg_power_mw.map_or_else(n, |x| format!("{}.{} W", x / 1000, (x % 1000) / 100)),
        d.power_limit_mw.map_or_else(n, |x| format!("{} W", x / 1000)),
        d.reasons.map_or_else(n, reasons_text),
        d.temp_c().map_or_else(n, |c| format!("{} grade C", c)),
    )
}

/// P6-300 (the command centre, 1 dec 13:27): the dashboard at a thermal-watch stop, temperature and power first (the
/// first 0x20 stop of the 13:03 cycle came without them in the report: 52 °C, 153 W were only in the stick journal).
pub(super) fn stop_text(d: &nvidia_ga104::gsp::rusd::Dashboard) -> String {
    let n = || String::from("necitit");
    format!(
        "temperatura {}, puterea {} din limita {}, ceasul nucleului {}, memoria {}, motivele incetinirii {}",
        d.temp_c().map_or_else(n, |c| format!("{} grade C", c)),
        d.avg_power_mw.map_or_else(n, |x| format!("{}.{} W", x / 1000, (x % 1000) / 100)),
        d.power_limit_mw.map_or_else(n, |x| format!("{} W", x / 1000)),
        d.clk_graphics_mhz.map_or_else(n, |x| format!("{} MHz", x)),
        d.clk_memory_mhz.map_or_else(n, |x| format!("{} MHz", x)),
        d.reasons.map_or_else(n, reasons_text),
    )
}

/// P6-300: the line of a step / race stop by the thermal watch, with the dashboard read at that moment.
pub(super) fn stop_line(where_: &str, s: &StepSample) -> String {
    format!("ceasul termic {}: {}; tabloul la oprire: {}, {}", where_, s.verdict, stop_text(&s.dash), age_text(s.age_ms))
}

/// P6-321 (Cyber-GPU, note C-157_OS561 proposal): after a thermal-watch stop, the numbers of the steps already measured
/// (os-561: the stop came after the last step and the report had no step time). Information only: the verdict stays
/// "NU A TERMINAT". `after` = the step the watch stopped after, `total` = the steps asked for.
#[allow(clippy::too_many_arguments)]
pub(super) fn stopped_steps_line(
    p: &str, tag: &str, after: usize, total: usize, measured: usize, board_us: u64, tok_s: u64, host_us: u64, full_tok_s: u64, first: f32,
    last: f32,
) -> String {
    format!(
        "{}: kronos --gpu: {}: cifrele pasilor masurati inainte de oprire ({} din {} pasi; ceasul termic a oprit dupa {}): timpul pe pas (median) placa {} us = {} simboluri/s, pasul intreg {} us = {} simboluri/s; pierderea la pornire {:.4}, la ultimul pas masurat {:.4} (doar informativ, proba ramane NU A TERMINAT)",
        p,
        tag,
        measured,
        total,
        if after >= total { String::from("ultimul pas") } else { format!("pasul {}", after) },
        board_us,
        tok_s,
        host_us,
        full_tok_s,
        first,
        last
    )
}

/// P6-192: median, min and max of the values read (`None` when none was read).
fn spread(mut v: Vec<u32>) -> Option<(u32, u32, u32)> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some((v[v.len() / 2], v[0], v[v.len() - 1]))
}

/// P6-192 (A4): the summary of the readings taken during `what` (one line + `kt` key rows for the center's tables).
/// The RTX 3070 Ti's boost clock (NVIDIA's public sheet) is 1 770 MHz: a median well under it while the board works is
/// the "common brake" Cyber-GPU suspected after os-410.
pub(super) fn dash_summary(p: &str, what: &str, key: &str, samples: &[StepSample]) -> Vec<String> {
    let mut out = Vec::new();
    if samples.is_empty() {
        out.push(format!("{}: kw tabloul {}: nicio citire (tabloul nu era pornit: `--tablou-viteza` in lista)", p, what));
        return out;
    }
    let col = |f: fn(&nvidia_ga104::gsp::rusd::Dashboard) -> Option<u32>| spread(samples.iter().filter_map(|s| f(&s.dash)).collect());
    let clk = col(|d| d.clk_graphics_mhz);
    let mem = col(|d| d.clk_memory_mhz);
    let load = col(|d| d.load_gpu);
    let pw = col(|d| d.avg_power_mw);
    let temp = col(|d| d.temp_c().map(|c| c.max(0) as u32));
    let limit = samples.iter().filter_map(|s| s.dash.power_limit_mw).max();
    let mut states: Vec<(String, u32)> = Vec::new();
    for s in samples {
        let t = s.dash.pstate().map_or_else(|| String::from("necitita"), pstate_text);
        match states.iter_mut().find(|(n, _)| *n == t) {
            Some((_, c)) => *c += 1,
            None => states.push((t, 1)),
        }
    }
    let reasons = samples.iter().filter_map(|s| s.dash.reasons).fold(0u32, |a, r| a | r);
    let any_reason = samples.iter().any(|s| s.dash.reasons.is_some());
    let mm = |x: Option<(u32, u32, u32)>, unit: &str| x.map_or_else(|| String::from("necitit"), |(m, a, b)| format!("{} {} ({}..{})", m, unit, a, b));
    let watts = pw.map_or_else(
        || String::from("necitita"),
        |(m, a, b)| format!("{}.{} W ({}.{}..{}.{})", m / 1000, (m % 1000) / 100, a / 1000, (a % 1000) / 100, b / 1000, (b % 1000) / 100),
    );
    out.push(format!(
        "{}: kw tabloul {} (rezumat, {} citiri, mediana (min..max)): ceasul nucleului {}, memoria {}, incarcarea nucleului {}, puterea {}{}, stari {}, motivele incetinirii vazute {}, temperatura {}{}",
        p,
        what,
        samples.len(),
        mm(clk, "MHz"),
        mm(mem, "MHz"),
        mm(load, "%"),
        watts,
        limit.map_or_else(String::new, |l| format!(" din limita {} W", l / 1000)),
        states.iter().map(|(n, c)| format!("{} x{}", n, c)).collect::<Vec<_>>().join(", "),
        if any_reason { reasons_text(reasons) } else { String::from("necitite") },
        mm(temp, "grade C"),
        if samples.iter().any(|s| s.stop) { "; CEASUL TERMIC A SPUS OPRIRE" } else { "" }
    ));
    if let Some((m, _, _)) = clk {
        out.push(format!(
            "{}: kw tabloul {}: ceasul nucleului median {} MHz = {} la mie din ceasul de boost al RTX 3070 Ti (1 770 MHz, fisa publica NVIDIA)",
            p,
            what,
            m,
            m as u64 * 1000 / 1770
        ));
    }
    let kt = |n: &str, v: Option<u32>| format!("kt {} {} {}", key, n, v.map_or_else(|| String::from("-"), |x| format!("{}", x)));
    out.push(kt("citiri", Some(samples.len() as u32)));
    out.push(kt("ceasul nucleului median MHz", clk.map(|x| x.0)));
    out.push(kt("ceasul memoriei median MHz", mem.map(|x| x.0)));
    out.push(kt("incarcarea nucleului mediana %", load.map(|x| x.0)));
    out.push(kt("puterea mediana mW", pw.map(|x| x.0)));
    out.push(kt("puterea maxima mW", pw.map(|x| x.2)));
    out.push(kt("temperatura maxima C", temp.map(|x| x.2)));
    out.push(kt("motivele incetinirii (sau pe biti)", any_reason.then_some(reasons)));
    // P6-303: how many readings saw a new page (the others repeat an older value of the ~0.5 s page).
    let ages: Vec<u32> = samples.iter().filter_map(|s| s.age_ms.map(|a| a.min(u32::MAX as u64) as u32)).collect();
    let fresh = ages.iter().filter(|a| **a == 0).count() as u32;
    let unread = samples.len() - ages.len();
    let age = spread(ages);
    out.push(format!(
        "{}: kw tabloul {}: {} din {} citiri cu marca noua, varsta valorii mediana {}{}",
        p,
        what,
        fresh,
        samples.len(),
        age.map_or_else(|| String::from("necitita"), |(m, _, b)| format!("{} ms (max {} ms)", m, b)),
        if unread > 0 { format!(", {} citiri fara marca", unread) } else { String::new() }
    ));
    out.push(kt("citiri cu marca noua", Some(fresh)));
    out.push(kt("varsta valorii mediana ms", age.map(|x| x.0)));
    out
}

/// P6-192: self-test of the summary (median, the names of the reasons, the per-mille of the boost clock).
pub(super) fn dash_summary_self_test() -> bool {
    let d = |clk: u32, pw: u32, r: u32| StepSample {
        dash: nvidia_ga104::gsp::rusd::Dashboard {
            temp_x256: Some(60 * 256),
            clk_graphics_mhz: Some(clk),
            clk_memory_mhz: Some(9501),
            pstate_mask: Some(1),
            load_gpu: Some(99),
            load_mem: Some(40),
            reasons: Some(r),
            avg_power_mw: Some(pw),
            power_limit_mw: Some(290_000),
            sections: 0x7f,
            busy: 0,
        },
        stop: false,
        verdict: Cow::Borrowed("continua"),
        age_ms: Some(0),
    };
    let s = [d(1500, 200_000, 0x4), StepSample { age_ms: Some(108), ..d(1770, 250_000, 0) }, StepSample { age_ms: Some(216), ..d(1600, 220_000, 0) }];
    let l = dash_summary("t", "x", "k", &s);
    l[0].contains("ceasul nucleului 1600 MHz (1500..1770)")
        && l[0].contains("puterea 220.0 W (200.0..250.0) din limita 290 W")
        && l[0].contains("stari P0 x3")
        && l[0].contains("0x4 = plafonul de putere")
        && l[1].contains("903 la mie")
        && l.iter().any(|x| x == "kt k puterea maxima mW 250000")
        // P6-303: one of three readings saw a new page; median age 108 ms.
        && l.iter().any(|x| x == "t: kw tabloul x: 1 din 3 citiri cu marca noua, varsta valorii mediana 108 ms (max 216 ms)")
        && l.iter().any(|x| x == "kt k citiri cu marca noua 1")
        && age_text(None).starts_with("marca temperaturii necitita")
        && reasons_text(0x201) == "0x201 = repaus, alti biti 0x200"
        // P6-245: the stop of the 01:44 cycle (0x20) by name.
        && verdict_text(nvidia_ga104::gsp::rusd_watch::Verdict::Stop(nvidia_ga104::gsp::rusd_watch::StopReason::Slowdown(0x20)))
            == "OPRIRE: incetinire termica / de urgenta (motive 0x20 = incetinire termica (software))"
        && dash_summary("t", "x", "k", &[]).len() == 1
        // P6-321: the measured steps' numbers after a thermal stop (after the last step / after step 3 of 6).
        && stopped_steps_line("t", "k", 6, 6, 6, 77_900, 40_000, 80_100, 38_900, 10.107, 1.9418)
            == "t: kronos --gpu: k: cifrele pasilor masurati inainte de oprire (6 din 6 pasi; ceasul termic a oprit dupa ultimul pas): timpul pe pas (median) placa 77900 us = 40000 simboluri/s, pasul intreg 80100 us = 38900 simboluri/s; pierderea la pornire 10.1070, la ultimul pas masurat 1.9418 (doar informativ, proba ramane NU A TERMINAT)"
        && stopped_steps_line("t", "k", 3, 6, 3, 1, 2, 3, 4, 0.0, 0.0).contains("(3 din 6 pasi; ceasul termic a oprit dupa pasul 3)")
        // P6-300: the stop line carries the temperature and the power read at the stop.
        && stop_line("dupa pasul 9", &StepSample { verdict: Cow::Borrowed("OPRIRE: x"), stop: true, ..d(1935, 153_000, 0x24) })
            == "ceasul termic dupa pasul 9: OPRIRE: x; tabloul la oprire: temperatura 60 grade C, puterea 153.0 W din limita 290 W, ceasul nucleului 1935 MHz, memoria 9501 MHz, motivele incetinirii 0x24 = plafonul de putere, incetinire termica (software), varsta valorii 0 ms (marca noua)"
}

/// P6-251 (C-157, PREDARE Cyber-GPU P2zzm, `b0810e3`): the duration (s) of the cycle's max-speed request asked by the
/// list (`--viteza-1800`); 0 = the library's default plan (600 s). Set by `ciclu` with `BOOST_IN_CYCLE`, cleared after.
pub static BOOST_DURATION_S: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// P6-251: the plan of the cycle's max-speed request — the default one, held longer only when the list asked for it
/// (the same plan for `boost_begin` and `boost_end`, so the clear and the window use the same duration).
pub(super) fn cycle_boost_plan() -> nvidia_ga104::gsp::perf::BoostPlan {
    boost_plan_for(BOOST_DURATION_S.load(core::sync::atomic::Ordering::SeqCst))
}

/// P6-251: the pure part: `0` keeps the default duration, anything else replaces it (at most `BOOST_DURATION_MAX_S` = 3 600 s, P2zzl).
fn boost_plan_for(duration_s: u32) -> nvidia_ga104::gsp::perf::BoostPlan {
    use nvidia_ga104::gsp::perf::BoostPlan;
    let p = BoostPlan { enabled: true, ..BoostPlan::default() };
    if duration_s == 0 { p } else { BoostPlan { duration_s: duration_s.min(nvidia_ga104::gsp::perf::BOOST_DURATION_MAX_S), ..p } }
}

/// P6-250 (C-157 P2zzl, after os-485: the request accepted at 114.3 s, the chain 1 611 s, the board in P8 at the end):
/// the OS clock (µs) when the cycle's max-speed request was accepted, and its plan. `None` outside the cycle or when the
/// request was refused / not sent: then no time is judged against a window.
static SPEED_WINDOW: crate::sched::Mutex<Option<(u64, nvidia_ga104::gsp::perf::BoostPlan)>> = crate::sched::Mutex::new(None);
/// P6-250: how many timed sets ended after the window (counted by [`speed_window_line`], read by [`speed_window_summary`]).
static SPEED_OUTSIDE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// P6-250: the journal note of a timed set that ended after the window (one per set).
pub(super) const KS_OUTSIDE_NOTE: &str = "ks timpi masurati in afara ferestrei de viteza maxima (cererea expirata)";
/// P6-250: the journal values of the summary at the end of the chain.
const KS_CHAIN_S: &str = "ks lantul dupa cererea de viteza maxima s";
const KS_OUTSIDE_SETS: &str = "ks seturi de timpi in afara ferestrei de viteza maxima";

fn speed_window_mark(at_us: u64, plan: nvidia_ga104::gsp::perf::BoostPlan) {
    let mut w = SPEED_WINDOW.lock();
    // P6-291 (C-170 U1 a): a request sent again inside the chain (`--viteza-513`) moves the window but keeps the count
    // of the timed sets that already fell outside the first one (the summary at the end counts them all).
    if w.is_none() {
        SPEED_OUTSIDE.store(0, core::sync::atomic::Ordering::Relaxed);
    }
    *w = Some((at_us, plan));
}

/// P6-291 (SIMULARE): the window of a request the model accepted (`gpu viteza-pas-sim on`), with the cycle's plan.
#[cfg(feature = "test-gpu-sim")]
pub(super) fn speed_window_mark_model(at_us: u64) {
    speed_window_mark(at_us, cycle_boost_plan());
}

/// P6-291 (SIMULARE): the model's window forgotten after #513's steps (outside the cycle there is no `boost_end`).
#[cfg(feature = "test-gpu-sim")]
pub(super) fn speed_window_forget() {
    *SPEED_WINDOW.lock() = None;
    SPEED_OUTSIDE.store(0, core::sync::atomic::Ordering::Relaxed);
}

/// P6-250: the pure judgement — `Some((from_ms, to_ms))` (since the accepted request) when the piece of work that ran
/// between `t0_us` and `t1_us` does NOT end inside the window (`BoostPlan::covers_ms`, cyber-gpu `310cbfb`).
fn window_outside(accepted_us: u64, plan: &nvidia_ga104::gsp::perf::BoostPlan, t0_us: u64, t1_us: u64) -> Option<(u64, u64)> {
    let from = t0_us.saturating_sub(accepted_us) / 1000;
    let run = t1_us.saturating_sub(t0_us) / 1000;
    (!plan.covers_ms(from, run)).then_some((from, from.saturating_add(run)))
}

/// P6-250 (C-157 P2zzl point 2): a line (and a journal note) when a timed set — `what` — that ran between `t0_us` and
/// `t1_us` ended after the cycle's max-speed request had expired: its bits are judged as always, its times are not times
/// at full speed. `None` when there is no accepted request (outside the cycle, SIMULARE) or the set ended inside it.
pub(super) fn speed_window_line(p: &str, what: &str, t0_us: u64, t1_us: u64, journal: &mut Journal) -> Option<String> {
    let (at, plan) = (*SPEED_WINDOW.lock())?;
    let (from, to) = window_outside(at, &plan, t0_us, t1_us)?;
    SPEED_OUTSIDE.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    journal.push(Event::Note(KS_OUTSIDE_NOTE));
    Some(format!(
        "{}: ks: IN AFARA FERESTREI DE VITEZA: {} a rulat intre secundele {},{} si {},{} de la cererea acceptata, cererea tine {} s; timpii de aici NU sunt la viteza maxima (bitii se judeca la fel)",
        p,
        what,
        from / 1000,
        (from % 1000) / 100,
        to / 1000,
        (to % 1000) / 100,
        plan.duration_s
    ))
}

/// P6-250: at the end of the chain (`boost_end`): how long the chain ran after the accepted request, against the
/// window, and how many timed sets fell outside it. The window is then forgotten.
fn speed_window_summary(p: &str, now_us: u64, journal: &mut Journal) -> Option<String> {
    let (at, plan) = SPEED_WINDOW.lock().take()?;
    let after_s = now_us.saturating_sub(at) / 1_000_000;
    let n = SPEED_OUTSIDE.swap(0, core::sync::atomic::Ordering::Relaxed);
    journal.push(Event::Value { what: KS_CHAIN_S, value: after_s.min(u32::MAX as u64) as u32 });
    journal.push(Event::Value { what: KS_OUTSIDE_SETS, value: n });
    Some(format!(
        "{}: ks: fereastra de viteza maxima: lantul a mai rulat {} s dupa cererea acceptata (cererea tine {} s): {}; seturi de timpi in afara ferestrei: {}",
        p,
        after_s,
        plan.duration_s,
        if after_s <= u64::from(plan.duration_s) { "IN fereastra" } else { "IESIT din fereastra (ce s-a masurat dupa nu e la viteza maxima)" },
        n
    ))
}

/// P6-250: self-test of the window on os-485's own numbers (requested at 114.3 s of the journal; v5@64k dX at 677.6 s
/// inside, v6 dX at 722.9 s outside; the 600 s plan; a 1 800 s plan covers the whole 1 611 s chain).
pub(super) fn speed_window_self_test() -> bool {
    use nvidia_ga104::gsp::perf::BoostPlan;
    let p = BoostPlan { enabled: true, ..BoostPlan::default() };
    let long = BoostPlan { duration_s: 1800, ..p };
    let at = 114_300_000u64;
    p.duration_s == 600
        && window_outside(at, &p, 677_600_000, 682_200_000).is_none()
        && window_outside(at, &p, 722_900_000, 727_900_000) == Some((608_600, 613_600))
        && window_outside(at, &p, 848_000_000, 1_532_000_000).is_some()
        && window_outside(at, &long, 848_000_000, 1_611_000_000).is_none()
        && window_outside(at, &BoostPlan::default(), at, at + 1000).is_some()
        && window_outside(at, &p, 0, 0).is_none()
        // P6-251 (P2zzm): the plan the list asks with `--viteza-1800`, and the default kept without it.
        && boost_plan_for(0) == p
        && boost_plan_for(1800) == long
        && boost_plan_for(9999).duration_s == 3600
        // os-486: the request accepted at 114.9 s, the first dW at ~804 s, the probe done at ~1 150 s: outside 600, inside 1 800.
        && window_outside(114_900_000, &p, 804_000_000, 1_150_000_000).is_some()
        && window_outside(114_900_000, &long, 804_000_000, 1_150_000_000).is_none()
}

/// P6-288 (centrul de comanda, 30 nov 04:35: "how many of the #513 steps are inside the speed window"): the journal value.
pub(super) const KT_513_STEPS_IN_WINDOW: &str = "kt pas-513 pasi in fereastra de viteza maxima";
/// P6-288: the journal value of the steps that ended after the window.
pub(super) const KT_513_STEPS_OUTSIDE: &str = "kt pas-513 pasi in afara ferestrei de viteza maxima";

/// P6-288: the pure count — of the steps that ran from `t0_us` and ended at `ends_us` (each step starts where the one
/// before ended), how many ended inside the window accepted at `accepted_us`: `(inside, outside)`.
fn steps_in_window(accepted_us: u64, plan: &nvidia_ga104::gsp::perf::BoostPlan, t0_us: u64, ends_us: &[u64]) -> (u32, u32) {
    let (mut inside, mut outside, mut start) = (0u32, 0u32, t0_us);
    for &end in ends_us {
        // P6-291: a step that ended before the (renewed) request was accepted is not inside its window.
        if end > accepted_us && window_outside(accepted_us, plan, start, end).is_none() { inside += 1 } else { outside += 1 }
        start = end;
    }
    (inside, outside)
}

/// P6-288: one line (and two journal values) — how many #513 steps ended inside the cycle's max-speed window, and the
/// second (since the request) at which the first step outside ended. `None` without an accepted request (SIMULARE).
pub(super) fn speed_window_steps_line(p: &str, what: &str, t0_us: u64, ends_us: &[u64], journal: &mut Journal) -> Option<String> {
    let (at, plan) = (*SPEED_WINDOW.lock())?;
    let (inside, outside) = steps_in_window(at, &plan, t0_us, ends_us);
    journal.push(Event::Value { what: KT_513_STEPS_IN_WINDOW, value: inside });
    journal.push(Event::Value { what: KT_513_STEPS_OUTSIDE, value: outside });
    let last_s = ends_us.last().map_or(0, |e| e.saturating_sub(at) / 1_000_000);
    Some(format!(
        "{}: kt {} pasi in fereastra de viteza maxima {} din {} (cererea tine {} s; ultimul pas s-a terminat la {} s dupa cerere){}",
        p,
        what,
        inside,
        inside + outside,
        plan.duration_s,
        last_s,
        if outside == 0 { "" } else { "; pasii din afara NU sunt la viteza maxima (cu --viteza-1800 cererea tine 1 800 s)" }
    ))
}

/// P6-288: self-test of the step count — the 600 s plan accepted at 100 s (the window ends at 700 s): 10 steps of
/// 110 ms from 690 s all end inside; the same 10 steps from 699,5 s: 4 inside (699,61 … 699,94 s), 6 outside; with the
/// 1 800 s plan all 10 inside.
pub(super) fn speed_window_steps_self_test() -> bool {
    use nvidia_ga104::gsp::perf::BoostPlan;
    let p = BoostPlan { enabled: true, ..BoostPlan::default() };
    let long = BoostPlan { duration_s: 1800, ..p };
    let at = 100_000_000u64;
    let ends = |t0: u64| (1..=10u64).map(|k| t0 + k * 110_000).collect::<Vec<_>>();
    let a = ends(690_000_000);
    let b = ends(699_500_000);
    steps_in_window(at, &p, 690_000_000, &a) == (10, 0)
        && steps_in_window(at, &p, 699_500_000, &b) == (4, 6)
        && steps_in_window(at, &long, 699_500_000, &b) == (10, 0)
        && steps_in_window(at, &p, 0, &[]) == (0, 0)
        // P6-291: the request renewed at 100 s after 5 steps that ended at 99,5 … 99,9 s: those 5 outside, the next 5 inside.
        && steps_in_window(at, &p, 99_400_000, &(1..=10u64).map(|k| 99_400_000 + k * 110_000).collect::<Vec<_>>()) == (5, 5)
}

/// P6-142: what the dashboard says the max-speed request did (`compare_boost`, `kw viteza maxima` rows + one line).
pub(super) fn boost_seen_line(
    p: &str,
    before: &nvidia_ga104::gsp::rusd::Dashboard,
    after: &nvidia_ga104::gsp::rusd::Dashboard,
    journal: &mut Journal,
) -> String {
    use nvidia_ga104::gsp::rusd_watch::{self as kw, BoostSeen};
    let seen = kw::compare_boost(before, after, journal);
    let ps = |d: &nvidia_ga104::gsp::rusd::Dashboard| d.pstate().map_or_else(|| String::from("-"), pstate_text);
    let clk = |d: &nvidia_ga104::gsp::rusd::Dashboard| d.clk_graphics_mhz.map_or_else(|| String::from("-"), |x| format!("{}", x));
    format!(
        "{}: kw viteza maxima vazuta pe tablou: {} (starea {} -> {}, ceasul nucleului {} -> {} MHz)",
        p,
        match seen {
            BoostSeen::Raised => "URCATA",
            BoostSeen::AlreadyUp => "era deja sus (P0 inainte)",
            BoostSeen::NoEffect => "FARA EFECT",
            BoostSeen::Unknown => "necunoscut (starea sau ceasul necitite)",
        },
        ps(before),
        ps(after),
        clk(before),
        clk(after)
    )
}

/// P6-142: the thermal watch's summary (`kw ceas termic rezumat` rows + one line).
pub(super) fn watch_summary_line(p: &str, w: &nvidia_ga104::gsp::rusd_watch::Watch, journal: &mut Journal) -> String {
    w.summary(journal);
    format!(
        "{}: kw ceas termic rezumat: {} citiri, temperatura {}..{} grade C, puterea maxima {}, citiri cu tabloul neschimbat {}{}{}",
        p,
        w.reads,
        w.temp_min.map_or_else(|| String::from("-"), |t| format!("{}", t)),
        w.temp_max.map_or_else(|| String::from("-"), |t| format!("{}", t)),
        w.power_max_mw.map_or_else(|| String::from("-"), |x| format!("{} mW", x)),
        w.silent_reads,
        // P6-438: the C-197 stretches (only when the rule noted some 0x20).
        if w.c197_stretches == 0 {
            String::new()
        } else {
            format!(
                "; 0x20 notat (C-197): {} intinderi, {} ms in total, cea mai lunga {} ms, ceasul minim {}",
                w.c197_stretches,
                w.c197_ms_total,
                w.c197_ms_longest,
                w.c197_clock_min_permille.map_or_else(|| String::from("necitit"), |x| format!("{} la mie din maximul fara 0x20", x))
            )
        },
        // P6-245 (Cyber-GPU P2zzf): the stop with the highest temperature read.
        w.stopped().map_or_else(String::new, |r| format!(
            "; oprirea ceasului: {}, temperatura cea mai mare citita {}",
            verdict_text(nvidia_ga104::gsp::rusd_watch::Verdict::Stop(r)),
            w.temp_max.map_or_else(|| String::from("necitita"), |t| format!("{} grade C", t))
        ))
    )
}

/// P6-91/P6-92: the I9 choice of `gpu lant --i9 ...`. `Default` = what os-302/os-303 sent without the option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum I9Choice {
    /// The `open_compute_group` + `open_work_channel_with` path (os-302 default, C-125 V2/V3).
    Opts(I9Options),
    /// C-133: `open_work_channel_c133` (one PROMOTE_CTX PA+VA before the compute object).
    C133,
    /// C-135: `open_work_channel_c135` (form B directly; N without error notifier, then F with a fixed ChID).
    C135,
}

impl Default for I9Choice {
    fn default() -> Self {
        I9Choice::Opts(I9Options::OS_302)
    }
}

/// P6-91 (C-125) / P6-92 (C-133) / P6-93 (C-135): `--i9 c125|c133|c135` from the shell; anything else is refused before the `DA`.
pub fn i9_option(v: &str) -> Option<I9Choice> {
    match v {
        "c125" => Some(I9Choice::Opts(I9Options::C125)),
        "c133" => Some(I9Choice::C133),
        "c135" => Some(I9Choice::C135),
        "os302" => Some(I9Choice::Opts(I9Options::OS_302)),
        _ => None,
    }
}

/// P6-91 (C-125) / P6-92 (C-133): the I9 option on the screen (before `DA`) and in the result lines.
pub fn i9_line(c: I9Choice) -> String {
    let o = match c {
        I9Choice::C135 => {
            return String::from(
                "optiune I9: c135 (C-135, SIMULARE testata; pe placa doar cu Adrian) - direct forma B; N: canal fara notificator de erori; F (doar daca jetonul lui N e refuzat): canal cu id ales de noi + jeton calculat",
            )
        }
        I9Choice::C133 => {
            return String::from(
                "optiune I9: c133 (C-133, SIMULARE testata; pe placa doar cu Adrian) - PROMOTE_CTX intr-un singur mesaj PA+VA inaintea obiectului compute (A: MAIN+PM+PATCH; B doar daca A e refuzat)",
            )
        }
        I9Choice::Opts(o) => o,
    };
    if o == I9Options::OS_302 {
        String::from("optiune I9: implicita (ca os-302)")
    } else {
        format!(
            "optiune I9: c125 (C-125, SIMULARE testata; pe placa doar cu Adrian) - V2 buffere de context privilegiate: {}, V3 lista bufferelor de la RM in jurnal: {}",
            if o.privileged_ctx { "da" } else { "nu" },
            if o.ctx_buffer_info { "da" } else { "nu" }
        )
    }
}

/// P6-91: one screen line from the I9 report (the details are in the journal rows `i9 ...`).
fn i9_report_line(r: &I9Report) -> String {
    use nvidia_ga104::gsp::user_space::CtxInfoAnswer;
    let v3 = match &r.ctx_info {
        CtxInfoAnswer::NotAsked => String::from("V3 neintrebat"),
        CtxInfoAnswer::Listed(l) => format!("V3 lista RM: {} buffere", l.len()),
        CtxInfoAnswer::Refused(c) => format!("V3 refuzat de RM: {:#x}", c),
    };
    format!(
        "I9 c125: optiuni {} (b0 V2, b1 V3); {}; {} buffere de context promovate (detalii: randurile i9 din jurnal)",
        r.options.bits(),
        v3,
        r.ctx_bufs.len()
    )
}

/// P6-92 (C-133): one screen line from the C-133 report (the details are in the journal rows `i9 c133 ...`).
fn c133_report_line(r: &C133Report) -> String {
    let passed = match r.passed {
        Some(v) => format!("reusita: {:?}", v),
        None => String::from("nicio varianta reusita"),
    };
    let refusals: Vec<String> = r
        .tries
        .iter()
        .filter_map(|t| t.refusal.map(|c| format!("{:?} refuzat dupa pasul {} cu {:#x}", t.variant, t.stage as u32, c)))
        .collect();
    format!(
        "I9 c133: {} incercari; {}{}{} (detalii: randurile i9 c133 din jurnal)",
        r.tries.len(),
        passed,
        if refusals.is_empty() { "" } else { "; " },
        refusals.join("; ")
    )
}

/// P6-93 (C-135): one screen line from the C-135 report (the details are in the journal rows `i9 c135 ...`).
fn c135_report_line(r: &C135Report) -> String {
    use nvidia_ga104::gsp::user_space::C135Token;
    let passed = match r.passed {
        Some(v) => format!("reusita: {:?}", v),
        None => String::from("nicio varianta reusita"),
    };
    let details: Vec<String> = r
        .tries
        .iter()
        .filter_map(|t| {
            let tok = match t.token {
                C135Token::Refused { status, .. } => Some(format!("{:?}: jeton refuzat cu {:#x}", t.variant, status)),
                _ => None,
            };
            let refusal = t.refusal.map(|c| format!("{:?} refuzat dupa pasul {} cu {:#x}", t.variant, t.stage as u32, c));
            match (tok, refusal) {
                (Some(a), Some(b)) => Some(format!("{}; {}", a, b)),
                (a, b) => a.or(b),
            }
        })
        .collect();
    format!(
        "I9 c135: {} incercari; {}{}{} (detalii: randurile i9 c135 din jurnal)",
        r.tries.len(),
        passed,
        if details.is_empty() { "" } else { "; " },
        details.join("; ")
    )
}
