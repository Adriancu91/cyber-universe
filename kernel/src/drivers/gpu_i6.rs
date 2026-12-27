//! P6-40 (command C-52): the first writes to the graphics card from the OS — step I6 of Cyber-GPU (FWSEC-FRTS on the
//! GSP falcon), plan `docs/FEREASTRA_C-49.md` of Cyber-GPU, proposal `idei/2026-11-01_cyber-gpu-i6-in-os.md` of the hub.
//!
//! Three pieces:
//! - `gpu pregatire-i6`: READ ONLY. Through the read-only BAR0 window (now 16 MiB long, still mapped one page at a
//!   time without write permission): where FWSEC is in the VBIOS, its fuse and the signature it picks, the VRAM size,
//!   whether WPR2 is already up, the FRTS region (`nvidia_ga104::i6_check`).
//! - the live journal: every register access the Cyber-GPU libraries make is written, with the time, to
//!   `/usb/raport/gpu-jurnal-NNN.txt` the moment it happens (`Journal::with_sink`), so a hang leaves the accesses
//!   before it on the stick. After the command the file is read back and checked with `nvidia_ga104::i6_log`.
//! - `gpu i6 --scrie`: the writes. Bus Master on (one write to the PCI Command register, bit 2 only), FWSEC copied
//!   from the VBIOS into contiguous RAM below 4 GiB and loaded into the GSP falcon over DMA (18 registers, all in the
//!   GSP window 0x110000..0x113FFF, through `falcon::GuardedBar0`), then Bus Master back to its old value — also when
//!   I6 fails. The adapters that can reach the card exist ONLY in builds with the `gpu-scrie` option (the test stick;
//!   it also turns on `nvidia-ga104/hw-write`); the normal and the test builds cannot write to a real card at all.
//!   They add their own fence under the library's: configuration writes only to Command and only bit 2; BAR0 writes
//!   only inside the GSP window. On the real board it runs only with Adrian present, after he types `DA`.
//!
//! The same sequence (`run_writes`) runs on the gpu-sim models in test builds (`--sim`): the falcon model reads the
//! image back from the real DMA area of the OS, so the test proves the copy, the addresses, the order and the
//! Bus-Master restore, not only the library.
//!
//! Sources: Cyber-GPU (our library, pinned in kernel/Cargo.toml); PCI Local Bus 3.0 §6.2.2 (Command register).

#![cfg_attr(all(feature = "qemu-test", not(feature = "test-shell")), allow(dead_code))] // used by the shell

use super::gpu::{self, ReadOnlyBar0Window, ReadOnlyConfig, TscClock, CYBER_GPU_REV, NVIDIA, WINDOW_LOCK};
use crate::fs::{self, FsError, Kind};
use alloc::{format, string::String, vec::Vec};
use gpu_core::diag::{Event, Flush, Journal, LiveSink};
use gpu_core::hal::{Clock, ConfigSpace, Mmio};
use nvidia_ga104::fwsec::FwsecLocation;
use nvidia_ga104::gsp::falcon::{self, GuardedBar0};
use nvidia_ga104::gsp::hs_load::{self, DmaImage, HsUcode};
use nvidia_ga104::gsp::HardwareWritePermit;
use nvidia_ga104::i6_check::I6Check;

/// The GSP falcon window, the only BAR0 range I6 writes (`i6_log::GSP_LO..=GSP_HI`).
#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
pub const GSP_LO: u64 = 0x11_0000;
#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
pub const GSP_HI: u64 = 0x11_3FFF;
/// PCI Command register and its Bus Master bit.
pub(super) const PCI_COMMAND: u16 = 0x04;
#[cfg_attr(not(feature = "gpu-scrie"), allow(dead_code))]
const CMD_BUS_MASTER: u16 = 1 << 2;
/// PCI Command bit 1, Memory Space (P6-85, C-116).
#[cfg_attr(not(feature = "gpu-scrie"), allow(dead_code))]
const CMD_MEMORY_SPACE: u16 = 1 << 1;
/// The DMA area for the FWSEC image: 16 pages (64 KiB) between 16 MiB and 4 GiB; the real image is 0xEA00 bytes.
const DMA_PAGES: u64 = 16;
/// Journal capacity in memory (the stick file has everything).
const JOURNAL_CAP: usize = 4096;

// ---------------------------------------------------------------------------------------------------------------
// The live journal on the stick.
// ---------------------------------------------------------------------------------------------------------------

struct Live {
    path: String,
    off: u64,
    lines: usize,
    failed: Option<String>,
    /// P6-97 (C-145): routine rows held in memory (each with its own time) until the next row that must be on the
    /// stick, or `Journal::flush_live`; empty outside a routine stretch.
    held: String,
    held_lines: usize,
    /// P6-98 (C-148 point 1): `Journal::flush_live` calls (one per token) since the held rows last went to the stick,
    /// and when that was (us since boot): the held rows are written at most every `FLUSH_TOKENS` calls or `FLUSH_US`.
    flush_calls: usize,
    last_write_us: u64,
}

/// P6-98 (C-148 point 1, Adrian: "un rând important nu se pierde niciodată"): the routine rows held in memory go to the
/// stick at the latest every 16 tokens or every second (checked at each token), and always before any row that must
/// be on the stick (`Flush::Now`: steps, `kg`/`kv`/`kt`, reads, errors), when the command ends (`live_close`) and on a
/// panic (`panic_flush`). More than `HELD_MAX` held rows are written at once (memory bound).
pub(super) const FLUSH_TOKENS: usize = 16;
pub(super) const FLUSH_US: u64 = 1_000_000;
pub(super) const HELD_MAX: usize = 1024;

/// P6-98: how many times held rows went to the stick (writes + syncs) since boot (for the `kronos --gpu` summary).
pub(super) static HELD_WRITES: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-112 (C-157 point 2b, proposal 1, variant A): set while `kronos --gpu` runs its texts. Then the routine rows stay in
/// memory (no write every 16 tokens or every second): they go to the stick with the next row that must be there
/// (`Flush::Now`), at `live_close` or on a panic. More than `HELD_MAX` held rows: the oldest half is dropped (a ring;
/// counted in `DROPPED`, the row `kt randuri de rutina aruncate`) instead of a write in the middle of the generation.
static GEN_HOLD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-112: routine rows dropped from the memory ring since boot.
pub(super) static DROPPED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// P6-112: `GEN_HOLD` for as long as this lives (also on every error path).
pub(super) struct GenHold(());

impl GenHold {
    pub(super) fn start() -> Self {
        GEN_HOLD.store(true, core::sync::atomic::Ordering::SeqCst);
        GenHold(())
    }
}

impl Drop for GenHold {
    fn drop(&mut self) {
        GEN_HOLD.store(false, core::sync::atomic::Ordering::SeqCst);
    }
}

/// Drops the oldest half of the held rows (whole lines); returns how many.
fn drop_oldest_half(l: &mut Live) -> usize {
    let want = l.held_lines / 2;
    let mut cut = 0;
    let mut n = 0;
    for (i, b) in l.held.bytes().enumerate() {
        if b == b'\n' {
            n += 1;
            cut = i + 1;
            if n == want {
                break;
            }
        }
    }
    l.held.drain(..cut);
    l.held_lines -= n;
    n
}

/// Set while the live journal writes to the stick: a panic in the middle of that write does not try it again.
static WRITING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// P6-97 (C-145, `kt` rows): microseconds spent inside the live journal (formatting, writing, syncing the stick).
pub(super) static JOURNAL_US: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

static LIVE: crate::sched::Mutex<Option<Live>> = crate::sched::Mutex::new(None);

/// Where the journal goes: the stick; test builds also the test disk (QEMU has no writable stick in the scenario).
/// P6-100 (C-148 point 5): first the computer's own disk when `/disk` is a partition marked `cyber.rw` (a copy goes to
/// the stick at the end, for `trimite`).
fn destinations() -> Vec<&'static str> {
    let mut out = Vec::new();
    if fs::own_disk_writable() {
        out.push("/disk");
    }
    out.push("/usb");
    #[cfg(feature = "qemu-test")]
    if !out.contains(&"/disk") {
        out.push("/disk");
    }
    out
}

/// P6-522: a journal longer than `COPY_WHOLE` goes to the stick only with its first `COPY_HEAD` and last `COPY_TAIL` bytes.
/// At the end of 1.6 a journal of 361 MB was read whole and written to the stick in one piece, and the safety clock
/// restarted the computer before it ended. The whole journal stays on the computer's own disk.
const COPY_WHOLE: u64 = 2 << 20;
const COPY_HEAD: usize = 256 << 10;
const COPY_TAIL: usize = 1 << 20;

/// `len` bytes of `path` from `at`.
fn read_piece(path: &str, at: u64, len: usize) -> Result<Vec<u8>, FsError> {
    let mut b = alloc::vec![0u8; len];
    let mut got = 0;
    while got < len {
        match fs::read(path, at + got as u64, &mut b[got..])? {
            0 => break,
            n => got += n,
        }
    }
    b.truncate(got);
    Ok(b)
}

/// What goes to the stick of the journal `path`: (the bytes, the size of the whole journal). A long one is cut at row
/// ends, with a `#` row (skipped by the readers) that says how much is missing and where it is.
fn journal_for_stick(path: &str) -> Result<(Vec<u8>, u64), FsError> {
    let size = fs::size(path)?;
    if size <= COPY_WHOLE {
        return Ok((fs::read_all(path)?, size));
    }
    let mut out = read_piece(path, 0, COPY_HEAD)?;
    out.truncate(out.iter().rposition(|&b| b == b'\n').map_or(0, |p| p + 1));
    let tail = read_piece(path, size - COPY_TAIL as u64, COPY_TAIL)?;
    let tail = &tail[tail.iter().position(|&b| b == b'\n').map_or(0, |p| p + 1)..];
    let missing = size - (out.len() + tail.len()) as u64;
    out.extend_from_slice(format!("# aici lipsesc {} octeti din cei {}; jurnalul intreg e pe discul propriu: {}\n", missing, size, path).as_bytes());
    out.extend_from_slice(tail);
    Ok((out, size))
}

