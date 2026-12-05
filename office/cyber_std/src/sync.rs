//! `Mutex` (a ticket lock: threads get it in the order they asked, yielding the processor while they wait) plus `Arc`
//! and the atomics from `alloc` / `core`. Fair order matters: a thread that takes the lock again right after
//! releasing it must not starve the others (K.G.B.'s concurrency test has a reader that loops on the lock).
pub use alloc::sync::{Arc, Weak};
pub use core::sync::atomic;
use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU32, Ordering};

pub struct Mutex<T: ?Sized> {
    /// The next ticket handed out, and the ticket whose turn it is.
    next: AtomicU32,
    serving: AtomicU32,
    value: UnsafeCell<T>,
}

// SAFETY: the value is reached only through a guard, and only one guard exists at a time (the ticket whose turn it is).
unsafe impl<T: ?Sized + Send> Send for Mutex<T> {}
// SAFETY: as above.
unsafe impl<T: ?Sized + Send> Sync for Mutex<T> {}

/// A lock is never "poisoned" here: a panic ends the whole program (`panic = abort`).
pub type LockResult<T> = Result<T, PoisonError<T>>;

pub struct PoisonError<T>(T);
impl<T> core::fmt::Debug for PoisonError<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("PoisonError")
    }
}
impl<T> PoisonError<T> {
    pub fn into_inner(self) -> T {
        self.0
    }
}
impl<T> core::fmt::Display for PoisonError<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("poisoned lock")
    }
}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Mutex<T> {
        Mutex { next: AtomicU32::new(0), serving: AtomicU32::new(0), value: UnsafeCell::new(value) }
    }
    pub fn into_inner(self) -> LockResult<T> {
        Ok(self.value.into_inner())
    }
}

impl<T: ?Sized> Mutex<T> {
    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        let ticket = self.next.fetch_add(1, Ordering::Relaxed);
        while self.serving.load(Ordering::Acquire) != ticket {
            cyber_user::yield_now();
        }
        Ok(MutexGuard { m: self })
    }
    pub fn try_lock(&self) -> Option<MutexGuard<'_, T>> {
        let now = self.serving.load(Ordering::Relaxed);
        self.next
            .compare_exchange(now, now.wrapping_add(1), Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| MutexGuard { m: self })
    }
    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        Ok(self.value.get_mut())
    }
}

impl<T: Default> Default for Mutex<T> {
    fn default() -> Self {
        Mutex::new(T::default())
    }
}

pub struct MutexGuard<'a, T: ?Sized> {
    m: &'a Mutex<T>,
}
impl<T: ?Sized> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: this guard is the only one (see `Mutex`).
        unsafe { &*self.m.value.get() }
    }
}
impl<T: ?Sized> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: this guard is the only one (see `Mutex`).
        unsafe { &mut *self.m.value.get() }
    }
}
impl<T: ?Sized> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        self.m.serving.fetch_add(1, Ordering::Release);
    }
}

/// A cell written at most once (`std::sync::OnceLock`): 0 empty, 1 being written, 2 ready.
pub struct OnceLock<T> {
    state: core::sync::atomic::AtomicU8,
    value: UnsafeCell<core::mem::MaybeUninit<T>>,
}
// SAFETY: the value is only read after state 2 (Acquire), and written by the one caller that moved 0 -> 1.
unsafe impl<T: Send + Sync> Sync for OnceLock<T> {}
unsafe impl<T: Send> Send for OnceLock<T> {}

impl<T> OnceLock<T> {
    pub const fn new() -> OnceLock<T> {
        OnceLock { state: core::sync::atomic::AtomicU8::new(0), value: UnsafeCell::new(core::mem::MaybeUninit::uninit()) }
    }
    pub fn get(&self) -> Option<&T> {
        if self.state.load(Ordering::Acquire) == 2 {
            // SAFETY: state 2 means the value was fully written and is never written again while shared.
            Some(unsafe { (*self.value.get()).assume_init_ref() })
        } else {
            None
        }
    }
    pub fn get_mut(&mut self) -> Option<&mut T> {
        if *self.state.get_mut() == 2 {
            // SAFETY: state 2 means initialised; `&mut self` gives exclusive access.
            Some(unsafe { self.value.get_mut().assume_init_mut() })
        } else {
            None
        }
    }
    pub fn set(&self, value: T) -> Result<(), T> {
        let mut value = Some(value);
        self.get_or_init(|| value.take().unwrap());
        match value {
            None => Ok(()),
            Some(v) => Err(v),
        }
    }
    pub fn get_or_init<F: FnOnce() -> T>(&self, f: F) -> &T {
        loop {
            match self.state.compare_exchange(0, 1, Ordering::Acquire, Ordering::Acquire) {
                Ok(_) => {
                    let v = f();
                    // SAFETY: we own state 1, nobody else reads or writes the value until we publish 2.
                    unsafe { (*self.value.get()).write(v) };
                    self.state.store(2, Ordering::Release);
                    break;
                }
                Err(2) => break,
                Err(_) => crate::thread::yield_now(),
            }
        }
        self.get().unwrap()
    }
    pub fn take(&mut self) -> Option<T> {
        if *self.state.get_mut() == 2 {
            *self.state.get_mut() = 0;
            // SAFETY: it was initialised and the state now says empty, so it is read out exactly once.
            Some(unsafe { self.value.get_mut().assume_init_read() })
        } else {
            None
        }
    }
    pub fn into_inner(mut self) -> Option<T> {
        self.take()
    }
}
impl<T> Default for OnceLock<T> {
    fn default() -> OnceLock<T> {
        OnceLock::new()
    }
}
impl<T: Clone> Clone for OnceLock<T> {
    fn clone(&self) -> OnceLock<T> {
        let c = OnceLock::new();
        if let Some(v) = self.get() {
            let _ = c.set(v.clone());
        }
        c
    }
}
impl<T: core::fmt::Debug> core::fmt::Debug for OnceLock<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("OnceLock").field(&self.get()).finish()
    }
}
impl<T: PartialEq> PartialEq for OnceLock<T> {
    fn eq(&self, other: &OnceLock<T>) -> bool {
        self.get() == other.get()
    }
}
impl<T: Eq> Eq for OnceLock<T> {}
impl<T> From<T> for OnceLock<T> {
    fn from(v: T) -> OnceLock<T> {
        let c = OnceLock::new();
        let _ = c.set(v);
        c
    }
}
impl<T> Drop for OnceLock<T> {
    fn drop(&mut self) {
        if *self.state.get_mut() == 2 {
            // SAFETY: initialised and dropped exactly once.
            unsafe { self.value.get_mut().assume_init_drop() };
        }
    }
}
