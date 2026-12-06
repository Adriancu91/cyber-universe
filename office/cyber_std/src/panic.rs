//! A panic ends the whole program in Cyber Universe OS (`panic = abort`; the kernel writes the crash report), so
//! `catch_unwind` just runs the closure: there is never an unwinding panic to catch.
pub use core::panic::{Location, PanicInfo};
pub use core::panic::{AssertUnwindSafe, RefUnwindSafe, UnwindSafe};

pub fn catch_unwind<F: FnOnce() -> R + UnwindSafe, R>(f: F) -> Result<R, alloc::boxed::Box<dyn core::any::Any + Send + 'static>> {
    Ok(f())
}
