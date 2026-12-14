//! P6-465 (C-197, the centre's note of 14 Dec 07:40; PREDARE Cyber-GPU `31c1349`, note `C-197_scurgerea_513.md`): the
//! night 13→14 saw the heap of a long #513 run grow ~75 MiB per 20 000 steps (3 932 bytes per step) while the step went
//! from 71 to 379 ms. Most of it was the step profile of `nvidia-ga104` (one heap block of `launches × 8` bytes per
//! step), fixed at Cyber-GPU in `31c1349` (at most 2 048 steps kept, in one block reserved at the first step). The rest
//! was ours: the series `train_513_resident` keeps one entry per step (~0,45 KiB per step), grown by doubling while the
//! steps run. Here they are reserved once, before the steps, so the heap stays flat during a run; and `probe` is the
//! QEMU check the centre asked for (50 000 steps: heap flat, free-list walk per step not growing), with the real
//! profile type and the real series types.

#[cfg(feature = "test-mem")]
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::size_of;

use super::gpu_golden::StepSample;

/// The per-step series of `train_513_resident`, borrowed for the reservation.
pub(super) struct Series<'a> {
    pub board_ns: &'a mut Vec<u64>,
    pub host_us: &'a mut Vec<u64>,
    pub step_ends: &'a mut Vec<u64>,
    /// These two carry the steps before a checkpoint when a run resumes: room for `steps` more.
    pub losses: &'a mut Vec<f32>,
    pub norms: &'a mut Vec<f32>,
    pub step_dash: &'a mut Vec<StepSample>,
    pub load_dash: &'a mut Vec<StepSample>,
    pub outside: &'a mut [Vec<u64>; 4],
    pub cpu_steps: &'a mut Vec<[u64; 9]>,
    /// Only when the F7 programs are named (otherwise nothing is pushed: no room taken).
    pub fa_step_ns: Option<&'a mut Vec<[u64; 4]>>,
}

/// Bytes one step takes in the series (with or without the F7 row).
pub(super) const fn bytes_per_step(fa: bool) -> usize {
    3 * size_of::<u64>() + 2 * size_of::<f32>() + 2 * size_of::<StepSample>() + 4 * size_of::<u64>()
        + size_of::<[u64; 9]>()
        + if fa { size_of::<[u64; 4]>() } else { 0 }
}

fn room<T>(v: &mut Vec<T>, steps: usize, got: &mut usize) -> bool {
    let cap0 = v.capacity();
    let ok = v.try_reserve_exact(steps).is_ok();
    *got += v.capacity().saturating_sub(cap0) * size_of::<T>();
    ok
}

/// Room for `steps` more entries in every series, taken now (before the steps). Returns the bytes taken; `Err` = the
/// heap refused one series (bytes taken until then): the run goes on as before, those series grow while it runs.
pub(super) fn reserve(s: Series<'_>, steps: usize) -> Result<usize, usize> {
    let mut got = 0usize;
    let mut ok = room(s.board_ns, steps, &mut got)
        && room(s.host_us, steps, &mut got)
        && room(s.step_ends, steps, &mut got)
        && room(s.losses, steps, &mut got)
        && room(s.norms, steps, &mut got)
        && room(s.step_dash, steps, &mut got)
        && room(s.load_dash, steps, &mut got)
        && room(s.cpu_steps, steps, &mut got);
    for o in s.outside.iter_mut() {
        ok = ok && room(o, steps, &mut got);
    }
    if let Some(f) = s.fa_step_ns {
        ok = ok && room(f, steps, &mut got);
    }
    if ok { Ok(got) } else { Err(got) }
}

/// What `probe` measured (only in the test build of the `memorie` scenario).
#[cfg(feature = "test-mem")]
pub struct Probe {
    pub steps: usize,
    pub launches: usize,
    /// Bytes in use before anything, after step 1 (series reserved, profile block taken), after the last step.
    pub heap_pre: usize,
    pub heap_start: usize,
    pub heap_end: usize,
    /// Bytes the series reservation took.
    pub reserved: usize,
    /// Free-list nodes walked per step (mean over the 100 steps ending at step 1 000, and at the last step).
    pub walk_1000: u64,
    pub walk_end: u64,
    /// Steps the profile keeps / saw.
    pub kept: usize,
    pub seen: u64,
}

#[cfg(feature = "test-mem")]
impl Probe {
    /// The centre's two conditions (C-197, 14 Dec 07:40; note Cyber-GPU §3): heap after − at start ≤ 1 MiB, and the
    /// walk per step at the end ≤ 2 × the one at step 1 000 (at least 1 node, so an empty walk does not fail it).
    pub fn passes(&self) -> bool {
        self.heap_end.saturating_sub(self.heap_start) <= 1 << 20 && self.walk_end <= 2 * self.walk_1000.max(1)
    }

