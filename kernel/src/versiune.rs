//! P6-TUF-07: "restart needed". The version the OS started with is the first line of `<stick>/VERSIUNE` read at boot;
//! after `actualizeaza` the stick holds a new one while the old kernel still runs. `restart_needed` compares the two;
//! the desktop shows a notice and "Despre sistem" says it (through `sysinfo` 5 and 4).

use alloc::string::String;

static AT_BOOT: crate::sched::Mutex<Option<String>> = crate::sched::Mutex::new(None);

/// The first line of `<at>/VERSIUNE`, if there is one.
fn read(at: &str) -> Option<String> {
    let v = crate::fs::read_all(&alloc::format!("{}/VERSIUNE", at)).ok()?;
    let line = String::from_utf8_lossy(&v).lines().next()?.trim().into();
    Some(line).filter(|l: &String| !l.is_empty())
}

/// Called once after the stick is mounted (with no stick: nothing is recorded and no restart is ever asked).
pub fn record_at_boot(at: &str) {
    // P6-553: started from boot/vechi/, the version is the one written there.
    let kept = crate::boot::from_kept_copy().then(|| read(&alloc::format!("{}/boot/vechi", at))).flatten();
    let v = kept.or_else(|| read(at));
    if let Some(v) = &v {
        crate::info!("versiune: pornit cu {}", v);
    }
    *AT_BOOT.lock() = v;
}

/// The version the OS started with.
pub fn running() -> Option<String> {
    AT_BOOT.lock().clone()
}

/// (running, on the stick now) when they differ: a new version waits for a restart.
pub fn restart_needed() -> Option<(String, String)> {
    let running = running()?;
    let now = read("/usb")?;
    (now != running).then_some((running, now))
}