/// P6-100: a journal written on the computer's own disk is copied, once it is closed, to `/usb/raport/` under a free
/// `gpu-jurnal-NNN.txt` name (`trimite` sends from the stick). `None` when there is nothing to copy (journal not on
/// the own disk, or no writable stick); otherwise the row for the summary.
fn copy_to_stick(path: &str) -> Option<String> {
    if !path.starts_with("/disk/") || !fs::own_disk_writable() || fs::list("/usb").is_err() {
        return None;
    }
    let dir = "/usb/raport";
    match fs::create(dir, Kind::Dir) {
        Ok(()) | Err(FsError::AlreadyExists) => {}
        Err(e) => return Some(format!("copia pe stick: {}: {}", dir, e.message())),
    }
    let (data, size) = match journal_for_stick(path) {
        Ok(d) => d,
        Err(e) => return Some(format!("copia pe stick: nu pot citi {}: {}", path, e.message())),
    };
    let existing: Vec<String> = fs::list(dir).map(|l| l.into_iter().map(|(n, _)| n.to_ascii_lowercase()).collect()).unwrap_or_default();
    let Some(name) = (1..1000).map(|n| format!("gpu-jurnal-{:03}.txt", n)).find(|n| !existing.contains(n)) else {
        return Some(format!("copia pe stick: {}: prea multe jurnale gpu (999)", dir));
    };
    let copy = format!("{}/{}", dir, name);
    let done = fs::create(&copy, Kind::File).and_then(|_| fs::write(&copy, 0, &data)).and_then(|_| fs::flush(&copy));
    Some(match done {
        Ok(()) if size <= COPY_WHOLE => format!("copiat pe stick pentru trimite: {} ({} octeti)", copy, data.len()),
        Ok(()) => format!("copiat pe stick pentru trimite: {} ({} octeti; doar inceputul si sfarsitul, intreg are {} octeti: {})", copy, data.len(), size, path),
        Err(e) => format!("copia pe stick: {}: {}", copy, e.message()),
    })
}

/// Creates `<mount>/raport/gpu-jurnal-NNN.txt` and makes it the destination of `sink`.
/// P6-106: the path of the last gpu journal opened (the cycle compares its `kp`/`kc` rows with `os-313`).
static LAST_JOURNAL: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);

pub(crate) fn last_journal() -> Option<String> {
    LAST_JOURNAL.lock().clone()
}

#[cfg(feature = "qemu-test")]
pub(crate) fn set_last_journal(p: Option<String>) {
    *LAST_JOURNAL.lock() = p;
}

pub(super) fn live_open(what: &str) -> Result<String, String> {
    let mut last_err = String::from("stick-ul nu e montat (/usb)");
    for mount in destinations() {
        if fs::list(mount).is_err() {
            continue;
        }
        let dir = format!("{}/raport", mount);
        match fs::create(&dir, Kind::Dir) {
            Ok(()) | Err(FsError::AlreadyExists) => {}
            Err(FsError::ReadOnly) => {
                last_err = format!("{} e doar pentru citire (lipseste cyber.rw)", mount);
                continue;
            }
            Err(e) => {
                last_err = format!("{}: {}", dir, e.message());
                continue;
            }
        }
        let existing: Vec<String> =
            fs::list(&dir).map_err(|e| e.message())?.into_iter().map(|(n, _)| n.to_ascii_lowercase()).collect();
        let Some(name) = (1..1000).map(|n| format!("gpu-jurnal-{:03}.txt", n)).find(|n| !existing.contains(n)) else {
            return Err(format!("{}: prea multe jurnale gpu (999)", dir));
        };
        let path = format!("{}/{}", dir, name);
        fs::create(&path, Kind::File).map_err(|e| format!("{}: {}", path, e.message()))?;
        // The header has no "bar"/"cfg " words: `i6_log::parse_line` must skip it.
        let head = format!("# jurnal gpu P6-40, cyber-gpu {}, comanda: {}\n", CYBER_GPU_REV, what);
        fs::write(&path, 0, head.as_bytes()).map_err(|e| format!("{}: {}", path, e.message()))?;
        fs::flush(&path).map_err(|e| format!("{}: sincronizarea stick-ului dupa antet: {} (motivul in `log usb`)", path, e.message()))?;
        *LIVE.lock() = Some(Live { path: path.clone(), off: head.len() as u64, lines: 0, failed: None, held: String::new(), held_lines: 0, flush_calls: 0, last_write_us: crate::time::since_boot_us().unwrap_or(0) });
        crate::info!("gpu: jurnalul pe loc: {}", path);
        *LAST_JOURNAL.lock() = Some(path.clone());
        return Ok(path);
    }
    Err(last_err)
}

/// `Journal::with_live_sink` target. `Flush::Now` (every row outside a routine stretch — the same as before P6-97): the
/// rows held so far and this one are appended to the stick file in ONE write and flushed — before the library makes its
/// next access, everything up to this one is on the stick. `Flush::Later` (P6-97, C-145: a routine row of `kronos --gpu`):
/// the row, with the time it happened, waits in memory. P6-98 (C-148 point 1): a held row is no longer printed on the
/// serial port and the screen (~4 ms each in os-308), only kept in the log's ring, so `log` still shows it.
fn live_line(e: &Event, flush: Flush) {
    let t0 = crate::time::since_boot_us();
    if flush == Flush::Now {
        crate::info!("gpu: jurnal: {}", e);
    } else {
        crate::log::ring_only(format_args!("gpu: jurnal: {}", e));
    }
    let us = t0.unwrap_or(0);
    let line = format!("[{:5}.{:06}] gpu: {}\n", us / 1_000_000, us % 1_000_000, e);
    {
        let mut live = LIVE.lock();
        if let Some(l) = live.as_mut() {
            if l.failed.is_none() {
                let ring = flush == Flush::Later && GEN_HOLD.load(core::sync::atomic::Ordering::Relaxed);
                if ring && l.held_lines >= HELD_MAX {
                    let n = drop_oldest_half(l); // P6-112: a ring during the generation, never a write
                    DROPPED.fetch_add(n, core::sync::atomic::Ordering::Relaxed);
                }
                l.held.push_str(&line);
                l.held_lines += 1;
                if flush == Flush::Now || (!ring && l.held_lines >= HELD_MAX) {
                    write_held(l);
                }
            }
        }
    }
    count_journal_time(t0);
}

/// `LiveSink::flush` (the library calls it once per token, P6-97). P6-98 (C-148 point 1): the held routine rows go to
/// the stick only every `FLUSH_TOKENS` calls or after `FLUSH_US` since the last write; otherwise they keep waiting
/// (the next `Flush::Now` row, `live_close` and `panic_flush` write them anyway).
fn live_flush() {
    let t0 = crate::time::since_boot_us();
    {
        let mut live = LIVE.lock();
        if let Some(l) = live.as_mut() {
            l.flush_calls += 1;
            let now = t0.unwrap_or(u64::MAX);
            // P6-112: during `kronos --gpu`'s texts nothing goes to the stick here (see `GEN_HOLD`).
            let hold = GEN_HOLD.load(core::sync::atomic::Ordering::Relaxed);
            if !hold && (l.flush_calls >= FLUSH_TOKENS || now.saturating_sub(l.last_write_us) >= FLUSH_US) {
                write_held(l);
            }
        }
    }
    count_journal_time(t0);
}

/// P6-98 (C-148 point 1): the panic handler's last act for the gpu journal — the rows still held go to the stick.
/// Only when nothing is in the way: the live journal free, no journal write already under way (a panic inside it) and
/// the file systems free (a panic inside the stick driver cannot be helped from here). Never waits for a lock.
pub fn panic_flush() {
    if WRITING.load(core::sync::atomic::Ordering::Relaxed) || !crate::fs::vfs::idle() {
        return;
    }
    if let Some(mut live) = LIVE.try_lock() {
        if let Some(l) = live.as_mut() {
            if !l.held.is_empty() {
                let n = l.held_lines;
                write_held(l);
                crate::error!("gpu: jurnalul pe loc: {} randuri tinute scrise pe stick inainte de oprire ({})", n, l.path);
            }
        }
    }
}

/// The held rows, appended in one write and flushed.
fn write_held(l: &mut Live) {
    if l.held.is_empty() {
        return;
    }
    let text = core::mem::take(&mut l.held);
    let n_lines = core::mem::replace(&mut l.held_lines, 0);
    l.flush_calls = 0;
    l.last_write_us = crate::time::since_boot_us().unwrap_or(0);
    if l.failed.is_some() {
        return;
    }
    WRITING.store(true, core::sync::atomic::Ordering::Relaxed);
    let r = fs::write(&l.path, l.off, text.as_bytes())
        .map_err(|e| ("scriere", e))
        .and_then(|n| fs::flush(&l.path).map(|_| n).map_err(|e| ("sincronizare", e)));
    WRITING.store(false, core::sync::atomic::Ordering::Relaxed);
    match r {
        Ok(n) => {
            l.off += n as u64;
            l.lines += n_lines;
            HELD_WRITES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        }
        Err((step, err)) => l.failed = Some(format!("randul {} ({}): {}", l.lines + 1, step, err.message())),
    }
}

