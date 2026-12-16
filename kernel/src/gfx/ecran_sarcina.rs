//! P6-458 (PLAN-OS 2.4, C-198; PREDARE Cyber-GPU `5f467b9`, note C-198_2.4): the screen's load for the probe
//! `--ecran-ab` — "the screen stays alive while the board trains, the training loses at most 1 %".
//!
//! One thread (never on the reserved processor of the training: the scheduler runs only pinned threads there) changes
//! the whole screen 10 times a second (the worst desktop), writes it as the OS writes the screen today (the RAM copy +
//! video memory, in paced bursts while `framebuffer::paced()`), then passes it through the remote screen's encoder
//! (`telecomanda::NullCoder`: tiles, `CEC2`, sealed records) into nothing, so the probe does not depend on the network.
//! Cyber-GPU's point 1 holds by construction: the load reads only the RAM copy, never video memory, and touches no
//! register of the board.

use alloc::{format, string::String, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Time between two frames asked (10 frames a second, the rate Cyber-GPU's rule assumes).
pub const FRAME_US: u64 = 100_000;
/// Screen rows written under one hold of the console lock (8 rows of 1920 pixels = 60 KiB: the console's other users wait
/// at most that long).
const ROWS_PER_LOCK: usize = 8;

static RUN: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);
static ALIVE: AtomicBool = AtomicBool::new(false);
static IN_FRAME: AtomicBool = AtomicBool::new(false);
static T0_US: AtomicU64 = AtomicU64::new(0);
static LAST_US: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static MAX_GAP_US: AtomicU64 = AtomicU64::new(0);
static WRITE_US: AtomicU64 = AtomicU64::new(0);
/// P6-500: the encoder's time (the RAM copy taken, tiles, sealed records), apart from the writing.
static CODE_US: AtomicU64 = AtomicU64::new(0);
static TILES: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

/// What one block of load did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockStats {
    /// Frames drawn, encoded and sealed.
    pub frames: u64,
    /// Frames asked for: one every `FRAME_US` of the block, the first at its start.
    pub asked: u64,
    /// The longest time without a finished frame (from the block's start, between frames, to its end), in ms.
    pub max_gap_ms: u64,
    /// Mean time to write one whole frame to the screen (the RAM copy + video memory, pauses included), in µs.
    pub write_us: u64,
    /// Mean time of the encoder on one frame, in µs.
    pub code_us: u64,
    /// Tiles the encoder sent (would have sent) and the bytes of the sealed records.
    pub tiles: u64,
    pub bytes: u64,
}

fn now_us() -> u64 {
    crate::time::since_boot_us().unwrap_or(0)
}

/// Starts a block of load. Refused without the screen's RAM copy (the load must never read video memory).
pub fn start() -> Result<(), &'static str> {
    let shadow = super::console::with_console(|c| c.as_mut().map(|c| c.framebuffer().has_shadow()));
    match shadow {
        None => return Err("nu exista ecran"),
        Some(false) => return Err("ecranul nu are copia in RAM (sarcina nu citeste memoria video)"),
        Some(true) => {}
    }
    let t = now_us();
    for a in [&FRAMES, &MAX_GAP_US, &WRITE_US, &CODE_US, &TILES, &BYTES] {
        a.store(0, Ordering::Relaxed);
    }
    T0_US.store(t, Ordering::Relaxed);
    LAST_US.store(t, Ordering::Relaxed);
    QUIT.store(false, Ordering::Release);
    RUN.store(true, Ordering::Release);
    if !ALIVE.swap(true, Ordering::AcqRel) {
        crate::sched::spawn(thread);
    }
    Ok(())
}

/// Ends the block (the frame in progress finishes first, at most ~2 s) and says what it did.
pub fn stop() -> BlockStats {
    RUN.store(false, Ordering::Release);
    let limit = now_us() + 2_000_000;
    while IN_FRAME.load(Ordering::Acquire) && now_us() < limit {
        crate::sched::sleep_ms(1);
    }
    let end = now_us();
    let t0 = T0_US.load(Ordering::Relaxed);
    let frames = FRAMES.load(Ordering::Relaxed);
    let gap = MAX_GAP_US.load(Ordering::Relaxed).max(end.saturating_sub(LAST_US.load(Ordering::Relaxed)));
    BlockStats {
        frames,
        asked: 1 + end.saturating_sub(t0) / FRAME_US,
        max_gap_ms: gap / 1000,
        write_us: WRITE_US.load(Ordering::Relaxed).checked_div(frames).unwrap_or(0),
        code_us: CODE_US.load(Ordering::Relaxed).checked_div(frames).unwrap_or(0),
        tiles: TILES.load(Ordering::Relaxed),
        bytes: BYTES.load(Ordering::Relaxed),
    }
}

