//! `std::thread` over the OS threads (K6-04): `spawn` runs a closure on a new thread with its own 1 MiB stack from
//! `mem_map`; `join` waits for it and gives back what the closure returned. A panic on any thread ends the whole
//! program (`panic = abort`), so `join` never returns `Err`.
use crate::sync::{Arc, Mutex};
use crate::time::Duration;
use alloc::boxed::Box;

const STACK: usize = 1024 * 1024;

type Main = Box<dyn FnOnce() + Send>;

extern "C" fn start(arg: u64) -> i64 {
    // SAFETY: `arg` is the `Box<Main>` that `spawn` leaked for this thread; it is taken back exactly once, here.
    let main = unsafe { Box::from_raw(arg as *mut Main) };
    main();
    0
}

pub struct JoinHandle<T> {
    id: i64,
    stack: *mut u8,
    result: Arc<Mutex<Option<T>>>,
}

// SAFETY: the raw stack pointer is only handed back to the kernel (`mem_unmap`) by the joining thread.
unsafe impl<T: Send> Send for JoinHandle<T> {}

pub type Result<T> = core::result::Result<T, Box<dyn core::any::Any + Send + 'static>>;

impl<T> JoinHandle<T> {
    pub fn join(self) -> Result<T> {
        cyber_user::thread::join(self.id);
        // Refused (and simply left until the program ends) while other threads still run.
        cyber_user::mem_unmap(self.stack, STACK);
        let r = self.result.lock().unwrap().take();
        Ok(r.expect("thread ended without a result"))
    }
    pub fn is_finished(&self) -> bool {
        self.result.lock().unwrap().is_some()
    }
}

pub fn spawn<F, T>(f: F) -> JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let result = Arc::new(Mutex::new(None));
    let slot = result.clone();
    let main: Main = Box::new(move || {
        let r = f();
        *slot.lock().unwrap() = Some(r);
    });
    let arg = Box::into_raw(Box::new(main)) as u64;
    let stack = cyber_user::mem_map(STACK).expect("thread: no memory for the stack");
    // SAFETY: a fresh region of STACK bytes owned by this program, freed only after `join`.
    let id = cyber_user::thread::spawn(start, arg, unsafe { core::slice::from_raw_parts_mut(stack, STACK) });
    if id < 0 {
        // SAFETY: the thread did not start, so the box is still ours.
        drop(unsafe { Box::from_raw(arg as *mut Main) });
        panic!("thread: spawn failed ({})", cyber_user::error_text(id));
    }
    JoinHandle { id, stack, result }
}

pub fn sleep(d: Duration) {
    cyber_user::sleep_ms(d.as_millis() as u64);
}

pub fn yield_now() {
    cyber_user::yield_now();
}

/// How many threads can run at once (the processors the kernel uses).
pub fn available_parallelism() -> crate::io::Result<core::num::NonZeroUsize> {
    Ok(core::num::NonZeroUsize::new((cyber_user::cpus() as usize).max(1)).unwrap())
}