fn count_journal_time(t0: Option<u64>) {
    if let Some(d) = t0.zip(crate::time::since_boot_us()).map(|(a, b)| b.saturating_sub(a)) {
        JOURNAL_US.fetch_add(d, core::sync::atomic::Ordering::Relaxed);
    }
}

/// Stops the live journal: (path, lines written, first failure).
fn live_close() -> Option<(String, usize, Option<String>)> {
    LIVE.lock().take().map(|mut l| {
        write_held(&mut l); // P6-97: nothing held is lost when a command ends
        (l.path, l.lines, l.failed)
    })
}

/// P6-98 (C-148 point 1), scenario `jurnal-panica`: the batching and the panic path on the test disk. A row that must
/// be on the disk is there at once; 15 routine rows and 3 token flushes leave them in memory (fewer than 16 tokens,
/// less than a second); the 16th flush writes them; then 5 more routine rows are held and the kernel panics:
/// `tools/after-jurnal-panica.sh` finds all 22 rows on the disk.
#[cfg(feature = "test-jurnal-panica")]
pub fn self_test_panic() -> ! {
    let path = live_open("test jurnal-panica").expect("test: jurnalul pe loc nu se deschide pe /disk");
    let len = |path: &str| fs::read_all(path).map(|b| b.len()).unwrap_or(0);
    let row = |i: u32| Event::Value { what: "test jurnal-panica rand", value: i };
    live_line(&Event::Note("test jurnal-panica: inceput"), Flush::Now);
    let after_now = len(&path);
    for i in 0..15 {
        live_line(&row(i), Flush::Later);
    }
    for _ in 0..3 {
        live_flush();
    }
    assert!(len(&path) == after_now, "test: randurile de rutina au ajuns pe disc inainte de 16 simboluri");
    for _ in 3..FLUSH_TOKENS {
        live_flush();
    }
    assert!(len(&path) > after_now, "test: randurile de rutina nu au ajuns pe disc la 16 simboluri");
    crate::info!("test: jurnal-panica: 15 randuri tinute, scrise la a 16-a golire");
    // P6-112: during a generation (`GenHold`) nothing goes to the disk at the token flushes, and past `HELD_MAX` rows
    // the oldest half is dropped (counted), never written.
    {
        let before = len(&path);
        let dropped0 = DROPPED.load(core::sync::atomic::Ordering::Relaxed);
        let _hold = GenHold::start();
        for i in 0..1100u32 {
            live_line(&Event::Value { what: "test jurnal-panica inel", value: i }, Flush::Later);
            live_flush();
        }
        assert!(len(&path) == before, "test: in generare s-a scris pe disc");
        let dropped = DROPPED.load(core::sync::atomic::Ordering::Relaxed) - dropped0;
        assert!(dropped == HELD_MAX / 2, "test: randuri aruncate {} (astept {})", dropped, HELD_MAX / 2);
        crate::info!("test: jurnal-panica: in generare 1100 randuri si 1100 goliri fara nicio scriere pe disc; {} aruncate din inel", dropped);
    }
    for i in 15..20 {
        live_line(&row(i), Flush::Later);
    }
    crate::info!("test: jurnal-panica: 5 randuri tinute, urmeaza panica");
    panic!("panica intentionata de test cu randuri tinute in jurnalul gpu");
}

/// P6-100 (C-148 point 5), scenario `disc-propriu`: with /disk = the own disk marked `cyber.rw`, the journal opens there
/// (not on the writable stick), and closing it copies it to the stick for `trimite`.
#[cfg(feature = "test-disc-propriu")]
pub fn self_test_own_disk() {
    let path = live_open("test disc-propriu").expect("test: jurnalul pe loc nu se deschide");
    assert!(path.starts_with("/disk/raport/gpu-jurnal-"), "test: jurnalul nu e pe discul propriu: {}", path);
    live_line(&Event::Note("test disc-propriu: un rand"), Flush::Now);
    self_test_long_run(&path);
    let mut lines = Vec::new();
    close_and_check("gpu", false, &mut lines);
    for l in &lines {
        crate::info!("test: {}", l);
    }
    let copy = lines.iter().find_map(|l| l.split("copiat pe stick pentru trimite: ").nth(1)).expect("test: jurnalul nu a fost copiat pe stick");
    let copy = copy.split(' ').next().unwrap_or("");
    assert!(copy.starts_with("/usb/raport/gpu-jurnal-"), "test: copia nu e pe stick: {}", copy);
    assert!(fs::read_all(copy).ok() == fs::read_all(&path).ok(), "test: copia de pe stick difera de jurnal");
    crate::info!("test: discul propriu: jurnalul gpu pe {}, copiat identic pe {}", path, copy);
}

/// P6-522: 60 steps of 142 routine rows (what a step of 4 micro-batches writes) do not make the journal of the training
/// longer, while with the limit of one token they did; then a journal of 8 MiB: only its ends go to the stick.
#[cfg(feature = "test-disc-propriu")]
fn self_test_long_run(path: &str) {
    let grown = |r: gpu_core::diag::Routine| -> u64 {
        let _hold = GenHold::start();
        let mut j = journal(true);
        j.set_routine(Some(r));
        let before = fs::size(path).expect("test: jurnalul");
        for _ in 0..60 {
            (0..142).for_each(|i| j.push(Event::Note(super::gpu_i14::GEN_NOTES[i % 2])));
            j.flush_live();
        }
        fs::size(path).expect("test: jurnalul") - before
    };
    let new = grown(super::gpu_i14::step_routine_513(4));
    let old = grown(nvidia_ga104::kronos_fast::gen_routine(&super::gpu_i14::GEN_NOTES));
    crate::info!("test: jurnalul la 6 x 4, 60 de pasi: creste cu {} octeti (cu limita veche {} KiB)", new, old >> 10);
    assert!(new == 0 && old > 100 << 10, "test: jurnalul creste la fiecare pas");

    let long = "/disk/raport/jurnal-lung.txt";
    let mut text = String::from("# jurnal gpu de proba: primul rand\n");
    while text.len() < 8 << 20 {
        text.push_str(&format!("[rand {:08}] gpu: nota: un rand ca oricare altul\n", text.len()));
    }
    text.push_str("ultimul rand\n");
    fs::create(long, Kind::File).and_then(|_| fs::write(long, 0, text.as_bytes())).expect("test: jurnalul lung");
    let row = copy_to_stick(long).expect("test: jurnalul lung nu se copiaza");
    let copy = row.strip_prefix("copiat pe stick pentru trimite: ").and_then(|r| r.split(' ').next()).expect("test: randul copiei");
    let got = fs::read_all(copy).expect("test: copia jurnalului lung");
    let got = core::str::from_utf8(&got).expect("test: copia nu e text");
    let cut = got.lines().filter(|l| l.starts_with("# aici lipsesc ")).count();
    let whole_rows = got.lines().all(|l| l.starts_with('#') || l.starts_with("[rand ") && l.ends_with("altul") || l == "ultimul rand");
    assert!(got.len() < 3 << 19 && got.starts_with("# jurnal gpu de proba") && got.ends_with("ultimul rand\n") && cut == 1 && whole_rows, "test: copia jurnalului lung: {} octeti, {} randuri de taiere, randuri intregi {}", got.len(), cut, whole_rows);
    crate::info!("test: jurnal de {} octeti: {}", text.len(), row);
    let _ = fs::remove(long);
    let _ = fs::remove(copy);
}

/// The journal of one command: live on the stick when `path` is set, in memory only otherwise.
pub(super) fn journal(live: bool) -> Journal {
    if live {
        Journal::with_live_sink(JOURNAL_CAP, LiveSink { line: live_line, flush: live_flush })
    } else {
        Journal::new(JOURNAL_CAP)
    }
}

