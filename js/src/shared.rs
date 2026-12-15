//! The memory of a SharedArrayBuffer (ECMA-262 25.2, 29): bytes that several engines (agents) may hold at once,
//! and the list of agents waiting on them (Atomics.wait / waitAsync / notify). Safe code only: every byte is an
//! atomic, and a small spin lock is the standard's critical section of the waiter lists.

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};

/// How many agents may wait on one buffer at the same time.
const MAX_WAITERS: usize = 256;

#[derive(Default)]
struct Waiter {
    /// Arrival order; 0 = free place.
    seq: AtomicU64,
    byte: AtomicUsize,
    woken: AtomicBool,
}

struct Mem {
    /// As long as the buffer may ever get.
    bytes: Vec<AtomicU8>,
    len: AtomicUsize,
    growable: bool,
    lock: AtomicBool,
    next_seq: AtomicU64,
    waiters: Vec<Waiter>,
}

/// A handle to shared memory: clones see the same bytes, also from other threads.
#[derive(Clone)]
pub struct SharedBlock(Arc<Mem>);

impl core::fmt::Debug for SharedBlock {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "SharedBlock({} bytes)", self.len())
    }
}

impl PartialEq for SharedBlock {
    fn eq(&self, o: &SharedBlock) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

impl SharedBlock {
    /// `len` zero bytes; `max` = growable up to there.
    pub fn new(len: usize, max: Option<usize>) -> SharedBlock {
        let room = max.unwrap_or(len).max(len);
        SharedBlock(Arc::new(Mem {
            bytes: (0..room).map(|_| AtomicU8::new(0)).collect(),
            len: AtomicUsize::new(len),
            growable: max.is_some(),
            lock: AtomicBool::new(false),
            next_seq: AtomicU64::new(1),
            waiters: (0..MAX_WAITERS).map(|_| Waiter::default()).collect(),
        }))
    }

    pub fn len(&self) -> usize {
        self.0.len.load(Ordering::SeqCst)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The maximum length of a growable block.
    pub fn max(&self) -> Option<usize> {
        self.0.growable.then_some(self.0.bytes.len())
    }

    /// Makes the block longer; false if `n` is shorter than now or over the maximum.
    pub fn grow(&self, n: usize) -> bool {
        n <= self.0.bytes.len() && self.0.len.try_update(Ordering::SeqCst, Ordering::SeqCst, |cur| (n >= cur).then_some(n)).is_ok()
    }

    /// Copies bytes out; false if out of range.
    pub fn read(&self, at: usize, out: &mut [u8]) -> bool {
        match self.0.bytes.get(at..at.saturating_add(out.len())) {
            Some(src) if at + out.len() <= self.len() => {
                for (d, s) in out.iter_mut().zip(src) {
                    *d = s.load(Ordering::Relaxed);
                }
                true
            }
            _ => false,
        }
    }

    /// Copies bytes in; false if out of range.
    pub fn write(&self, at: usize, data: &[u8]) -> bool {
        match self.0.bytes.get(at..at.saturating_add(data.len())) {
            Some(dst) if at + data.len() <= self.len() => {
                for (d, s) in dst.iter().zip(data) {
                    d.store(*s, Ordering::Relaxed);
                }
                true
            }
            _ => false,
        }
    }

    /// Runs `f` inside the critical section; `f` must not enter it again.
    pub fn locked<T>(&self, f: impl FnOnce() -> T) -> T {
        while self.0.lock.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            core::hint::spin_loop();
        }
        let r = f();
        self.0.lock.store(false, Ordering::Release);
        r
    }

    /// Adds a waiter on `byte` at the end of its list (inside the critical section); None = no place left.
    pub(crate) fn add_waiter(&self, byte: usize) -> Option<usize> {
        let i = self.0.waiters.iter().position(|w| w.seq.load(Ordering::Relaxed) == 0)?;
        let w = &self.0.waiters[i];
        w.byte.store(byte, Ordering::Relaxed);
        w.woken.store(false, Ordering::Relaxed);
        w.seq.store(self.0.next_seq.fetch_add(1, Ordering::Relaxed), Ordering::Relaxed);
        Some(i)
    }

    /// Was waiter `i` notified? Then (or when `give_up`) its place is freed.
    pub(crate) fn take_waiter(&self, i: usize, give_up: bool) -> bool {
        self.locked(|| {
            let Some(w) = self.0.waiters.get(i) else { return false };
            let woken = w.woken.load(Ordering::Relaxed);
            if woken || give_up {
                w.seq.store(0, Ordering::Relaxed);
            }
            woken
        })
    }

    /// Wakes up to `count` waiters on `byte`, first come first served; returns how many.
    pub(crate) fn notify(&self, byte: usize, count: f64) -> usize {
        self.locked(|| {
            let mut found: Vec<(u64, &Waiter)> = self
                .0
                .waiters
                .iter()
                .map(|w| (w.seq.load(Ordering::Relaxed), w))
                .filter(|(seq, w)| *seq != 0 && w.byte.load(Ordering::Relaxed) == byte && !w.woken.load(Ordering::Relaxed))
                .collect();
            found.sort_by_key(|(seq, _)| *seq);
            let n = if count < found.len() as f64 { count as usize } else { found.len() };
            for (_, w) in &found[..n] {
                w.woken.store(true, Ordering::Relaxed);
            }
            n
        })
    }
}