/// Ends the load for good: the thread puts back the screen it found and exits (at most ~3 s).
pub fn finish() {
    RUN.store(false, Ordering::Release);
    QUIT.store(true, Ordering::Release);
    let limit = now_us() + 3_000_000;
    while ALIVE.load(Ordering::Acquire) && now_us() < limit {
        crate::sched::sleep_ms(5);
    }
}

/// Pixel (x, y) of frame `n`: every pixel differs from frame `n - 1`, so every tile changes (the worst desktop).
fn pattern(n: u64, x: usize, y: usize) -> u32 {
    (n.wrapping_mul(0x0001_F3A5) as u32).wrapping_add((x as u32).wrapping_mul(3)).wrapping_add((y as u32).wrapping_mul(5)) & 0x00FF_FFFF
}

/// Writes `rows(y)` to the screen for every row, `ROWS_PER_LOCK` rows per hold of the console lock.
fn write_screen(h: usize, mut row: impl FnMut(usize, &mut Vec<u32>)) {
    let mut buf: Vec<u32> = Vec::new();
    let mut y = 0;
    while y < h {
        let end = (y + ROWS_PER_LOCK).min(h);
        super::console::with_console(|c| {
            if let Some(c) = c {
                for yy in y..end {
                    row(yy, &mut buf);
                    c.framebuffer().write_row(0, yy, &buf);
                }
            }
        });
        y = end;
    }
}

fn thread() {
    let mut coder = crate::net::telecomanda::NullCoder::new();
    let mut saved: Option<(usize, usize, Vec<u32>)> = None;
    let mut next: Option<u64> = None;
    let mut n = 0u64;
    loop {
        if QUIT.load(Ordering::Acquire) {
            if let Some((w, h, px)) = saved.take() {
                write_screen(h, |y, buf| {
                    buf.clear();
                    buf.extend_from_slice(&px[y * w..(y + 1) * w]);
                });
            }
            ALIVE.store(false, Ordering::Release);
            return;
        }
        if !RUN.load(Ordering::Acquire) {
            next = None;
            crate::sched::sleep_ms(10);
            continue;
        }
        let now = now_us();
        let due = *next.get_or_insert(T0_US.load(Ordering::Relaxed));
        if now < due {
            crate::sched::sleep_ms((due - now).div_ceil(1000).max(1));
            continue;
        }
        IN_FRAME.store(true, Ordering::Release);
        if !RUN.load(Ordering::Acquire) {
            IN_FRAME.store(false, Ordering::Release);
            continue;
        }
        if saved.is_none() {
            saved = super::console::capture_rgb();
        }
        let Some((w, h)) = super::console::with_console(|c| c.as_mut().map(|c| (c.framebuffer().width, c.framebuffer().height))) else {
            IN_FRAME.store(false, Ordering::Release);
            crate::sched::sleep_ms(100);
            continue;
        };
        let t_w0 = now_us();
        write_screen(h, |y, buf| {
            buf.clear();
            buf.extend((0..w).map(|x| pattern(n, x, y)));
        });
        let t_c0 = now_us();
        WRITE_US.fetch_add(t_c0.saturating_sub(t_w0), Ordering::Relaxed);
        // The remote screen's side: from the RAM copy only (never video memory), through the encoder, into nothing.
        if let (Some(c), Some((cw, ch, px))) = (coder.as_mut(), super::console::capture_rgb()) {
            let (tiles, bytes) = c.frame(&px, cw, ch);
            TILES.fetch_add(tiles as u64, Ordering::Relaxed);
            BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
        }
        let end = now_us();
        CODE_US.fetch_add(end.saturating_sub(t_c0), Ordering::Relaxed);
        MAX_GAP_US.fetch_max(end.saturating_sub(LAST_US.swap(end, Ordering::Relaxed)), Ordering::Relaxed);
        FRAMES.fetch_add(1, Ordering::Relaxed);
        n += 1;
        // The next frame on the 10-a-second grid; frames missed are not drawn twice (they count as asked, not made).
        let mut nx = due + FRAME_US;
        while nx <= end {
            nx += FRAME_US;
        }
        next = Some(nx);
        IN_FRAME.store(false, Ordering::Release);
    }
}