/// Closes the live journal and reports it; for I6 also reads it back and checks the write order (`i6_log::check_i6`,
/// configuration lines left out: Bus Master is not part of I6). Returns whether the check passed (true when not asked).
pub(super) fn close_and_check(p: &str, check_i6: bool, lines: &mut Vec<String>) -> bool {
    let Some((path, n, failed)) = live_close() else { return !check_i6 };
    match failed {
        None => lines.push(format!("{}: jurnalul pe loc: {} ({} randuri, fiecare scris pe loc)", p, path, n)),
        Some(why) => lines.push(format!("{}: jurnalul pe loc: {}: scrierea a ESUAT la {}", p, path, why)),
    }
    if let Some(row) = copy_to_stick(&path) {
        lines.push(format!("{}: jurnalul pe discul propriu: {}", p, row));
    }
    // P6-83 (C-113): where the stick's time went (since power-on), to tell a slow stick from a slow driver.
    if path.starts_with("/usb") {
        lines.push(format!("{}: {}", p, crate::drivers::usb::storage::timing_line()));
    }
    if !check_i6 {
        return true;
    }
    let text = match fs::read_all(&path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => {
            lines.push(format!("{}: verificarea jurnalului: nu se poate citi {}: {}", p, path, e.message()));
            return false;
        }
    };
    let events: Vec<Event> = text
        .lines()
        .filter_map(nvidia_ga104::i6_log::parse_line)
        .filter(|e| matches!(e, Event::MmioRead { .. } | Event::MmioWrite { .. }))
        .collect();
    match nvidia_ga104::i6_log::check_i6(&events) {
        Ok(s) => {
            let secs: Vec<String> =
                s.sections.iter().map(|(imem, b)| format!("{} {} blocuri", if *imem { "IMEM" } else { "DMEM" }, b)).collect();
            lines.push(format!(
                "{}: verificarea jurnalului de pe disc (i6_log): TRECE ({} scrieri I6; {})",
                p, s.writes, secs.join(", ")
            ));
            true
        }
        Err(e) => {
            lines.push(format!(
                "{}: verificarea jurnalului de pe disc (i6_log): NU TRECE la scrierea {} ({:#x}): {}",
                p, e.write_index, e.offset, e.what
            ));
            false
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The DMA area (contiguous RAM below 4 GiB), allocated once and pinned: the card may read it by DMA.
// ---------------------------------------------------------------------------------------------------------------

#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
static DMA: crate::sched::Mutex<Option<u64>> = crate::sched::Mutex::new(None);

/// Copies `img` into the DMA area (zeros after it), reads it back, and describes it for the falcon loader.
#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
pub(super) fn dma_put(img: &[u8]) -> Result<DmaImage, String> {
    let cap = (DMA_PAGES * 4096) as usize;
    if img.is_empty() || img.len() > cap || img.len() % hs_load::BLOCK as usize != 0 {
        return Err(format!("imaginea are {} octeti (trebuie multiplu de 256, cel mult {})", img.len(), cap));
    }
    let mut slot = DMA.lock();
    let phys = match *slot {
        Some(p) => p,
        None => {
            let p = crate::mem::frame::alloc_contiguous_between(DMA_PAGES, 16 << 20, 1 << 32)
                .ok_or_else(|| String::from("nu exista 64 KiB contigui sub 4 GiB"))?;
            crate::mem::frame::pin(p, DMA_PAGES, "gpu-i6"); // the card reads here by DMA: never given to anyone else
            *slot = Some(p);
            p
        }
    };
    let va = crate::mem::map::phys_to_virt(phys);
    // SAFETY: [phys, phys + 64 KiB) are DMA_PAGES frames allocated above for this area only (pinned, never freed),
    // reached through the HHDM; `img.len() <= cap` was checked.
    let area = unsafe { core::slice::from_raw_parts_mut(va, cap) };
    area[..img.len()].copy_from_slice(img);
    area[img.len()..].fill(0);
    if area[..img.len()] != *img {
        return Err(String::from("recitirea din RAM difera"));
    }
    Ok(DmaImage { phys, len: img.len() as u32 })
}

/// What the falcon reads at `image` (for the model in `--sim`): the DMA area itself.
#[cfg(feature = "test-gpu-sim")]
pub(super) fn dma_bytes(image: &DmaImage) -> Vec<u8> {
    let va = crate::mem::map::phys_to_virt(image.phys);
    // SAFETY: `image` was returned by `dma_put` (inside the pinned DMA area).
    unsafe { core::slice::from_raw_parts(va, image.len as usize) }.to_vec()
}

// ---------------------------------------------------------------------------------------------------------------
// The sequence, shared by the real board and the models.
// ---------------------------------------------------------------------------------------------------------------

/// Steps 1 of the window, read only: FWSEC in the VBIOS, then `i6_check` (fuse, VRAM, WPR2, FRTS).
pub(super) fn prepare<M: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    win: &mut M,
    journal: &mut Journal,
    clock: &mut K,
    lines: &mut Vec<String>,
) -> Option<(FwsecLocation, I6Check)> {
    use nvidia_ga104::firmware::{GspRole, GSP_570_144};
    let loc = match gpu::locate_fwsec(win, journal, clock) {
        Ok(l) => l,
        Err(e) => {
            lines.push(format!("{}: FWSEC in VBIOS: {}", p, e));
            return None;
        }
    };
    lines.push(format!(
        "{}: FWSEC in VBIOS: descriptor v{} la PROM {:#x}, ucode_id {}, {} semnaturi (masca {:#06x}), {} octeti",
        p, loc.desc.version(), loc.desc_prom, loc.desc.ucode_id, loc.desc.signature_count, loc.desc.signature_versions,
        loc.desc.stored_size
    ));
    let size = |r: GspRole| GSP_570_144.iter().find(|f| f.role == r).map(|f| f.size).unwrap_or(0);
    let c = match nvidia_ga104::i6_check::i6_check(win, journal, &loc.desc, size(GspRole::Bootloader), size(GspRole::GspRm)) {
        Ok(c) => c,
        Err(e) => {
            lines.push(format!("{}: I6-citire: {}", p, e));
            return None;
        }
    };
    lines.push(format!(
        "{}: siguranta FWSEC {:#x}: versiunea {} -> semnatura {} din VBIOS",
        p, c.signature.fuse_offset, c.signature.fuse_version, c.signature.index
    ));
    lines.push(format!("{}: VRAM {} MiB; FRTS {:#x}..{:#x}", p, c.fb_size >> 20, c.frts.0, c.frts.1));
    lines.push(match c.wpr2 {
        None => format!("{}: WPR2 coborat (pornire rece): bun", p),
        Some((s, e)) => format!("{}: WPR2 DEJA RIDICAT {:#x}..{:#x}: trebuie oprire completa (cablul scos 30 s)", p, s, e),
    });
    lines.push(format!("{}: criteriul I6-citire: {}", p, if c.passes() { "TRECE" } else { "NU TRECE" }));
    Some((loc, c))
}

/// Step 2, nothing written to the card: FWSEC and the chosen signature copied from the VBIOS, the FRTS command patched
/// in (`hs_load::fwsec_frts_image`).
#[cfg_attr(not(feature = "gpu-scrie"), allow(dead_code))]
pub(super) fn build_image<M: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    win: &mut M,
    journal: &mut Journal,
    clock: &mut K,
    loc: &FwsecLocation,
    c: &I6Check,
    lines: &mut Vec<String>,
) -> Option<(HsUcode, Vec<u8>)> {
    use nvidia_ga104::{fwsec, vbios};
    let r = fwsec::read_ucode_and_signature(win, journal, clock, vbios::VBIOS_TIMEOUT_US, loc, c.signature.index)
        .and_then(|(ucode, sig)| {
            let img = hs_load::fwsec_frts_image(&loc.desc, &ucode, &sig, c.frts.0)?;
            Ok((HsUcode::from_fwsec_v3(&loc.desc)?, img))
        });
    match r {
        Ok((u, img)) => {
            lines.push(format!(
                "{}: pasul 2: FWSEC copiat din VBIOS in RAM cu semnatura {} si comanda FRTS: {:#x} octeti ({} blocuri de 256 B); nimic scris in placa",
                p, c.signature.index, img.len(), img.len() / 256
            ));
            Some((u, img))
        }
        Err(e) => {
            lines.push(format!("{}: pasul 2 (FWSEC in RAM): {}; STOP, nimic scris", p, e));
            None
        }
    }
}

/// Steps 3–5: Bus Master on, FWSEC-FRTS through the guarded window, Bus Master back to its old value (also after an
/// I6 failure). Returns whether I6 passed and Bus Master is back.
#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
fn run_writes<C: ConfigSpace + ?Sized, W: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    cfg: &mut C,
    rw: &mut W,
    clock: &mut K,
    journal: &mut Journal,
    ucode: &HsUcode,
    image: &DmaImage,
    frts: (u64, u64),
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
) -> bool {
    use gpu_pci::bus_master::{restore_command, set_bus_master, BusMasterPermit};
    let bm = BusMasterPermit::new("C-52 I6 (P6-40)");
    let old = match set_bus_master(cfg, &bm, journal, true) {
        Ok(o) => o,
        Err(e) => {
            lines.push(format!("{}: pasul 3 (Bus Master pornit): {}; STOP, nimic scris in registre", p, e));
            return false;
        }
    };
    lines.push(format!(
        "{}: pasul 3: Bus Master pornit (COMMAND {:#06x} -> {:#06x})",
        p, old, cfg.read32(PCI_COMMAND) as u16
    ));
    let i6_ok = i6_falcon(p, rw, clock, journal, ucode, image, frts, permit, lines);
    let back = match restore_command(cfg, &bm, journal, old) {
        Ok(()) if cfg.read32(PCI_COMMAND) as u16 == old => {
            lines.push(format!("{}: pasul 5: Bus Master oprit la loc (COMMAND {:#06x}, ca inainte)", p, old));
            true
        }
        Ok(()) => {
            lines.push(format!("{}: pasul 5: COMMAND {:#06x}, nu {:#06x} -> oprire completa", p, cfg.read32(PCI_COMMAND) as u16, old));
            false
        }
        Err(e) => {
            lines.push(format!("{}: pasul 5: Bus Master NU s-a pus la loc: {} -> oprire completa (cablul scos 30 s)", p, e));
            false
        }
    };
    i6_ok && back
}

/// Step 4 alone (no Bus Master): FWSEC-FRTS through the guarded GSP window. Shared by `gpu i6 --scrie` and the
/// `i6-fwsec-frts` step of `gpu lant`. Returns whether I6 passed.
#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
pub(super) fn i6_falcon<W: Mmio + ?Sized, K: Clock + ?Sized>(
    p: &str,
    rw: &mut W,
    clock: &mut K,
    journal: &mut Journal,
    ucode: &HsUcode,
    image: &DmaImage,
    frts: (u64, u64),
    permit: Option<&HardwareWritePermit>,
    lines: &mut Vec<String>,
) -> bool {
    let i6 = GuardedBar0::new(rw, journal, permit).and_then(|mut b| falcon::fwsec_frts_dma(&mut b, clock, ucode, image, frts));
    let ok = match &i6 {
        Ok(w) => {
            lines.push(format!("{}: pas I6 FWSEC-FRTS: ok; WPR2 {:#x}..{:#x} (= regiunea FRTS)", p, w.start, w.end));
            true
        }
        Err(e) => {
            lines.push(format!("{}: pas I6 FWSEC-FRTS: ESEC: {} (oprit la prima eroare)", p, e));
            false
        }
    };
    lines.push(wpr2_detail(p, rw, journal, frts));
    ok
}

