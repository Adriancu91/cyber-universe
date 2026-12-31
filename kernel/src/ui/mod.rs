//! User interface. `server` is the window server; this file holds the one shared instance used by
//! programs (window system calls, `syscall/ui.rs`) and the thread that feeds it mouse and keyboard input.
//! The server starts with the first program window and gives the screen back to the text console when
//! the last one closes.

pub mod clip;
pub mod server;

use crate::gfx::canvas::Rect;
use crate::sched::{self, Mutex, WaitQueue};
use core::sync::atomic::{AtomicBool, Ordering};
use server::{Event, Server, WindowId};

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
/// Programs waiting for an event (woken after input was handled or a window closed).
static EVENTS: WaitQueue = WaitQueue::new();
/// The input thread waits here while there is no server.
static START: WaitQueue = WaitQueue::new();
static THREAD: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Why a window call failed.
#[derive(Debug, PartialEq, Eq)]
pub enum UiError {
    NoScreen,
    BadSize,
    /// No such window, or it belongs to another program.
    NoWindow,
}

const MAX_SIDE: usize = 4096;

/// Opens a window of `w` x `h` (contents) for the program on thread `owner`, centred, each new one a
/// little lower and to the right of the previous.
pub fn create_window(owner: u64, title: &str, w: usize, h: usize) -> Result<WindowId, UiError> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(UiError::BadSize);
    }
    let mut guard = SERVER.lock();
    let s = started(&mut guard)?;
    let (sw, sh) = s.size();
    let (x, y) = place(sw, sh, w, h, s.windows().count());
    let id = s.create_for(owner, title, x, y, w, h);
    s.present();
    Ok(id)
}

/// P6-688 (C-215 (A) item 5): like `create_window`, for a program that redraws on `Event::Resize`: the window gets a
/// maximize button and a corner to drag; its contents never get smaller than 2/3 of `w` x `h`.
pub fn create_resizable_window(owner: u64, title: &str, w: usize, h: usize) -> Result<WindowId, UiError> {
    let id = create_window(owner, title, w, h)?;
    if let Some(s) = SERVER.lock().as_mut() {
        s.make_resizable(id, ((w * 2 / 3).max(1), (h * 2 / 3).max(1)));
        s.present();
    }
    Ok(id)
}

/// Where a new window of `w` x `h` (contents) goes on a `sw` x `sh` screen when `open` windows are already there: centred,
/// 30 px lower and to the right for each open one (up to 7), but never past the right or bottom edge while the whole
/// window fits on the screen (RO65-3, P6-679: Kronos's 960 px window lost "Trimite" on a 1024 px screen with three open).
/// A window bigger than the screen starts at its left / top edge.
pub fn place(sw: usize, sh: usize, w: usize, h: usize, open: usize) -> (usize, usize) {
    let shift = 30 * (open % 8);
    let room_x = sw.saturating_sub(w + 2 * server::BORDER);
    let room_y = sh.saturating_sub(h + server::TITLE_H + server::BORDER);
    ((room_x / 2 + shift).min(room_x), (room_y / 2 + shift).min(room_y))
}

/// P6-451: opens a window above every other one that never takes the focus (keys and clicks keep going to the window in
/// front), without a close button, in the upper part of the screen, centred: the kernel's notices (the remote control's
/// one-time password). Left out of screenshots.
pub fn create_overlay(owner: u64, title: &str, w: usize, h: usize) -> Result<WindowId, UiError> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(UiError::BadSize);
    }
    let mut guard = SERVER.lock();
    let s = started(&mut guard)?;
    let (sw, sh) = s.size();
    let x = sw.saturating_sub(w + 2 * server::BORDER) / 2;
    let y = (sh / 6).min(sh.saturating_sub(h + server::TITLE_H + server::BORDER));
    let id = s.create_overlay(owner, title, x, y, w, h);
    s.present();
    Ok(id)
}

/// Starts the server if it is not running yet.
fn started(guard: &mut Option<Server>) -> Result<&mut Server, UiError> {
    if guard.is_none() {
        *guard = Some(Server::new().ok_or(UiError::NoScreen)?);
        RUNNING.store(true, Ordering::Release);
        if !THREAD.swap(true, Ordering::AcqRel) {
            sched::spawn_system(input_thread);
        }
        START.wake_all();
    }
    Ok(guard.as_mut().unwrap())
}