/// One block's row, in the format Cyber-GPU's `c198_ecran::parse_blocks` reads (note C-198_2.4, §5).
pub fn block_row(index: usize, load: bool, steps: usize, whole_med_us: u64, board_med_us: u64, s: &BlockStats) -> String {
    format!(
        "ecran in antrenare (C-198 2.4): bloc {} {} ({}): {} pasi, pasul intreg median {} us, placa median {} us, cadre {} din {} cerute, cel mai lung gol intre cadre {} ms",
        index,
        if load { "B" } else { "A" },
        if load { "sarcina ecranului 10 cadre/s, tot ecranul" } else { "fara sarcina" },
        steps,
        whole_med_us,
        board_med_us,
        s.frames,
        s.asked,
        s.max_gap_ms
    )
}

/// B / A in thousandths, rounded up (Cyber-GPU's rule); `None` without A.
pub fn per_mille(b: u64, a: u64) -> Option<u64> {
    (a > 0).then(|| (b * 1000).div_ceil(a))
}

/// The median of `v` (the upper one of the two middle values; 0 when empty).
pub fn median(v: &[u64]) -> u64 {
    let mut s = v.to_vec();
    s.sort_unstable();
    s.get(s.len() / 2).copied().unwrap_or(0)
}

/// The summary after the blocks (informative; the verdict is Cyber-GPU's): the medians of the block medians of each kind,
/// B / A for the whole step and the board, the time of one frame in video memory, the largest burst and the pauses.
pub fn summary_row(rows: &[(bool, u64, u64, BlockStats)], burst: (u64, u64), pinned: &str) -> String {
    let pick = |load: bool, f: fn(&(bool, u64, u64, BlockStats)) -> u64| median(&rows.iter().filter(|r| r.0 == load).map(f).collect::<Vec<u64>>());
    let (wa, wb) = (pick(false, |r| r.1), pick(true, |r| r.1));
    let (pa, pb) = (pick(false, |r| r.2), pick(true, |r| r.2));
    let b: Vec<&BlockStats> = rows.iter().filter(|r| r.0).map(|r| &r.3).collect();
    let write = median(&b.iter().map(|s| s.write_us).collect::<Vec<u64>>());
    let (fr, asked) = b.iter().fold((0, 0), |(f, a), s| (f + s.frames, a + s.asked));
    let pm = |x: Option<u64>| x.map_or(String::from("-"), |v| format!("{}", v));
    format!(
        "ecran in antrenare (C-198 2.4): rezumat (informativ; verdictul e al Cyber-GPU, c198_ecran::judge): {} blocuri A, {} blocuri B; pasul intreg B / A {} ‰ (mediana medianelor {} / {} us), placa B / A {} ‰ ({} / {} us); cadre {} din {} cerute; timpul unui cadru in BAR1 median {} us; rafale in memoria video de cel mult {} KiB, {} pauze de {} us; {}",
        rows.len() - b.len(),
        b.len(),
        pm(per_mille(wb, wa)),
        wb,
        wa,
        pm(per_mille(pb, pa)),
        pb,
        pa,
        fr,
        asked,
        write,
        burst.0 >> 10,
        burst.1,
        super::framebuffer::BURST_PAUSE_US,
        pinned
    )
}

/// P6-500: where a frame's time goes: writing / encoder.
pub fn cost_row(blocks: &[BlockStats]) -> String {
    let med = |f: fn(&BlockStats) -> u64| median(&blocks.iter().filter(|s| s.frames > 0).map(f).collect::<Vec<u64>>());
    format!(
        "ecran in antrenare (C-198 2.4): un cadru: scrierea ecranului {} us, codorul {} us (mediana blocurilor B; P6-500)",
        med(|s| s.write_us),
        med(|s| s.code_us)
    )
}