/// P6-44 (C-61), P6-46 (C-66): after I6, success or not, the raw WPR2 registers and the form of the end the board
/// wrote (`falcon::read_frts_after_i6`: 3 status reads, journalled, no permit, no write path). On 4 nov the board's HI
/// was the start of the last 128 KiB block of the FRTS region; this line names that form.
fn wpr2_detail<W: Mmio + ?Sized>(p: &str, rw: &mut W, journal: &mut Journal, frts: (u64, u64)) -> String {
    match falcon::read_frts_after_i6(rw, journal, frts) {
        Ok(c) => format!(
            "{}: WPR2 citit dupa I6: LO {:#010x} HI {:#010x} (capat: {}) = {:#x}..{:#x}",
            p,
            c.lo_raw,
            c.hi_raw,
            c.form.label(),
            c.wpr2.start,
            c.wpr2.end
        ),
        Err(e) => format!("{}: WPR2 citit dupa I6: {}", p, e),
    }
}

#[cfg_attr(not(any(feature = "gpu-scrie", feature = "test-gpu-sim")), allow(dead_code))]
pub(super) fn writes_summary(p: &str, journal: &Journal) -> String {
    let (mut cfg, mut bar0) = (0usize, 0usize);
    for e in journal.events() {
        match e {
            Event::ConfigWrite { .. } => cfg += 1,
            Event::MmioWrite { .. } => bar0 += 1,
            _ => {}
        }
    }
    format!(
        "{}: scrieri in placa: {} in configuratie (Bus Master), {} in registrele GSP{}",
        p, cfg, bar0,
        if journal.dropped() > 0 { " (jurnalul din memorie a pierdut cele mai vechi; fisierul le are pe toate)" } else { "" }
    )
}

// ---------------------------------------------------------------------------------------------------------------
// The real board.
// ---------------------------------------------------------------------------------------------------------------

/// The first NVIDIA board the Cyber-GPU probe accepts, with BAR0, or the reason there is none.
pub(super) fn board(lines: &mut Vec<String>) -> Option<(crate::pci::Device, u64)> {
    let nv: Vec<crate::pci::Device> = gpu::display_devices().into_iter().filter(|d| d.vendor == NVIDIA).collect();
    let Some(d) = nv.into_iter().next() else {
        lines.push(String::from("nicio placa NVIDIA"));
        return None;
    };
    let mut cfg = ReadOnlyConfig { dev: &d, refused: 0 };
    let addr = gpu_core::PciAddress { segment: 0, bus: d.bus, dev: d.dev, func: d.func };
    let c = match nvidia_ga104::probe::probe_config(&mut cfg, Some(addr)) {
        Ok(c) => c,
        Err(e) => {
            lines.push(format!("gpu0: {} cyber-gpu {}: {}", d.address(), CYBER_GPU_REV, e));
            // P6-85 (C-116): say why when it is the laptop's GA106 (known to the library, but only for reading).
            if let Some((fam, m)) = nvidia_ga104::ids::lookup_ampere(d.vendor, d.device) {
                if !fam.writes_allowed() {
                    lines.push(format!("gpu0: {} ({}): {}", m.name, fam.name(), gpu::GA106_READ_ONLY));
                }
            }
            return None;
        }
    };
    lines.push(format!("gpu0: {} {} (BAR0 {:#x}), cyber-gpu {}", d.address(), c.model, c.bar0, CYBER_GPU_REV));
    if d.command() & 0b10 == 0 {
        lines.push(String::from("gpu0: Memory Space oprit de firmware (nu il pornim); nimic citit"));
        return None;
    }
    if crate::time::since_boot_us().is_none() {
        lines.push(String::from("gpu0: ceasul (TSC) nu e calibrat: limitele de timp nu se pot tine; nimic citit"));
        return None;
    }
    let bar0 = c.bar0 & !0xFFF;
    Some((d, bar0))
}

/// P6-506: above `2 * FINISH_SHOWN` lines (a long #513 run has one every 10 steps: 5 010 at 1.6), the screen shows only the
/// first and the last `FINISH_SHOWN`; the serial port, the ring and the report get all of them. On the board each line on
/// the screen took ~100 ms on a processor that writes it uncached: the list's safety clock (5 min after the last step)
/// ran out in the middle of these lines, and the machine restarted before the report was written.
const FINISH_SHOWN: usize = 100;

pub(super) fn finish(mut lines: Vec<String>) -> Vec<String> {
    let n = lines.len();
    let long = n > 2 * FINISH_SHOWN;
    // Marks in the list's report (on the stick at once) around a long writing, so a silence can be placed.
    let (t0, moves0) = (crate::time::uptime_ms().unwrap_or(0), crate::gfx::framebuffer::moves());
    if long {
        crate::shell::auto::progress(&format!("lantul placii inchis; scriu {} randuri in jurnalul nucleului (P6-506)", n));
    }
    for (k, l) in lines.iter().enumerate() {
        if long && k == FINISH_SHOWN {
            crate::info!("gpu: {} randuri din mijloc nu se scriu pe ecran (P6-506; raportul si serialul le au pe toate)", n - 2 * FINISH_SHOWN);
        }
        if long && (FINISH_SHOWN..n - FINISH_SHOWN).contains(&k) {
            crate::log::off_screen(format_args!("gpu: {}", l));
        } else {
            crate::info!("gpu: {}", l);
        }
    }
    if long {
        crate::shell::auto::progress(&format!(
            "cele {} randuri scrise in {} ms (ecranul mutat de {} ori); urmeaza raportul programului",
            n, crate::time::uptime_ms().unwrap_or(0).saturating_sub(t0), crate::gfx::framebuffer::moves() - moves0
        ));
    }
    lines.shrink_to_fit();
    lines
}

/// `gpu pregatire-i6`: read only, on the real board. The journal goes live to the stick when one is writable.
pub fn prepare_i6() -> Vec<String> {
    let mut lines = Vec::new();
    let Some((_d, bar0)) = board(&mut lines) else { return finish(lines) };
    let live = match live_open("gpu pregatire-i6") {
        Ok(_) => true,
        Err(why) => {
            lines.push(format!("gpu0: jurnalul pe loc: nu (stick: {}); doar in log", why));
            false
        }
    };
    let mut j = journal(live);
    let (refused, remaps, map_failed) = {
        let _guard = WINDOW_LOCK.lock();
        let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
        let _ = prepare("gpu0", &mut win, &mut j, &mut TscClock, &mut lines);
        (win.refused + gpu::journal_writes(&j), win.remaps, win.map_failed)
    };
    close_and_check("gpu0", false, &mut lines);
    if map_failed {
        lines.push(String::from("gpu0: maparea ferestrei a esuat (citirile au dat FFFFFFFF)"));
    }
    lines.push(format!("gpu0: {} pagini mapate pe rand (doar citire, fereastra de 16 MiB)", remaps));
    lines.push(gpu::writes_line(refused));
    finish(lines)
}

/// `gpu i6 --scrie` in a build without `gpu-scrie`: nothing can reach the card.
#[cfg(not(feature = "gpu-scrie"))]
pub fn i6_write() -> Vec<String> {
    finish(alloc::vec![String::from(
        "gpu i6 --scrie: exista doar pe stick-ul de test (optiunea gpu-scrie); acest sistem nu poate scrie in placa video"
    )])
}

/// `gpu i6 --scrie` on the real board (test stick only; the shell asked for `DA` first).
#[cfg(feature = "gpu-scrie")]
pub fn i6_write() -> Vec<String> {
    let p = "gpu0";
    let mut lines = Vec::new();
    let Some((d, bar0)) = board(&mut lines) else { return finish(lines) };
    let permit = match HardwareWritePermit::new("C-52 I6: fereastra cu Adrian (P6-40)") {
        Ok(x) => x,
        Err(e) => {
            lines.push(format!("{}: {}", p, e));
            return finish(lines);
        }
    };
    // The live journal is a condition: without it nothing is written.
    if let Err(why) = live_open("gpu i6 --scrie") {
        lines.push(format!("{}: jurnalul pe stick nu se poate scrie ({}): STOP, nimic scris in placa", p, why));
        return finish(lines);
    }
    let mut j = journal(true);
    let mut clock = TscClock;
    let _guard = WINDOW_LOCK.lock();
    let prepared = {
        let mut win = ReadOnlyBar0Window::with_len(bar0, nvidia_ga104::fuse::FUSE_WINDOW);
        prepare(p, &mut win, &mut j, &mut clock, &mut lines).and_then(|(loc, c)| {
            if !c.passes() {
                lines.push(format!("{}: STOP: WPR2 deja ridicat; nimic scris", p));
                return None;
            }
            build_image(p, &mut win, &mut j, &mut clock, &loc, &c, &mut lines).map(|(u, img)| (u, img, c.frts))
        })
    };
    let ok = match prepared {
        None => false,
        Some((u, img, frts)) => match dma_put(&img) {
            Err(why) => {
                lines.push(format!("{}: zona DMA: {}; STOP, nimic scris", p, why));
                false
            }
            Ok(image) => {
                lines.push(format!("{}: zona DMA: {:#x} octeti la adresa fizica {:#x} (sub 4 GiB, recitita)", p, image.len, image.phys));
                let mut cfg = hw::BusMasterOnlyConfig { dev: &d, refused: 0 };
                let mut rw = hw::GspWriteWindow::new(bar0);
                let ok = run_writes(p, &mut cfg, &mut rw, &mut clock, &mut j, &u, &image, frts, Some(&permit), &mut lines);
                if cfg.refused + rw.refused > 0 {
                    lines.push(format!("{}: adaptoarele OS au REFUZAT {} scrieri cerute in afara gardului", p, cfg.refused + rw.refused));
                }
                ok
            }
        },
    };
    lines.push(writes_summary(p, &j));
    let checked = close_and_check(p, ok, &mut lines);
    lines.push(format!(
        "{}: rezultat I6: {}",
        p,
        if ok && checked { "TRECE (fa poza, apoi oprire completa: cablul scos 30 s)" } else { "NU TRECE (poza cu toate randurile; oprire completa; nu repeta)" }
    ));
    finish(lines)
}