/// P6-TUF-57: opens a window over the whole screen (no frame) for the program on thread `owner`.
pub fn create_full(owner: u64, title: &str) -> Result<WindowId, UiError> {
    let mut guard = SERVER.lock();
    let s = started(&mut guard)?;
    let id = s.create_full(owner, title);
    s.present();
    Ok(id)
}

/// Opens the desktop window (the whole screen, below all others) for the program on thread `owner`.
pub fn create_desktop(owner: u64) -> Result<WindowId, UiError> {
    let mut guard = SERVER.lock();
    let s = started(&mut guard)?;
    let id = s.create_background(owner).ok_or(UiError::BadSize)?; // there is a desktop already
    s.present();
    Ok(id)
}

/// P6-TUF-48 (coada #46): the light or dark theme of the frames and the desktop, from now on (redrawn at once).
pub fn set_theme(light: bool) {
    server::set_light(light);
    if let Some(s) = SERVER.lock().as_mut() {
        s.repaint();
    }
}

/// Size of the screen in pixels (`None` without a screen).
pub fn screen_size() -> Option<(usize, usize)> {
    crate::gfx::console::with_console(|slot| slot.as_mut().map(|c| (c.framebuffer().width, c.framebuffer().height)))
}

/// Copies a picture of `r.w` x `r.h` pixels into the window at (`r.x`, `r.y`) and shows it. Row `i` of
/// the picture starts at `pixels[i * stride]` (stride 0 = the same row repeated: a plain color).
pub fn present(owner: u64, id: WindowId, pixels: &[u32], stride: usize, r: Rect) -> Result<(), UiError> {
    let mut guard = SERVER.lock();
    let s = guard.as_mut().ok_or(UiError::NoWindow)?;
    let win = s.window_mut(id).filter(|w| w.owner == owner).ok_or(UiError::NoWindow)?;
    let (w, h) = (win.client.width, win.client.height);
    // P6-688: a resizable window can get smaller between the program's last look and this picture: what falls outside
    // is left out (the program draws again at the new size after its `Event::Resize`).
    let r = if win.sizing.is_some() { Rect::new(r.x.min(w), r.y.min(h), r.w.min(w.saturating_sub(r.x)), r.h.min(h.saturating_sub(r.y))) } else { r };
    if r.x + r.w > w || r.y + r.h > h || (r.h > 0 && pixels.len() < (r.h - 1) * stride + r.w) {
        return Err(UiError::BadSize);
    }
    for row in 0..r.h {
        win.client.copy(r.x, r.y + row, r.w, 1, &pixels[row * stride..row * stride + r.w]);
    }
    s.present();
    Ok(())
}

/// A picture of the screen (or of its topmost window, `window`) without the cursor and without the windows of the program
/// on thread `owner` (P6-TUF-18). `Err(NoWindow)` when there is no screen server or no window to take.
pub fn capture(owner: u64, window: bool) -> Result<(usize, usize, alloc::vec::Vec<u32>), UiError> {
    let guard = SERVER.lock();
    let s = guard.as_ref().ok_or(UiError::NoWindow)?;
    s.capture(|w| w.owner == owner, window).ok_or(UiError::NoWindow)
}

/// Waits for the next event of a window, at most `timeout_ms` (0 = no limit). `Ok(None)` when the time
/// ran out, `Err(NoWindow)` once the window is closed.
pub fn wait_event(owner: u64, id: WindowId, timeout_ms: u64) -> Result<Option<Event>, UiError> {
    use crate::arch::x86_64::apic;
    let deadline = if timeout_ms == 0 { 0 } else { apic::ticks() + (timeout_ms * apic::HZ).div_ceil(1000).max(1) };
    let mut result = None;
    loop {
        let mut busy = false;
        EVENTS.wait_until_or(deadline, || {
            // Checked with interrupts off: take the lock only if it is free, never sleep here.
            busy = false;
            let Some(mut guard) = SERVER.try_lock() else {
                busy = true;
                return true;
            };
            result = match guard.as_mut() {
                Some(s) if s.window(id).is_some_and(|w| w.owner == owner) => s.next_event(id).map(Ok),
                _ => Some(Err(UiError::NoWindow)),
            };
            result.is_some()
        });
        if !busy {
            return result.transpose();
        }
        // The lock was taken, perhaps after the event came and its wake was spent on this look; most holders (a program that
        // draws, the remote screen, the input thread with nothing new) wake nobody after them. So: wait for it, look again.
        drop(SERVER.lock());
    }
}