    pub fn row(&self) -> String {
        alloc::format!(
            "{}x{}: heap {}->{}->{} KiB (rezervat {}; +{}, max 1024); noduri/pas {}->{}; profil {}/{}",
            self.steps, self.launches, self.heap_pre >> 10, self.heap_start >> 10, self.heap_end >> 10, self.reserved >> 10,
            self.heap_end.saturating_sub(self.heap_start) >> 10, self.walk_1000, self.walk_end, self.kept, self.seen
        )
    }
}

/// The per-step memory of a long #513 run without the board: the real `StepProfile` (with `keep` = its bound; `Some(0)`
/// = the old way, one block per step, as the witness) and the real series, reserved as in `train_513_resident`; each
/// step reads a fresh vector of times (as the records are read), adds it to the profile, pushes one entry in every
/// series and formats one row it does not keep (the quiet rows). Nothing touches the board.
#[cfg(feature = "test-mem")]
pub fn probe(steps: usize, launches: usize, keep: Option<usize>) -> Probe {
    use nvidia_ga104::train_profile::StepProfile;
    use nvidia_ga104::train_step::{Launch, Prog};
    const TAGS: [&str; 4] = ["inainte:x", "eroarea", "inapoi:cap-dX", "opt:adam"];
    let heap_pre = crate::mem::heap::stats().0;
    let list: Vec<Launch> = (0..launches)
        .map(|k| Launch { prog: Prog::Colsum, cbuf: [0; 0x100], grid: [1, 1, 1], tag: TAGS[k % 4], layer: None })
        .collect();
    let mut prof = StepProfile::from_launches(&list).expect("profil");
    drop(list);
    if let Some(n) = keep {
        prof = prof.with_keep(n).expect("profil: limita");
    }
    let (mut board_ns, mut host_us, mut step_ends) = (Vec::new(), Vec::new(), Vec::new());
    let (mut losses, mut norms): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
    let (mut step_dash, mut load_dash): (Vec<StepSample>, Vec<StepSample>) = (Vec::new(), Vec::new());
    let mut outside: [Vec<u64>; 4] = Default::default();
    let mut cpu_steps: Vec<[u64; 9]> = Vec::new();
    let reserved = reserve(
        Series {
            board_ns: &mut board_ns,
            host_us: &mut host_us,
            step_ends: &mut step_ends,
            losses: &mut losses,
            norms: &mut norms,
            step_dash: &mut step_dash,
            load_dash: &mut load_dash,
            outside: &mut outside,
            cpu_steps: &mut cpu_steps,
            fa_step_ns: None,
        },
        steps,
    )
    .unwrap_or_else(|b| b);
    let sample = || StepSample { dash: Default::default(), stop: false, verdict: "ok".into(), age_ms: Some(0) };
    let mut heap_start = 0usize;
    let (mut w_at_900, mut walk_1000, mut w_before_end) = (0u64, 0u64, 0u64);
    for k in 1..=steps {
        if k == 901 {
            w_at_900 = crate::mem::heap::work().0;
        }
        if k + 100 == steps + 1 {
            w_before_end = crate::mem::heap::work().0;
        }
        let ns: Vec<u64> = (0..launches as u64).map(|i| 100 + i + (k as u64 & 7)).collect();
        prof.add_step(&ns).expect("profil: pas");
        drop(ns);
        board_ns.push(k as u64);
        host_us.push(k as u64);
        step_ends.push(k as u64);
        losses.push(1.0);
        norms.push(1.0);
        step_dash.push(sample());
        load_dash.push(sample());
        for o in outside.iter_mut() {
            o.push(k as u64);
        }
        cpu_steps.push([k as u64; 9]);
        let quiet: Vec<String> = alloc::vec![alloc::format!("pasul {}: pierderea 1.0000, placa 70000 us", k)];
        drop(quiet);
        if k == 1 {
            heap_start = crate::mem::heap::stats().0;
        }
        if k == 1000 {
            walk_1000 = crate::mem::heap::work().0.saturating_sub(w_at_900) / 100;
        }
    }
    let walk_end = crate::mem::heap::work().0.saturating_sub(w_before_end) / 100;
    let heap_end = crate::mem::heap::stats().0;
    Probe {
        steps,
        launches,
        heap_pre,
        heap_start,
        heap_end,
        reserved,
        walk_1000,
        walk_end,
        kept: prof.steps(),
        seen: prof.steps_seen(),
    }
}