/// The adapters that can reach the card: only in the test-stick build (`gpu-scrie`), each with its own fence.
#[cfg(feature = "gpu-scrie")]
pub(super) mod hw {
    use super::{gpu, CMD_BUS_MASTER, GSP_HI, GSP_LO, PCI_COMMAND};
    use crate::mem::paging;

    /// Configuration space: reads anywhere; the only write let through is Command with nothing but bit 2 changed.
    pub(crate) struct BusMasterOnlyConfig<'a> {
        pub(crate) dev: &'a crate::pci::Device,
        pub(crate) refused: usize,
    }

    impl gpu_core::hal::ConfigSpace for BusMasterOnlyConfig<'_> {
        fn read32(&mut self, offset: u16) -> u32 {
            self.dev.read32(offset & 0xFFC)
        }
        fn write32(&mut self, offset: u16, value: u32) {
            let now = self.dev.command();
            if offset & 0xFFC != PCI_COMMAND || value >> 16 != 0 || (value as u16 ^ now) & !CMD_BUS_MASTER != 0 {
                self.refused += 1;
                crate::warn!("gpu: scriere refuzata in configuratia PCI (gardul Bus Master): {:#x} <- {:#010x}", offset, value);
                return;
            }
            self.dev.write32(PCI_COMMAND, value);
        }
    }

    /// P6-85 (C-116, the "minimal wake-up"): configuration space: reads anywhere; the only write let through is
    /// Command with nothing but bit 1 (Memory Space) changed. Every other write is refused and counted.
    pub(crate) struct MemorySpaceOnlyConfig<'a> {
        pub(crate) dev: &'a crate::pci::Device,
        pub(crate) refused: usize,
        pub(crate) written: usize,
    }

    impl gpu_core::hal::ConfigSpace for MemorySpaceOnlyConfig<'_> {
        fn read32(&mut self, offset: u16) -> u32 {
            self.dev.read32(offset & 0xFFC)
        }
        fn write32(&mut self, offset: u16, value: u32) {
            let now = self.dev.command();
            if offset & 0xFFC != PCI_COMMAND || value >> 16 != 0 || (value as u16 ^ now) & !super::CMD_MEMORY_SPACE != 0 {
                self.refused += 1;
                crate::warn!("gpu: scriere refuzata in configuratia PCI (gardul Memory Space): {:#x} <- {:#010x}", offset, value);
                return;
            }
            self.written += 1;
            self.dev.write32(PCI_COMMAND, value);
        }
    }

    /// The whole 16 MiB BAR0 for reads; writes only inside the GSP window. One page mapped at a time (uncached).
    pub(crate) struct GspWriteWindow {
        phys: u64,
        mapped: Option<u64>,
        /// P6-56 (I7): the SEC2 window (0x840000-0x843FFF) is writable too (Booter runs on SEC2).
        sec2: bool,
        pub(crate) refused: usize,
    }

    /// The SEC2 falcon window (P6-56, I7 only).
    pub(crate) const SEC2_LO: u64 = 0x84_0000;
    pub(crate) const SEC2_HI: u64 = 0x84_3FFF;

    impl GspWriteWindow {
        pub(crate) fn new(phys: u64) -> Self {
            GspWriteWindow { phys, mapped: None, sec2: false, refused: 0 }
        }
        /// I7: writes inside the GSP or the SEC2 window, nothing else.
        #[cfg_attr(not(feature = "gpu-scrie"), allow(dead_code))]
        pub(crate) fn with_sec2(phys: u64) -> Self {
            GspWriteWindow { phys, mapped: None, sec2: true, refused: 0 }
        }
        fn page(&mut self, offset: u64) -> Option<u64> {
            let page = offset & !0xFFF;
            if self.mapped != Some(page) {
                if self.mapped.take().is_some() {
                    paging::unmap(gpu::WINDOW);
                }
                let flags = paging::NO_EXECUTE | paging::WRITABLE | gpu::UNCACHED;
                paging::map(gpu::WINDOW, self.phys + page, flags).ok()?;
                self.mapped = Some(page);
            }
            Some(gpu::WINDOW + (offset & 0xFFF))
        }
    }

    impl gpu_core::hal::Mmio for GspWriteWindow {
        fn len(&self) -> u64 {
            nvidia_ga104::fuse::FUSE_WINDOW
        }
        fn read32_raw(&mut self, offset: u64) -> u32 {
            let offset = offset.min(nvidia_ga104::fuse::FUSE_WINDOW - 4) & !3;
            match self.page(offset) {
                // SAFETY: `va` is the uncached mapping of the BAR0 page holding `offset` (4-byte aligned, inside BAR0).
                Some(va) => unsafe { (va as *const u32).read_volatile() },
                None => u32::MAX,
            }
        }
        fn write32_raw(&mut self, offset: u64, value: u32) {
            let in_sec2 = self.sec2 && (SEC2_LO..=SEC2_HI - 3).contains(&offset);
            if !((GSP_LO..=GSP_HI - 3).contains(&offset) || in_sec2) || offset & 3 != 0 {
                self.refused += 1;
                crate::warn!("gpu: scriere refuzata in afara ferestrelor GSP/SEC2: {:#x} <- {:#010x}", offset, value);
                return;
            }
            match self.page(offset) {
                // SAFETY: the uncached, writable mapping of the BAR0 page holding `offset`, which is inside the GSP
                // window, or the SEC2 window when `sec2` (checked above). Reached only in the gpu-scrie build, after `DA`, under a HardwareWritePermit.
                Some(va) => unsafe { (va as *mut u32).write_volatile(value) },
                None => self.refused += 1,
            }
        }
    }

    impl Drop for GspWriteWindow {
        fn drop(&mut self) {
            if self.mapped.take().is_some() {
                paging::unmap(gpu::WINDOW);
            }
        }
    }

    /// P6-56 step 2b (golden, I9): the VRAM-window fence. Reads anywhere in BAR0; writes only to the four registers of
    /// `vram_window::CONTROL_REGISTERS` (the window base, the TLB invalidate) and the PRAMIN range the window shows.
    /// It maps its own page (`VRAM_FENCE_VA`, next to `gpu::WINDOW`), so it can live next to a `GspWriteWindow`.
    pub(crate) struct VramFence {
        phys: u64,
        mapped: Option<u64>,
        pub(crate) refused: usize,
    }

    /// The page this fence maps BAR0 at (one page after the GSP window's page, unused by anything else).
    const VRAM_FENCE_VA: u64 = gpu::WINDOW + 0x1000;
    /// `NV_PRAMIN`: the 1 MiB of BAR0 that shows VRAM at the window base.
    pub(crate) const PRAMIN_LO: u64 = 0x70_0000;
    pub(crate) const PRAMIN_HI: u64 = 0x7F_FFFF;

    impl VramFence {
        pub(crate) fn new(phys: u64) -> Self {
            VramFence { phys, mapped: None, refused: 0 }
        }
        fn page(&mut self, offset: u64) -> Option<u64> {
            let page = offset & !0xFFF;
            if self.mapped != Some(page) {
                if self.mapped.take().is_some() {
                    paging::unmap(VRAM_FENCE_VA);
                }
                let flags = paging::NO_EXECUTE | paging::WRITABLE | gpu::UNCACHED;
                paging::map(VRAM_FENCE_VA, self.phys + page, flags).ok()?;
                self.mapped = Some(page);
            }
            Some(VRAM_FENCE_VA + (offset & 0xFFF))
        }
    }

    impl gpu_core::hal::Mmio for VramFence {
        fn len(&self) -> u64 {
            nvidia_ga104::fuse::FUSE_WINDOW
        }
        fn read32_raw(&mut self, offset: u64) -> u32 {
            let offset = offset.min(nvidia_ga104::fuse::FUSE_WINDOW - 4) & !3;
            match self.page(offset) {
                // SAFETY: `va` is the uncached mapping of the BAR0 page holding `offset` (4-byte aligned, inside BAR0).
                Some(va) => unsafe { (va as *const u32).read_volatile() },
                None => u32::MAX,
            }
        }
        fn write32_raw(&mut self, offset: u64, value: u32) {
            let control = nvidia_ga104::vram_window::CONTROL_REGISTERS.iter().any(|&r| u64::from(r) == offset);
            if !(control || (PRAMIN_LO..=PRAMIN_HI - 3).contains(&offset)) || offset & 3 != 0 {
                self.refused += 1;
                crate::warn!("gpu: scriere refuzata in afara ferestrei VRAM: {:#x} <- {:#010x}", offset, value);
                return;
            }
            match self.page(offset) {
                // SAFETY: the uncached, writable mapping of the BAR0 page holding `offset`, which is one of the VRAM
                // window's control registers or inside PRAMIN (checked above). Reached only in the gpu-scrie build,
                // after `DA`, under a HardwareWritePermit (VramWindow refuses a real BAR without one).
                Some(va) => unsafe { (va as *mut u32).write_volatile(value) },
                None => self.refused += 1,
            }
        }
    }

    impl Drop for VramFence {
        fn drop(&mut self) {
            if self.mapped.take().is_some() {
                paging::unmap(VRAM_FENCE_VA);
            }
        }
    }

    /// P6-56 step 3 (I10): the work-channel doorbell fence. Exactly one write is possible: `push::DOORBELL` (0xBB0090)
    /// with the token GSP-RM gave at I9; everything else is refused and counted. It never reads (the doorbell is a
    /// write-only register in RM's use; reading it is not documented), so reads give `u32::MAX`.
    pub(crate) struct DoorbellFence {
        phys: u64,
        token: u32,
        mapped: bool,
        pub(crate) refused: usize,
        pub(crate) rung: u32,
    }

    /// Its own page, two pages after the GSP window's page (unused by anything else).
    const DOORBELL_FENCE_VA: u64 = gpu::WINDOW + 0x2000;

    impl DoorbellFence {
        #[cfg_attr(not(feature = "gpu-scrie"), allow(dead_code))]
        pub(crate) fn new(phys: u64, token: u32) -> Self {
            DoorbellFence { phys, token, mapped: false, refused: 0, rung: 0 }
        }
    }

    impl gpu_core::hal::Mmio for DoorbellFence {
        fn len(&self) -> u64 {
            nvidia_ga104::fuse::FUSE_WINDOW
        }
        fn read32_raw(&mut self, _offset: u64) -> u32 {
            u32::MAX
        }
        fn write32_raw(&mut self, offset: u64, value: u32) {
            if offset != nvidia_ga104::push::DOORBELL || value != self.token {
                self.refused += 1;
                crate::warn!("gpu: scriere refuzata (nu e soneria canalului cu jetonul lui): {:#x} <- {:#010x}", offset, value);
                return;
            }
            if !self.mapped {
                let flags = paging::NO_EXECUTE | paging::WRITABLE | gpu::UNCACHED;
                if paging::map(DOORBELL_FENCE_VA, self.phys + (offset & !0xFFF), flags).is_err() {
                    self.refused += 1;
                    return;
                }
                self.mapped = true;
            }
            // SAFETY: the uncached, writable mapping of the BAR0 page holding the work-channel doorbell; the offset and
            // the value are exactly the documented doorbell and GSP-RM's token (checked above). Reached only in the
            // gpu-scrie build, in the I10 step of `gpu lant`, after `DA`, golden and I9 passed in the same chain.
            unsafe { ((DOORBELL_FENCE_VA + (offset & 0xFFF)) as *mut u32).write_volatile(value) };
            self.rung += 1;
        }
    }

    impl Drop for DoorbellFence {
        fn drop(&mut self) {
            if self.mapped {
                paging::unmap(DOORBELL_FENCE_VA);
            }
        }
    }

    /// P6-101 (C-151 point 3 / C-152 point 1): the configuration space of the GPU function for the reset from inside
    /// (FLR, `gpu_pci::flr`). Reads anywhere; writes only where the saved configuration is put back or the reset is
    /// asked: the header 0x04..0x3c (Command, BARs, interrupt line), the PCIe capability's Device/Link Control 1 and
    /// 2 (+0x08, +0x10, +0x28, +0x30) and the MSI capability. Anything else is refused and counted.
    pub(crate) struct FlrConfig<'a> {
        dev: &'a crate::pci::Device,
        pcie: Option<u16>,
        msi: Option<u16>,
        pub(crate) refused: usize,
    }

    impl<'a> FlrConfig<'a> {
        pub(crate) fn new(dev: &'a crate::pci::Device) -> Self {
            FlrConfig { dev, pcie: dev.capability(0x10), msi: dev.capability(0x05), refused: 0 }
        }

        fn allowed(&self, off: u16) -> bool {
            (0x04..=0x3c).contains(&off)
                || self.pcie.is_some_and(|c| [0x08, 0x10, 0x28, 0x30].iter().any(|d| off == c + d))
                || self.msi.is_some_and(|c| (c..c + 0x18).contains(&off))
        }
    }

    impl gpu_core::hal::ConfigSpace for FlrConfig<'_> {
        fn read32(&mut self, offset: u16) -> u32 {
            self.dev.read32(offset & 0xFFC)
        }
        fn write32(&mut self, offset: u16, value: u32) {
            let off = offset & 0xFFC;
            if !self.allowed(off) {
                self.refused += 1;
                crate::warn!("gpu: scriere refuzata in configuratia PCI (gardul FLR): {:#x} <- {:#010x}", off, value);
                return;
            }
            self.dev.write32(off, value);
        }
    }

    /// The board for `nvidia_ga104::flr_reset`: BAR0 read-only (WPR2, GFW boot) and the FLR configuration fence.
    pub(crate) struct FlrBoardHw<'a> {
        pub(crate) cfg: FlrConfig<'a>,
        pub(crate) bar0: gpu::ReadOnlyBar0Window,
    }

    impl<'a> nvidia_ga104::flr_reset::FlrBoard for FlrBoardHw<'a> {
        type Bar0 = gpu::ReadOnlyBar0Window;
        type Cfg = FlrConfig<'a>;
        fn bar0(&mut self) -> &mut Self::Bar0 {
            &mut self.bar0
        }
        fn cfg(&mut self) -> &mut Self::Cfg {
            &mut self.cfg
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// SIMULARE (test builds): the same functions on the gpu-sim models.
// ---------------------------------------------------------------------------------------------------------------

/// The read side of the workstation board: BAR0 16 MiB with the ASUS-like VBIOS chain and a GA10x-like FWSEC, the
/// FWSEC fuse at version 1, VRAM 8 GiB, WPR2 down. All values SIM.
#[cfg(feature = "test-gpu-sim")]
pub(super) fn sim_board() -> gpu_sim::mmio::SimMmio {
    use gpu_sim::{mmio::SimMmio, rom};
    let mut m = SimMmio::ga104_bar0();
    m.load_bytes(nvidia_ga104::regs::PROM_BASE, &rom::asus_like_chain_with_fwsec(&rom::SimFwsec::ga10x_like()));
    // SIM: the FWSEC of `SimFwsec` has ucode_id 0x0a; fuse version 1 (one bit), 8 GiB of VRAM.
    let fuse = nvidia_ga104::fuse::ucode_fuse_offset(nvidia_ga104::fuse::FuseEngine::Gsp, 0x0a).unwrap_or(0);
    m.set(fuse, 0b1);
    m.set(nvidia_ga104::i6_check::NV_PGC6_AON_SECURE_SCRATCH_GROUP_42, 8192);
    m
}

#[cfg(feature = "test-gpu-sim")]
pub(super) fn sim_lines(mut lines: Vec<String>, what: &str) -> Vec<String> {
    lines = lines.into_iter().map(|l| format!("SIMULARE: {}", l)).collect();
    lines.insert(0, format!("SIMULARE: {} pe modelele gpu-sim (cyber-gpu {}), nu placa reala", what, CYBER_GPU_REV));
    lines.push(String::from("SIMULARE: nicio placa reala atinsa; rezultatul nu dovedeste nimic despre hardware"));
    finish(lines)
}

/// `gpu pregatire-i6 --sim`.
#[cfg(feature = "test-gpu-sim")]
pub fn prepare_i6_sim() -> Vec<String> {
    let mut lines = Vec::new();
    let live = live_open("gpu pregatire-i6 --sim").is_ok();
    let mut j = journal(live);
    let mut m = sim_board();
    let mut clock = gpu_sim::clock::SimClock::default();
    let _ = prepare("model", &mut m, &mut j, &mut clock, &mut lines);
    close_and_check("model", false, &mut lines);
    lines.push(gpu::writes_line(m.writes.len() + gpu::journal_writes(&j)));
    sim_lines(lines, "gpu pregatire-i6")
}

/// SIM stand-in for a FWSEC whose data has the interface table (positions as in Cyber-GPU's own test,
/// `hs_load::tests::fwsec_iface_*`): header at DMEM 0x300 (2 entries), DMEM mapper at 0x340, command buffer at 0x380
/// (0x40 bytes), signature at 0x100. Synthetic bytes, never NVIDIA firmware.
#[cfg(feature = "test-gpu-sim")]
pub(super) fn sim_fwsec() -> (nvidia_ga104::fwsec::FalconUcodeDescV3, Vec<u8>, Vec<u8>) {
    let desc = nvidia_ga104::fwsec::FalconUcodeDescV3 {
        stored_size: 0x1600,
        pkc_data_offset: 0x100,
        interface_offset: 0x300,
        imem_load_size: 0x1000,
        dmem_load_size: 0x600,
        engine_id_mask: 0x400,
        ucode_id: 5,
        signature_count: 1,
        signature_versions: 1,
        ..Default::default()
    };
    let pattern = |n: usize, seed: u8| -> Vec<u8> { (0..n).map(|i| (i as u8).wrapping_mul(31) ^ seed).collect() };
    let mut u = pattern(0x1600, 0x22);
    let put = |u: &mut Vec<u8>, o: usize, v: u32| u[o..o + 4].copy_from_slice(&v.to_le_bytes());
    let d = 0x1000;
    u[d + 0x300..d + 0x304].copy_from_slice(&[1, 4, 8, 2]);
    put(&mut u, d + 0x304, 1);
    put(&mut u, d + 0x308, 0);
    put(&mut u, d + 0x30c, 4);
    put(&mut u, d + 0x310, 0x340);
    put(&mut u, d + 0x340 + 8, 0x380);
    put(&mut u, d + 0x340 + 12, 0x40);
    (desc, u, pattern(384, 0x5a))
}

/// `gpu i6 --scrie --sim` (the shell asked for `DA` first): step 1 and the VBIOS copy on the read model, then steps
/// 2–5 with the SIM FWSEC through the REAL DMA area of the OS, a model of the configuration space (Bus Master off at
/// the start, as on the workstation) and the falcon model (`gpu_sim::fake_gsp`), which reads the image back from that
/// RAM and creates WPR2 where FWSEC's command says. `fault`: FWSEC halts with an error (Bus Master must still go back).
#[cfg(feature = "test-gpu-sim")]
pub fn i6_write_sim(fault: bool) -> Vec<String> {
    use gpu_sim::fake_gsp::{FakeGsp, SimFault, SimHsImage, SimUcode, GSP_BASE};
    let p = "model";
    let mut lines = Vec::new();
    if let Err(why) = live_open(if fault { "gpu i6 --scrie --sim --eroare" } else { "gpu i6 --scrie --sim" }) {
        lines.push(format!("{}: jurnalul pe disc nu se poate scrie ({}): STOP", p, why));
        return sim_lines(lines, "gpu i6 --scrie");
    }
    let mut j = journal(true);
    let mut clock = gpu_sim::clock::SimClock::default();
    let mut ro = sim_board();
    let Some((loc, c)) = prepare(p, &mut ro, &mut j, &mut clock, &mut lines) else {
        close_and_check(p, false, &mut lines);
        return sim_lines(lines, "gpu i6 --scrie");
    };
    // The VBIOS copy on the read model (the SIM ucode bytes are zeros, without the interface table FRTS needs).
    match nvidia_ga104::fwsec::read_ucode_and_signature(&mut ro, &mut j, &mut clock, nvidia_ga104::vbios::VBIOS_TIMEOUT_US, &loc, c.signature.index) {
        Ok((u, s)) => lines.push(format!("{}: din VBIOS-ul modelului: ucode {:#x} octeti, semnatura {} octeti (doar citire)", p, u.len(), s.len())),
        Err(e) => lines.push(format!("{}: copierea din VBIOS-ul modelului: {}", p, e)),
    }
    // Steps 2-5 with the SIM FWSEC (it has the DMEM mapper), for the FRTS region the check computed.
    let (desc, ucode, sig) = sim_fwsec();
    let built = hs_load::fwsec_frts_image(&desc, &ucode, &sig, c.frts.0).and_then(|img| Ok((HsUcode::from_fwsec_v3(&desc)?, img)));
    let (u, img) = match built {
        Ok(x) => x,
        Err(e) => {
            lines.push(format!("{}: pasul 2 (FWSEC SIM in RAM): {}", p, e));
            close_and_check(p, false, &mut lines);
            return sim_lines(lines, "gpu i6 --scrie");
        }
    };
    lines.push(format!("{}: pasul 2: FWSEC SIM cu comanda FRTS: {:#x} octeti ({} blocuri de 256 B)", p, img.len(), img.len() / 256));
    let image = match dma_put(&img) {
        Ok(i) => i,
        Err(why) => {
            lines.push(format!("{}: zona DMA: {}", p, why));
            close_and_check(p, false, &mut lines);
            return sim_lines(lines, "gpu i6 --scrie");
        }
    };
    lines.push(format!(
        "{}: zona DMA: {:#x} octeti la adresa fizica {:#x} ({}, recitita)",
        p, image.len, image.phys, if image.phys + image.len as u64 <= 1 << 32 { "sub 4 GiB" } else { "PESTE 4 GiB" }
    ));
    let mut g = FakeGsp::new();
    g.frts = (0, 0); // FWSEC must take the region from the command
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
    // The falcon model reads the OS's DMA area, not a copy of `img`.
    g.sysmem = Some((image.phys, dma_bytes(&image)));
    let mut cfg = gpu_sim::pci::SimConfig::workstation_rtx3070ti();
    cfg.write32(PCI_COMMAND, 0x0003); // SIM: I/O + memory on, Bus Master off
    let cfg_before = cfg.writes;
    let ok = run_writes(p, &mut cfg, &mut g, &mut clock, &mut j, &u, &image, c.frts, None, &mut lines);
    lines.push(writes_summary(p, &j));
    let outside = g.writes.iter().filter(|&&(o, _)| !(GSP_LO..=GSP_HI).contains(&u64::from(o))).count();
    let mut regs: Vec<u32> = Vec::new();
    for &(o, _) in &g.writes {
        if !regs.contains(&o) {
            regs.push(o);
        }
    }
    lines.push(format!(
        "{}: modelul: {} blocuri DMA copiate din RAM, {} refuzate; {} scrieri falcon in {} registre, {} in afara ferestrei GSP; configuratie: {} scrieri; COMMAND la final {:#06x}",
        p, g.dma_blocks, g.dma_faults, g.writes.len(), regs.len(), outside, cfg.writes - cfg_before, cfg.read32(PCI_COMMAND) as u16
    ));
    let checked = close_and_check(p, !fault, &mut lines);
    lines.push(format!("{}: rezultat I6: {}", p, if ok && checked { "TRECE" } else { "NU TRECE" }));
    sim_lines(lines, "gpu i6 --scrie")
}

/// P6-506, scenario `raport-lung`: the end of the 1.6 run — 5 010 rows as wide as its `pas-lung` rows. Witness: rows
/// written one at a time move the screen at least once each. Then the chain's `finish` and the program's blocks: a bounded
/// number of moves, every row still in what `finish` returns, the last row on the screen.
#[cfg(feature = "test-raport-lung")]
pub fn long_report_self_test() {
    use crate::gfx::{console, framebuffer::moves};
    const ROWS: usize = 5_010;
    let row = |k: usize| format!("gpu0: kronos --gpu: antrenare #513 pe placa (arena in VRAM): pas-lung {}: pierderea 1.872612 norma 0.123456", 10 * k);
    let m0 = moves();
    for k in 0..200 {
        crate::println!("{}", row(k));
    }
    let one_by_one = moves() - m0;
    assert!(one_by_one >= 190, "test: raport-lung: martorul nu muta ecranul ({} ori): proba n-ar vedea problema", one_by_one);
    let lines: Vec<String> = (0..ROWS).map(row).collect();
    let m1 = moves();
    let back = finish(lines.clone());
    let by_finish = moves() - m1;
    assert!(back == lines, "test: raport-lung: finish a pierdut randuri");
    let m2 = moves();
    let mut block = String::new();
    for l in &back {
        block.push_str(l);
        block.push('\n');
        if block.len() >= 32 * 1024 {
            crate::print!("{}", block);
            block.clear();
        }
    }
    crate::print!("{}", block);
    let by_blocks = moves() - m2;
    let shown = console::screen_text().unwrap_or_default();
    // The last row may wrap on the screen: its step number is what must be there.
    assert!(shown.contains(&format!("pas-lung {}", 10 * (ROWS - 1))) && !shown.contains("pas-lung 10:"), "test: raport-lung: ultimul rand nu e pe ecran");
    crate::info!(
        "test: raport-lung: {} randuri; rand cu rand: {} mutari la 200 de randuri; finish: {} mutari, in blocuri: {} mutari",
        ROWS, one_by_one, by_finish, by_blocks
    );
    assert!(by_finish <= 2 * FINISH_SHOWN as u64 + 20 && by_blocks <= 40, "test: raport-lung: prea multe mutari ale ecranului");
    crate::info!("test: raport-lung: ecranul nu mai tine raportul in loc");
}

/// P6-506, scenario `raport-lung` (4 processors): the second sign of the 1.6 run — the list's agent, whose programs log a
/// few lines at every round, went silent as the long writing began. Is the console ever kept from the other threads? Not
/// here (2 rows of waiting in QEMU, also without any change), so this does not explain the silence; kept as a guard. One thread writes rows one after the other on
/// a screen as slow as the workstation's (40 ms per move); another one logs 10 lines. Each must get its turn at the
/// console after at most a few of the writer's rows.
#[cfg(feature = "test-raport-lung")]
pub fn console_turns_self_test() {
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    static STOP: AtomicBool = AtomicBool::new(false);
    static ROWS: AtomicU64 = AtomicU64::new(0);
    static OUT: AtomicBool = AtomicBool::new(false);
    fn writer() {
        while !STOP.load(Ordering::Relaxed) {
            crate::println!("raport-lung: randul {} al scriitorului", ROWS.fetch_add(1, Ordering::Relaxed));
        }
        OUT.store(true, Ordering::Release);
    }
    let now = || crate::time::uptime_ms().unwrap_or(0);
    let slow = &crate::gfx::framebuffer::SLOW_MOVE_US;
    slow.store(40_000, Ordering::Relaxed);
    crate::sched::spawn(writer);
    while ROWS.load(Ordering::Relaxed) < 5 {
        crate::sched::sleep_ms(10);
    }
    let (mut worst_ms, mut worst_rows, mut rounds) = (0, 0, 0);
    // R41-1: on a loaded host QEMU's processors are switched out at random, so one round of 10 can see a long wait that
    // is the host's, not the console's (lab, 23 dec: alone 3 / 3 pass). A console that starves the other threads fails
    // every round.
    while rounds < 3 {
        rounds += 1;
        (worst_ms, worst_rows) = (0, 0);
        for _ in 0..10 {
            let (t, r) = (now(), ROWS.load(Ordering::Relaxed));
            crate::println!("raport-lung: un rand al altui fir");
            worst_ms = worst_ms.max(now() - t);
            worst_rows = worst_rows.max(ROWS.load(Ordering::Relaxed) - r);
            crate::sched::sleep_ms(30);
        }
        if worst_rows <= 8 {
            break;
        }
    }
    STOP.store(true, Ordering::Relaxed);
    while !OUT.load(Ordering::Acquire) {
        crate::sched::sleep_ms(10);
    }
    slow.store(0, Ordering::Relaxed);
    crate::info!("test: raport-lung: un rand al altui fir a asteptat cel mult {} ms = {} randuri ale scriitorului (runda {} din 3)", worst_ms, worst_rows, rounds);
    assert!(worst_rows <= 8, "test: raport-lung: consola nu ajunge la celelalte fire ({} randuri de asteptat)", worst_rows);
    crate::info!("test: raport-lung: consola ajunge la toate firele");
}