/// Closes a window of the program on thread `owner`.
pub fn close_window(owner: u64, id: WindowId) -> Result<(), UiError> {
    let mut guard = SERVER.lock();
    let s = guard.as_mut().ok_or(UiError::NoWindow)?;
    if !s.window(id).is_some_and(|w| w.owner == owner) {
        return Err(UiError::NoWindow);
    }
    s.close(id);
    s.present();
    drop(guard);
    EVENTS.wake_all();
    Ok(())
}

/// P6-696 (C-215 (B)): the open windows for the desktop's bar, as `id<TAB>1|0<TAB>title` lines (1 = has the focus), in
/// the order they were opened; empty without a window server.
pub fn task_list() -> alloc::string::String {
    let mut out = alloc::string::String::new();
    if let Some(s) = SERVER.lock().as_ref() {
        for (id, title, focus) in s.task_list() {
            // A title is one line (a tab or a newline in it would break the list).
            let title: alloc::string::String = title.chars().map(|c| if c == '\t' || c == '\n' { ' ' } else { c }).collect();
            out.push_str(&alloc::format!("{}\t{}\t{}\n", id, focus as u8, title));
        }
    }
    out
}

/// P6-696: a label clicked on the desktop's bar: window `id` comes in front with the focus.
pub fn raise_window(id: WindowId) -> Result<(), UiError> {
    let mut guard = SERVER.lock();
    let s = guard.as_mut().ok_or(UiError::NoWindow)?;
    if !s.raise(id) {
        return Err(UiError::NoWindow);
    }
    s.present();
    drop(guard);
    EVENTS.wake_all();
    Ok(())
}

/// The desktop's menu (of the program on thread `owner`) open over the windows at (x, y), `w` x `h`; `w` = 0: closed.
pub fn desktop_menu(owner: u64, x: usize, y: usize, w: usize, h: usize) -> Result<(), UiError> {
    let mut guard = SERVER.lock();
    let s = guard.as_mut().ok_or(UiError::NoWindow)?;
    if !s.set_menu(owner, (w > 0 && h > 0).then(|| Rect::new(x, y, w, h))) {
        return Err(UiError::NoWindow);
    }
    s.present();
    Ok(())
}

/// Closes every window of a program that ended (called by `proc::on_exit`).
pub fn close_owned(owner: u64) {
    if !RUNNING.load(Ordering::Acquire) {
        return;
    }
    let mut guard = SERVER.lock();
    if let Some(s) = guard.as_mut() {
        let ids: alloc::vec::Vec<WindowId> = s.windows().filter(|w| w.owner == owner).map(|w| w.id).collect();
        for id in ids {
            s.close(id);
        }
        s.present();
    }
    drop(guard);
    EVENTS.wake_all();
}

/// Where the contents of the first window of a program start on the screen (for the self-tests).
#[cfg(feature = "qemu-test")]
pub fn window_of(owner: u64) -> Option<(usize, usize)> {
    SERVER.lock().as_ref().and_then(|s| s.windows().find(|w| w.owner == owner).map(|w| w.client_origin()))
}

/// Whether a mouse button or a window is held (for the self-tests).
#[cfg(feature = "test-telecomanda-intrari")]
pub fn holding() -> bool {
    SERVER.lock().as_ref().is_some_and(|s| s.holding())
}

/// Owner and content origin of the window in front, the one with the focus (for the self-tests). P6-451: an overlay
/// above it does not count.
#[cfg(feature = "qemu-test")]
pub fn top_window() -> Option<(u64, (usize, usize))> {
    SERVER.lock().as_ref().and_then(|s| s.windows().filter(|w| !w.overlay).last().map(|w| (w.owner, w.client_origin())))
}

/// P6-688: the size of the contents of the topmost window and whether it is maximized (for the self-tests).
#[cfg(feature = "qemu-test")]
pub fn top_window_size() -> Option<(usize, usize, bool)> {
    SERVER.lock().as_ref().and_then(|s| s.windows().filter(|w| !w.overlay).last().map(|w| (w.client.width, w.client.height, w.maximized())))
}

