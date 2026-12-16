//! Waiting without using the CPU: wait queues and `sleep_ms`.

use super::{Blocked, block_current, block_if, cancel_wait, irq_restore, irq_save, killed, prepare_wait, wake};
use crate::arch::x86_64::apic;

/// A place where threads wait for something (a key press, a free lock...). Threads are identified with
/// the queue by its address, so a `WaitQueue` must not move while threads wait on it (use it in a
/// `static` or inside a structure that stays in place).
pub struct WaitQueue {
    _not_zero_sized: u8, // gives every queue its own address
}

impl WaitQueue {
    pub const fn new() -> Self {
        Self { _not_zero_sized: 0 }
    }

    fn key(&self) -> usize {
        self as *const Self as usize
    }

    /// Blocks the current thread until `ready()` returns true. `ready` is checked after `prepare_wait`, with
    /// interrupts disabled, so a wake-up between the check and the sleep (from an interrupt handler or from another
    /// processor) cannot be lost.
    pub fn wait_until(&self, mut ready: impl FnMut() -> bool) {
        loop {
            let flags = irq_save();
            prepare_wait(self.key());
            if ready() {
                cancel_wait();
                irq_restore(flags);
                return;
            }
            block_current(self.key(), 0);
            irq_restore(flags);
        }
    }

    /// Like `wait_until`, but gives up at timer tick `deadline` (0 = never), or when the thread is asked
    /// to stop (`kill`). Returns whether `ready` became true.
    pub fn wait_until_or(&self, deadline: u64, mut ready: impl FnMut() -> bool) -> bool {
        loop {
            let flags = irq_save();
            prepare_wait(self.key());
            if ready() {
                cancel_wait();
                irq_restore(flags);
                return true;
            }
            if (deadline != 0 && apic::ticks() >= deadline) || killed() {
                cancel_wait();
                irq_restore(flags);
                return false;
            }
            block_current(self.key(), deadline);
            irq_restore(flags);
        }
    }

    /// Wakes the thread that has waited longest. Returns whether there was one.
    pub fn wake_one(&self) -> bool {
        wake(self.key(), 1) > 0
    }

    /// Wakes every waiting thread. Returns how many.
    pub fn wake_all(&self) -> usize {
        wake(self.key(), usize::MAX)
    }
}

#[allow(dead_code)] // used by the self-tests now, by drivers and the shell later
/// Puts the current thread to sleep for at least `ms` milliseconds (rounded up to whole timer ticks).
pub fn sleep_ms(ms: u64) {
    let ticks = (ms * apic::HZ).div_ceil(1000).max(1);
    let wake_at = apic::ticks() + ticks;
    while apic::ticks() < wake_at && !killed() {
        let flags = irq_save();
        prepare_wait(0);
        block_current(0, wake_at);
        irq_restore(flags);
    }
}

/// P6-494: how a `futex_wait` ended.
pub enum FutexWait {
    Woken,
    /// The word did not hold the expected value: no wait.
    Changed,
    /// The time passed, or the thread was asked to stop.
    TimedOut,
}

/// P6-494 (`SYS_FUTEX`): sleeps while the `u32` at physical address `word` holds `expected`, until `futex_wake` on the
/// same word or for at least `ms` milliseconds (`u64::MAX` = no limit, 0 = only looks). The wait key is the physical
/// address: the same word for every thread of the program, never another program's, and never a kernel `WaitQueue`
/// (those are in the upper half). `word` must be 4-byte aligned RAM that stays mapped in the program meanwhile.
pub fn futex_wait(word: u64, expected: u32, ms: u64) -> FutexWait {
    let deadline = if ms == u64::MAX {
        0
    } else {
        // One tick more than the rounded-up time: the current tick is already partly gone.
        let ticks = if ms == 0 { 0 } else { (ms.saturating_mul(apic::HZ).div_ceil(1000)).saturating_add(1) };
        apic::ticks().saturating_add(ticks).max(1)
    };
    let value = crate::mem::map::phys_to_virt(word) as *const core::sync::atomic::AtomicU32;
    // SAFETY: aligned RAM reached through the kernel's own map (the caller checked it), so the read cannot fault; the
    // program's threads change it only as an atomic.
    let same = || unsafe { (*value).load(core::sync::atomic::Ordering::SeqCst) } == expected;
    match block_if(word as usize, deadline, same) {
        Blocked::No => FutexWait::Changed,
        Blocked::Notified => FutexWait::Woken,
        Blocked::Other => FutexWait::TimedOut,
    }
}

/// P6-494: wakes at most `max` threads sleeping in `futex_wait` on the word at physical address `word`, the longest
/// waiting first. Returns how many.
pub fn futex_wake(word: u64, max: usize) -> usize {
    if max == 0 { 0 } else { wake(word as usize, max) }
}