/// P6-458: the probe's mechanics in QEMU, without a board: the calling thread pinned to a reserved processor does
/// "steps" (a fixed amount of work, timed) in 8 blocks A / B; in the B blocks the load runs on the other processors.
/// Checks: frames only in B, the rows' format, the screen put back, bursts paced, nothing left reserved or pinned.
#[cfg(feature = "test-ecran-antrenare")]
pub fn self_test() {
    use crate::sched;
    assert!(super::console::enable_shadow(), "test: ecran-antrenare: fara copia ecranului in RAM");
    let cpus = sched::running_cpus();
    assert!(cpus >= 2, "test: ecran-antrenare: trebuie cel putin 2 nuclee (am {})", cpus);
    let r = (cpus - 1) as usize;
    sched::reserve(Some(r)).expect("test: ecran-antrenare: rezervarea");
    sched::pin_current(Some(r)).expect("test: ecran-antrenare: legarea");
    assert!(sched::current_cpu() == r, "test: ecran-antrenare: firul nu e pe nucleul rezervat");
    let before = super::console::capture_rgb().expect("test: ecran-antrenare: captura");
    super::framebuffer::set_paced(true);
    // One "step": a fixed amount of arithmetic (~20-60 ms under QEMU), timed.
    let step = || {
        let t = now_us();
        let mut x = 0x1234_5678u64;
        for i in 0..3_000_000u64 {
            x = x.rotate_left(7) ^ i.wrapping_mul(0x9E37_79B9);
        }
        core::hint::black_box(x);
        now_us().saturating_sub(t)
    };
    let mut rows: Vec<(bool, u64, u64, BlockStats)> = Vec::new();
    // Nothing is written on the screen between the two captures (the rows are logged at the end).
    let mut shown: Vec<String> = Vec::new();
    for blk in 0..8usize {
        let load = blk % 2 == 1;
        if load {
            start().expect("test: ecran-antrenare: sarcina nu a pornit");
        }
        let times: Vec<u64> = (0..5).map(|_| step()).collect();
        // Long enough for a few frames even when the steps are quick.
        if load {
            sched::sleep_ms(350);
        }
        let s = if load { stop() } else { BlockStats::default() };
        let med = median(&times);
        let row = block_row(blk + 1, load, times.len(), med, med, &s);
        assert!(row.contains(&format!("bloc {} {}", blk + 1, if load { "B" } else { "A" })) && row.contains(" pasi, pasul intreg median "));
        if load {
            assert!(s.frames >= 1 && s.frames <= s.asked && s.tiles > 0 && s.bytes > 0, "test: ecran-antrenare: blocul B fara cadre: {:?}", s);
        } else {
            assert!(s.frames == 0 && s.asked == 0, "test: ecran-antrenare: cadre in blocul A");
        }
        rows.push((load, med, med, s));
        shown.push(row);
    }
    finish();
    let burst = super::framebuffer::burst_stats();
    super::framebuffer::set_paced(false);
    let after = super::console::capture_rgb().expect("test: ecran-antrenare: captura dupa");
    assert!(after == before, "test: ecran-antrenare: ecranul nu a fost pus la loc");
    assert!(burst.0 > 0 && burst.0 <= super::framebuffer::BURST_MAX && burst.1 > 0, "test: ecran-antrenare: rafale {:?}", burst);
    for row in &shown {
        crate::info!("test: ecran-antrenare: {}", row);
    }
    assert!(sched::current_cpu() == r, "test: ecran-antrenare: firul a plecat de pe nucleul rezervat");
    sched::pin_current(None).expect("test: ecran-antrenare: dezlegarea");
    sched::reserve(None).expect("test: ecran-antrenare: rezervarea scoasa");
    assert!(sched::reserved_cpu().is_none() && sched::pinned_cpu().is_none());
    crate::info!("test: ecran-antrenare: {}", summary_row(&rows, burst, &format!("firul pasilor legat de nucleul rezervat {}", r)));
    let stats: Vec<BlockStats> = rows.iter().map(|r| r.3).collect();
    assert!(stats.iter().filter(|s| s.frames > 0).all(|s| s.write_us > 0 && s.code_us > 0), "test: ecran-antrenare: timpii unui cadru");
    crate::info!("test: ecran-antrenare: {}", cost_row(&stats));
    super::memtype::self_test();
    // The journal cuts long lines, the board report does not: here the row goes out in pieces.
    for part in super::memtype::screen_row().split("; ") {
        crate::info!("test: ecran-antrenare: {}", part);
    }
    assert!(per_mille(1005, 1000) == Some(1005) && per_mille(10001, 10000) == Some(1001) && per_mille(5, 0).is_none());
    assert!(median(&[3, 1, 2]) == 2 && median(&[]) == 0);
    crate::info!("test: ecran-antrenare OK (cadre doar in B, ecranul pus la loc, rafale de cel mult 64 KiB)");
}