/// P6-451: the windows from bottom to top as (owner, overlay) (for the self-tests).
#[cfg(feature = "qemu-test")]
pub fn stack() -> alloc::vec::Vec<(u64, bool)> {
    SERVER.lock().as_ref().map(|s| s.windows().map(|w| (w.owner, w.overlay)).collect()).unwrap_or_default()
}

/// Whether the program on thread `owner` has a window on the screen (P6-TUF-43: `arata` waits for it).
pub fn has_window(owner: u64) -> bool {
    SERVER.lock().as_ref().is_some_and(|s| s.windows().any(|w| w.owner == owner))
}

/// The owner of the topmost window (P6-TUF-69: `test-unelte` waits for a tool's window); None without windows.
pub fn top_owner() -> Option<u64> {
    if !RUNNING.load(Ordering::Acquire) {
        return None;
    }
    SERVER.lock().as_ref().and_then(|s| s.windows().filter(|w| !w.background && !w.overlay).last().map(|w| w.owner))
}

/// Where the mouse cursor is (the self-tests, and `muta` / `clic` of the live channel, P6-127).
pub fn cursor() -> Option<(usize, usize)> {
    SERVER.lock().as_ref().map(|s| s.cursor())
}

/// Puts the mouse at an exact place (`None` = leaves it where it is) with these buttons held (bit 0 left, 1 right, 2 middle):
/// the remote control. `false` = no window server, so no mouse.
pub fn pointer(to: Option<(usize, usize)>, buttons: u8) -> bool {
    let mut guard = SERVER.lock();
    let Some(s) = guard.as_mut() else { return false };
    s.point(to, buttons);
    drop(guard);
    LAST_INPUT.store(crate::arch::x86_64::apic::ticks(), Ordering::Relaxed);
    EVENTS.wake_all();
    true
}

/// Whether the window server has the screen now (the self-tests, and the live channel, P6-127).
pub fn running() -> bool {
    RUNNING.load(Ordering::Acquire)
}

/// P6-TUF-50: F1 opens the manual (`ajutor pentru <program>`) at the page of the program whose window was in front
/// (the desktop's page when only the desktop is open).
fn open_help(owner: u64) {
    let name = crate::proc::list().into_iter().find(|(id, _)| *id == owner).map(|(_, n)| n).unwrap_or_default();
    let program = name.rsplit('/').next().unwrap_or("").split_whitespace().next().unwrap_or("");
    let program = if program.is_empty() { "desktop" } else { program };
    match crate::proc::spawn_path("/bin/ajutor", &["ajutor", "pentru", program]) {
        Ok(_) => crate::serial_println!("ui: F1: ajutor pentru {}", program),
        Err(e) => crate::serial_println!("ui: F1: nu pot porni ajutorul ({:?})", e),
    }
}

/// P6-TUF-56: lock the screen after this many ms without a key or mouse move (0 = never). From the setting
/// `blocare_dupa` (minutes), through `SYS_LOCK`.
static IDLE_LOCK_MS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Tick of the last key press or mouse move.
static LAST_INPUT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Why the screen cannot be locked.
#[derive(Debug, PartialEq, Eq)]
pub enum LockError {
    /// No vault: its password is the one that unlocks, so there must be one.
    NoVault,
    NoScreen,
}

/// P6-TUF-56: locks the screen now. The vault closes too (its key and values wiped); the password that unlocks the
/// screen opens it again.
pub fn lock_screen() -> Result<(), LockError> {
    if crate::seif::status() == 0 {
        return Err(LockError::NoVault);
    }
    let zone = time_zone();
    let mut guard = SERVER.lock();
    let s = guard.as_mut().ok_or(LockError::NoScreen)?;
    if !s.locked() {
        crate::seif::close();
        s.lock(zone);
        crate::info!("ui: ecran blocat");
    }
    Ok(())
}

/// The hours added to the computer's clock for the time shown (lock screen, scheduled jobs): the setting `fus_orar`
/// ("+2", "-1"; 0 when missing), or 0 when `ceas_placa = "local"` (C-195: the clock already keeps the local time).
pub fn time_zone() -> i32 {
    let (board_local, zone) = clock_settings();
    if board_local { 0 } else { zone }
}

