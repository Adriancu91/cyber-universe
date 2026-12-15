//! P6-462 (PLAN-OS 2.7 b): the system's copy memory ("clipboard"): one UTF-8 text, at most `MAX` bytes, kept in RAM
//! only (never on a disk, gone at a restart). Apps put text in with Ctrl+C and take it with Ctrl+V (`SYS_CLIP`); the
//! remote control reads it (`copiaza`) and fills it (`lipeste`) only with control on. Our own code.

use crate::sched::Mutex;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

/// The largest text kept (64 KiB).
pub const MAX: usize = 64 << 10;

static TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// How many times the text was set since boot (an app can tell a new copy from an old one).
static SETS: AtomicU64 = AtomicU64::new(0);

/// Puts `text` in the copy memory (replacing what was there). Refused: not UTF-8, longer than `MAX`.
pub fn set(text: &[u8]) -> Result<(), &'static str> {
    if text.len() > MAX {
        return Err("textul e mai lung de 64 KiB");
    }
    if core::str::from_utf8(text).is_err() {
        return Err("textul nu e UTF-8");
    }
    let mut t = TEXT.lock();
    t.clear();
    t.extend_from_slice(text);
    SETS.fetch_add(1, Ordering::AcqRel);
    Ok(())
}

/// A copy of the text in the copy memory (empty = nothing copied).
pub fn get() -> Vec<u8> {
    TEXT.lock().clone()
}

/// How many times the text was set since boot.
pub fn sets() -> u64 {
    SETS.load(Ordering::Acquire)
}

/// Boot-time self test (every test build).
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    let before = get();
    let n = sets();
    set("Buna ziua, ăîșț".as_bytes()).expect("test: memoria de copiere: scriere");
    assert!(get() == "Buna ziua, ăîșț".as_bytes() && sets() == n + 1, "test: memoria de copiere: citire");
    assert!(set(&[0xff, 0xfe]).is_err() && get() == "Buna ziua, ăîșț".as_bytes(), "test: memoria de copiere: non-UTF-8 primit");
    assert!(set(&alloc::vec![b'a'; MAX + 1]).is_err() && set(&alloc::vec![b'a'; MAX]).is_ok(), "test: memoria de copiere: limita");
    set(&before).expect("test: memoria de copiere: la loc");
    crate::info!("test: memoria de copiere (P6-462): scriere, citire, refuz non-UTF-8 si peste 64 KiB OK");
}