/// P6-455 (2.3 a): the hours the computer's clock is AHEAD of UTC — the `fus_orar` setting when `ceas_placa = "local"`
/// (the clock keeps the local time), else 0 (the clock keeps UTC). Certificates are judged on UTC.
pub fn board_clock_ahead_of_utc() -> i32 {
    let (board_local, zone) = clock_settings();
    if board_local { zone } else { 0 }
}

/// (`ceas_placa = "local"`, the `fus_orar` hours) from the settings file on the stick or the disk.
fn clock_settings() -> (bool, i32) {
    let text = ["/usb/config/settings.toml", "/disk/config/settings.toml"].into_iter().find_map(|p| crate::fs::read_all(p).ok()).unwrap_or_default();
    let text = alloc::string::String::from_utf8_lossy(&text);
    let get = |key: &str| text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().trim_matches('"'));
    let board_local = get("ceas_placa") == Some("local");
    let v = get("fus_orar").unwrap_or("0");
    let (sign, digits) = match v.strip_prefix('-') {
        Some(d) => (-1, d),
        None => (1, v.trim_start_matches('+')),
    };
    (board_local, digits.parse::<i32>().map(|h| (sign * h).clamp(-12, 14)).unwrap_or(0))
}

pub fn locked() -> bool {
    SERVER.lock().as_ref().is_some_and(|s| s.locked())
}

pub fn set_idle_lock_minutes(m: u64) {
    IDLE_LOCK_MS.store(m.min(24 * 60) * 60_000, Ordering::Relaxed);
}

/// The self-test's shorter idle limit (minutes would make it slow).
#[cfg(feature = "test-blocare")]
pub fn set_idle_lock_ms(ms: u64) {
    IDLE_LOCK_MS.store(ms, Ordering::Relaxed);
}

pub fn idle_lock_minutes() -> u64 {
    IDLE_LOCK_MS.load(Ordering::Relaxed) / 60_000
}

/// The lock screen's password, checked here (outside the server's lock: Argon2id takes about a second).
fn check_password(mut password: alloc::vec::Vec<u8>) {
    let result = crate::seif::open(&password);
    password.fill(0);
    let (ok, why) = match result {
        Ok(_) => (true, ""),
        Err(crate::seif::Error::WrongPassword) => (false, "parola gresita"),
        Err(e) => (false, e.message()),
    };
    crate::info!("ui: {}", if ok { "ecran deblocat" } else { "deblocare refuzata" });
    if let Some(s) = SERVER.lock().as_mut() {
        s.password_checked(ok, why);
    }
}

/// Feeds mouse and keyboard input to the server every 10 ms while it runs; stops it when the last
/// window has closed and gives the screen back to the text console.
fn input_thread() {
    use crate::arch::x86_64::apic;
    loop {
        START.wait_until(|| RUNNING.load(Ordering::Acquire));
        LAST_INPUT.store(apic::ticks(), Ordering::Relaxed);
        loop {
            let mut guard = SERVER.lock();
            let Some(s) = guard.as_mut() else { break };
            let any = s.pump();
            let help = s.take_help();
            let password = s.take_password();
            let now = apic::ticks();
            if any {
                LAST_INPUT.store(now, Ordering::Relaxed);
            }
            let idle = IDLE_LOCK_MS.load(Ordering::Relaxed);
            let idle_too_long = idle > 0 && !s.locked() && (now - LAST_INPUT.load(Ordering::Relaxed)) * 1000 / apic::HZ >= idle;
            if s.is_empty() {
                *guard = None; // dropping the server turns text output back on
                crate::gfx::console::clear(); // still under the lock: a new server cannot draw first
                RUNNING.store(false, Ordering::Release);
                break;
            }
            drop(guard);
            if let Some(owner) = help {
                open_help(owner);
            }
            if let Some(p) = password {
                check_password(p);
            }
            if idle_too_long {
                match lock_screen() {
                    Ok(()) => crate::info!("ui: blocat singur dupa {} s fara folosire", idle / 1000),
                    // No vault: asked again only after another idle period (not every 10 ms).
                    Err(_) => LAST_INPUT.store(apic::ticks(), Ordering::Relaxed),
                }
            }
            if any {
                EVENTS.wake_all();
            }
            sched::sleep_ms(10);
        }
    }
}
