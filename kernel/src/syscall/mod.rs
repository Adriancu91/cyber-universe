//! System calls: the services user programs ask the kernel for with the `syscall` instruction.
//! The entry code is in `arch/x86_64/syscall.rs`; this file checks the arguments and does the work.

use crate::mem::{address_space::USER_END, map::PAGE_SIZE, paging};
use crate::sched;

pub const SYS_EXIT: u64 = 0;
pub const SYS_WRITE: u64 = 1;
pub const SYS_YIELD: u64 = 2;
pub const SYS_SLEEP_MS: u64 = 3;
pub const SYS_OPEN: u64 = 4;
pub const SYS_READ: u64 = 5;
pub const SYS_CLOSE: u64 = 6;
pub const SYS_STAT: u64 = 7;
pub const SYS_WINDOW_CREATE: u64 = 8;
pub const SYS_WINDOW_PRESENT: u64 = 9;
pub const SYS_EVENT_WAIT: u64 = 10;
pub const SYS_WINDOW_CLOSE: u64 = 11;
pub const SYS_SPAWN: u64 = 12;
pub const SYS_WAIT: u64 = 13;
pub const SYS_LIST: u64 = 14;
pub const SYS_TIME: u64 = 15;
pub const SYS_SCREEN_SIZE: u64 = 16;
pub const SYS_SYSINFO: u64 = 17;
pub const SYS_KILL: u64 = 18;
pub const SYS_CREATE: u64 = 19;
pub const SYS_REMOVE: u64 = 20;
pub const SYS_MODULE: u64 = 21;
pub const SYS_TERM_OPEN: u64 = 22;
pub const SYS_TERM_READ: u64 = 23;
pub const SYS_TERM_WRITE: u64 = 24;
pub const SYS_RESOLVE: u64 = 25;
pub const SYS_TCP_CONNECT: u64 = 26;
pub const SYS_UDP_OPEN: u64 = 27;
pub const SYS_UDP_SEND: u64 = 28;
pub const SYS_UDP_RECV: u64 = 29;
pub const SYS_NET_INFO: u64 = 30;
pub const SYS_PING: u64 = 31;
pub const SYS_RANDOM: u64 = 32;
pub const SYS_RENAME: u64 = 33;
pub const SYS_SYNC: u64 = 34;
pub const SYS_MEM_MAP: u64 = 35;
pub const SYS_MEM_UNMAP: u64 = 36;
pub const SYS_THREAD_SPAWN: u64 = 37;
pub const SYS_THREAD_JOIN: u64 = 38;
pub const SYS_THREAD_EXIT: u64 = 39;
pub const SYS_PROMISE: u64 = 40;
pub const SYS_UNVEIL: u64 = 41;
pub const SYS_SECRET: u64 = 42;
pub const SYS_GPU_KRONOS: u64 = 43;
/// P6-65 (C-87 item 3): one line typed at the keyboard (or in the program's terminal window), echoed as it is typed.
pub const SYS_READ_LINE: u64 = 44;
/// P6-99 (C-148 point 2): `/bin/kronos`'s answer to a question of the check after the board (`gpu_kronos`).
pub const SYS_GPU_KRONOS_LOGITS: u64 = 45;
/// P6-TUF-11: crash(msg, len): the program panicked; the kernel writes the crash report and ends it with code 101.
pub const SYS_CRASH: u64 = 46;
/// P6-TUF-14: fs_space(path, len, buf): writes (total bytes, free bytes) of the volume holding `path` as two u64.
pub const SYS_FS_SPACE: u64 = 47;
/// P6-TUF-18: screen_capture(window, buf, len): a picture of the screen (window = 0) or of its topmost window (1),
/// without the cursor and the caller's own windows, as 0x00RRGGBB pixels into buf (len pixels). Returns w | h << 16.
pub const SYS_SCREEN_CAPTURE: u64 = 48;
/// P6-TUF-24: audio(op, a2, a3): the sound card. op 0 = text about it into (buf a2, len a3), returns its length;
/// 1 = play (buf a2, len a3) of 16-bit stereo 48 kHz PCM, waits while the ring is full, returns the bytes taken;
/// 2 = start the card (explicit command on real hardware), its text or the reason it was refused into (a2, a3),
/// NUL-ended; 3 = volume a2 (0..100); 4 = wait until everything written was played; 5 = stop now;
/// 6 = bytes written and not yet played.
pub const SYS_AUDIO: u64 = 49;
/// P6-TUF-29: disks(op, index, buf, len): the disks the OS saw (reads only). op 0 = the disk and partition list as text
/// (`block::list_text`); op 1 = the health of disk `index`, asked now (`block::health_text`). Returns the text length
/// (cut to len), E_NOT_FOUND for no such disk.
pub const SYS_DISKS: u64 = 50;
/// P6-TUF-28: the vault (`seif.rs`): 0 status, 1 open(password), 2 close, 3 create(password, m KiB), 4 put(name, value),
/// 5 list(buf) (names only), 6 change password(new), 7 remove(name). Only for programs without limits (the system's
/// own); values never come out of here: a program gets one by opening the secret's path after asking for it.
pub const SYS_SEIF: u64 = 51;
/// P6-TUF-48 (coada #46): ui_theme(light): the frames and the desktop in the light (1) or dark (0) theme.
pub const SYS_UI_THEME: u64 = 52;
/// P6-TUF-55: net_mode(op, buf, len): 0 = read the mode into 17 bytes, 1 = set it from them (system programs only).
pub const SYS_NET_MODE: u64 = 53;
/// P6-TUF-56: lock(op, arg): 0 = lock the screen now, 1 = is it locked, 2 = lock after `arg` idle minutes (0 = never),
/// 3 = that setting. Unlocking is only by typing the vault's password on the lock screen itself.
pub const SYS_LOCK: u64 = 54;
/// P6-TUF-86: seek(fd, offset, whence): moves the position of an open file (0 = from the start, 1 = from the current
/// position, 2 = from the end; `offset` is signed); returns the new position. A socket or the console gives E_INVALID.
pub const SYS_SEEK: u64 = 55;
/// P6-TUF-86: truncate(fd, len): makes the open file exactly `len` bytes (shorter: the rest is freed; longer: zeros).
/// Needs `wpath` and write rights on the file's path; the position does not move.
pub const SYS_TRUNCATE: u64 = 56;
/// P6-462 (PLAN-OS 2.7 b): clip(op, buf, len): the system's copy memory (`ui::clip`, UTF-8, at most 64 KiB).
/// op 0 = set it from `buf` / `len` (0 = empty it); op 1 = copy it into `buf` (at most `len` bytes), returns its full
/// length (call again with a bigger buffer if it is larger); op 2 = how many times it was set since boot.
pub const SYS_CLIP: u64 = 57;
/// P6-494 (D-018 point 2): futex(addr, op, value, ms): waiting on a `u32` of the program's memory (aligned to 4).
/// op 0 = sleep while `*addr == value`, at most `ms` milliseconds (`u64::MAX` = no limit, 0 = only look): 0 = woken,
/// 1 = the value was already different, E_TIMEOUT = the time passed; op 1 = wake at most `value` threads sleeping on
/// `addr`, the longest waiting first, returns how many.
pub const SYS_FUTEX: u64 = 58;
/// P6-696 (C-215 (B), the program labels on the desktop's bar): taskbar(op, a, b). op 0 = the open windows into `a`
/// (at most `b` bytes) as `id<TAB>1|0<TAB>title` lines (1 = the one with the focus), in the order they were opened, without
/// the desktop; returns the full length (call again with a bigger buffer if it is larger). op 1 = window `a` in front with
/// the focus (E_NOT_FOUND: no such window, the desktop, or the screen is locked). op 2 = the menu of
/// the caller's desktop is open at `a` = x | y << 16, `b` = width | height << 16, above the windows and with the keys
/// (`b` = 0: closed). Only the system's own programs: an
/// installed app may not read other programs' window titles or move them (E_DENIED).
pub const SYS_TASKBAR: u64 = 59;

mod net;
mod ui;

/// Error results (negative, like the convention most systems use).
pub const E_INVALID: i64 = -1; // unknown call or bad argument
pub const E_FAULT: i64 = -2; // pointer outside the program's memory
pub const E_NOT_FOUND: i64 = -3; // no such file or directory
pub const E_IS_DIR: i64 = -4; // a directory where a file is needed
pub const E_BAD_FD: i64 = -5; // descriptor not open
pub const E_TOO_MANY: i64 = -6; // too many open files
pub const E_EXISTS: i64 = -7; // a file or folder with that name exists
pub const E_READ_ONLY: i64 = -8; // the disk is not marked for writing
pub const E_NOT_EMPTY: i64 = -9; // folder not empty
pub const E_NO_SPACE: i64 = -10; // disk full
pub const E_NO_MEMORY: i64 = -22; // not enough free memory (mem_map, K6-03)
pub const E_BUSY: i64 = -23; // other threads of the program still run (mem_unmap, K6-04)
pub const E_DENIED: i64 = -24; // outside the program's promises or rights (P6-23)
pub const E_SEIF_DAMAGED: i64 = -25; // P6-TUF-28: the vault file is changed or not a vault
pub const E_SEIF_PASSWORD: i64 = -26; // P6-TUF-28: the password does not open the vault
pub const E_SEIF_CLOSED: i64 = -27; // P6-TUF-28: the vault is closed
// Module manager (call 21).
pub const E_MOD_MISSING_DEPENDENCY: i64 = -11;
pub const E_MOD_NEEDED: i64 = -12;
pub const E_MOD_RUNNING: i64 = -13;
pub const E_MOD_NOT_RUNNING: i64 = -14;
pub const E_MOD_BAD_PACKAGE: i64 = -15;
pub const E_MOD_NO_PROGRAM: i64 = -16;
const PATH_MAX: u64 = 1024;

/// Called from `syscall_entry` with interrupts disabled, on the thread's kernel stack.
pub extern "C" fn dispatch(nr: u64, a1: u64, a2: u64, _a3: u64, a4: u64, a5: u64) -> i64 {
    // The kernel may now be interrupted (and preempted) while it serves the call.
    // SAFETY: the IDT and the scheduler are ready long before any program runs.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) }
    let result = call(nr, a1, a2, _a3, a4, a5);
    if sched::killed() {
        exit_current(EXIT_KILLED);
    }
    result
}

/// Exit code of a program stopped by `proc::kill`.
pub const EXIT_KILLED: i64 = -9;

/// The promise group a call belongs to (P6-23); `None` = always allowed (ending, and the calls that only narrow).
fn group_of(nr: u64) -> Option<u64> {
    use crate::proc::rights::*;
    Some(match nr {
        SYS_EXIT | SYS_THREAD_EXIT | SYS_CRASH | SYS_PROMISE | SYS_UNVEIL | SYS_SECRET | SYS_SEIF => return None,
        SYS_WRITE | SYS_YIELD | SYS_SLEEP_MS | SYS_READ | SYS_CLOSE | SYS_TIME | SYS_SYSINFO | SYS_RANDOM
        | SYS_MEM_MAP | SYS_MEM_UNMAP | SYS_THREAD_SPAWN | SYS_THREAD_JOIN | SYS_READ_LINE | SYS_SEEK | SYS_FUTEX => P_STDIO,
        SYS_OPEN | SYS_STAT | SYS_LIST | SYS_FS_SPACE | SYS_DISKS | SYS_GPU_KRONOS | SYS_GPU_KRONOS_LOGITS => P_RPATH,
        SYS_CREATE | SYS_REMOVE | SYS_RENAME | SYS_SYNC | SYS_TRUNCATE => P_WPATH,
        SYS_RESOLVE | SYS_TCP_CONNECT | SYS_UDP_OPEN | SYS_UDP_SEND | SYS_UDP_RECV | SYS_NET_INFO | SYS_PING | SYS_NET_MODE => P_INET,
        SYS_SPAWN | SYS_WAIT | SYS_KILL => P_PROC,
        SYS_WINDOW_CREATE | SYS_WINDOW_PRESENT | SYS_EVENT_WAIT | SYS_WINDOW_CLOSE | SYS_SCREEN_SIZE | SYS_SCREEN_CAPTURE | SYS_TERM_OPEN
        | SYS_TERM_READ | SYS_TERM_WRITE | SYS_UI_THEME | SYS_LOCK | SYS_CLIP | SYS_TASKBAR => P_UI,
        SYS_MODULE => P_MODULE,
        SYS_AUDIO => P_AUDIO,
        _ => return None, // unknown: refused below as E_INVALID
    })
}

/// May the current program reach `path` with `need` (`rights::R_*`)? A hidden path looks like a missing one.
fn path_allowed(path: &str, need: u8) -> Result<(), i64> {
    use crate::proc::rights::Denied;
    match crate::proc::with_rights(|r| r.check_path(path, need)) {
        None | Some(Ok(())) => Ok(()),
        Some(Err(Denied::Hidden)) => Err(E_NOT_FOUND),
        Some(Err(_)) => {
            crate::warn!("drepturi: {}: {} refuzat (fara drept)", crate::proc::current_name(), path);
            crate::proc::rights::record_refusal(&alloc::format!("fisierul {}", path));
            Err(E_DENIED)
        }
    }
}

fn call(nr: u64, a1: u64, a2: u64, _a3: u64, a4: u64, a5: u64) -> i64 {
    if let Some(group) = group_of(nr)
        && crate::proc::with_rights(|r| r.check_call(group)).is_some_and(|r| r.is_err())
    {
        crate::warn!("drepturi: {}: apelul {} refuzat (nu e in promisiuni)", crate::proc::current_name(), nr);
        crate::proc::rights::record_refusal(crate::proc::rights::group_words(group));
        return E_DENIED;
    }
    match nr {
        SYS_EXIT => exit_current(a1 as i64),
        SYS_WRITE => write(a1, a2, _a3),
        SYS_YIELD => {
            sched::yield_now();
            0
        }
        SYS_SLEEP_MS => {
            sched::sleep_ms(a1);
            0
        }
        SYS_OPEN => open(a1, a2),
        SYS_READ => read(a1, a2, _a3),
        SYS_CLOSE => close(a1),
        SYS_SEEK => seek(a1, a2 as i64, _a3),
        SYS_TRUNCATE => truncate(a1, a2),
        SYS_CLIP => clip(a1, a2, _a3),
        SYS_TASKBAR => ui::taskbar(a1, a2, _a3),
        SYS_FUTEX => futex(a1, a2, _a3, a4),
        SYS_STAT => stat(a1, a2),
        SYS_FS_SPACE => fs_space(a1, a2, _a3),
        SYS_WINDOW_CREATE => ui::window_create(a1, a2, _a3),
        SYS_WINDOW_PRESENT => ui::window_present(a1, a2, _a3, a4),
        SYS_EVENT_WAIT => ui::event_wait(a1, a2),
        SYS_WINDOW_CLOSE => ui::window_close(a1),
        SYS_SPAWN => spawn(a1, a2, _a3, a4),
        SYS_WAIT => crate::proc::wait_child(a1),
        SYS_LIST => list(a1, a2, _a3, a4),
        SYS_TIME => time(),
        SYS_SCREEN_SIZE => ui::screen_size(),
        SYS_UI_THEME => {
            crate::ui::set_theme(a1 & 1 != 0);
            0
        }
        SYS_SCREEN_CAPTURE => ui::screen_capture(a1, a2, _a3),
        SYS_AUDIO => audio(a1, a2, _a3),
        SYS_DISKS => disks(a1, a2, _a3, a4),
        SYS_SYSINFO => sysinfo(a1, a2, _a3),
        SYS_KILL => {
            if crate::proc::kill(a1) { 0 } else { E_NOT_FOUND }
        }
        SYS_CREATE => create(a1, a2, _a3),
        SYS_REMOVE => remove(a1, a2),
        SYS_RENAME => rename(a1, a2, _a3, a4),
        SYS_SYNC => sync(a1, a2),
        SYS_MODULE => module(a1, a2, _a3, a4, a5),
        SYS_TERM_OPEN => crate::term::open(sched::current_id()) as i64,
        SYS_TERM_READ => term_read(a1, a2, _a3),
        SYS_TERM_WRITE => match user_path(a2, _a3) {
            Ok(text) => {
                if crate::term::send_keys(sched::current_id(), a1, &text) { 0 } else { E_NOT_FOUND }
            }
            Err(e) => e,
        },
        SYS_RESOLVE => net::resolve(a1, a2),
        SYS_TCP_CONNECT => net::tcp_connect(a1, a2, _a3),
        SYS_UDP_OPEN => net::udp_open(a1),
        SYS_UDP_SEND => net::udp_send(a1, a2, _a3, a4, a5),
        SYS_UDP_RECV => net::udp_recv(a1, a2, _a3, a4, a5),
        SYS_NET_INFO => net::net_info(a1, a2),
        SYS_NET_MODE => net::net_mode(a1, a2, _a3),
        SYS_LOCK => match a1 {
            0 => match crate::ui::lock_screen() {
                Ok(()) => 0,
                Err(crate::ui::LockError::NoVault) => E_NOT_FOUND,
                Err(crate::ui::LockError::NoScreen) => E_INVALID,
            },
            1 => crate::ui::locked() as i64,
            // P6-370 (safety): an installed app may lock the screen, not turn the automatic lock off.
            2 if crate::proc::with_rights(|r| r.is_installed_app()) == Some(true) => {
                crate::warn!("drepturi: {}: schimbarea blocarii automate refuzata (doar programele sistemului)", crate::proc::current_name());
                E_DENIED
            }
            2 => {
                crate::ui::set_idle_lock_minutes(a2);
                0
            }
            3 => crate::ui::idle_lock_minutes() as i64,
            _ => E_INVALID,
        },
        SYS_PING => net::ping(a1, a2, _a3),
        SYS_RANDOM => random(a1, a2),
        SYS_MEM_MAP => mem_map(a1),
        SYS_MEM_UNMAP => match crate::proc::unmap_region(a1, a2) {
            Ok(_) => 0,
            Err(crate::proc::UnmapError::NoSuchRegion) => E_INVALID,
            Err(crate::proc::UnmapError::ThreadsRunning) => E_BUSY,
        },
        SYS_THREAD_SPAWN => thread_spawn(a1, a2, _a3, a4),
        SYS_THREAD_JOIN => crate::proc::thread_join(a1),
        SYS_THREAD_EXIT => match crate::proc::main_of(sched::current_id()) {
            Some(_) => end_thread(a1 as i64),
            None => exit_current(a1 as i64), // the main thread: the whole program ends
        },
        SYS_PROMISE => crate::proc::with_rights(|r| r.promise(a1) as i64).unwrap_or(E_INVALID),
        SYS_UNVEIL => unveil(a1, a2, _a3),
        SYS_SECRET => secret(a1, a2, _a3),
        SYS_SEIF => seif(a1, a2, _a3, a4, a5),
        SYS_GPU_KRONOS => gpu_kronos(a1, a2, _a3, a4),
        SYS_GPU_KRONOS_LOGITS => gpu_kronos_logits(a1, a2, _a3, a4, a5),
        SYS_READ_LINE => read_line(a1, a2),
        SYS_CRASH => {
            let msg = if a2 <= 512 && user_range_ok(a1, a2, false) {
                // SAFETY: the range was checked to be readable user memory of this program.
                let bytes = unsafe { core::slice::from_raw_parts(a1 as *const u8, a2 as usize) };
                alloc::string::String::from_utf8_lossy(bytes).into_owned()
            } else {
                alloc::string::String::from("(mesaj ilizibil)")
            };
            crate::cadere::record(&alloc::format!("panica: {}", msg));
            exit_current(101)
        }
        _ => E_INVALID,
    }
}

/// unveil(path, length, rights): from now on only the listed paths are visible (rights: 1 read, 2 write,
/// 4 create/delete); length 0 closes the list for good. P6-23.
fn unveil(ptr: u64, len: u64, rights: u64) -> i64 {
    let path = if len == 0 {
        alloc::string::String::new()
    } else {
        match user_path(ptr, len) {
            Ok(p) => p,
            Err(e) => return e,
        }
    };
    match crate::proc::with_rights(|r| r.unveil(&path, rights as u8)) {
        Some(Ok(())) => 0,
        Some(Err(crate::proc::rights::Denied::Hidden)) => E_INVALID,
        Some(Err(_)) => E_DENIED,
        None => E_INVALID,
    }
}

/// gpu_kronos(request, request_len, buf, buf_len) (P6-62 step 3, `kronos --gpu`): the request is text, one item per
/// line: `placa` or `sim`, the model path, how many tokens, the prompt's token ids separated by commas, and optionally
/// (P6-99) `verificare os`: the check after the board by the calling program's fast engine. Runs the window chain with
/// the request at `i14-simbol` (only after the shell's `DA`, see `gpu_tur::KRONOS_ARMED`). Writes to `buf` the line
/// `ok 1,2,3` or `eroare <why>`, then the chain's lines (as many as fit); with the check, first the line
/// `verifica <token> <pozitie>` (answered by `gpu_kronos_logits`). Returns the bytes written.
fn gpu_kronos(ptr: u64, len: u64, buf: u64, buf_len: u64) -> i64 {
    use alloc::vec::Vec;
    if len == 0 || len > 64 * 1024 || !user_range_ok(ptr, len, false) || buf_len < 256 || !user_range_ok(buf, buf_len, true) {
        return E_FAULT;
    }
    // SAFETY: the range was just checked to be mapped user memory of the current address space.
    let req = unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) };
    let Ok(req) = core::str::from_utf8(req) else { return E_INVALID };
    let mut it = req.lines();
    let (Some(kind), Some(path), Some(n), Some(ids)) = (it.next(), it.next(), it.next(), it.next()) else { return E_INVALID };
    let os_check = match it.next().map(str::trim) {
        None | Some("") => false,
        Some("verificare os") => true,
        Some(_) => return E_INVALID,
    };
    let sim = match kind {
        "sim" => true,
        "placa" => false,
        _ => return E_INVALID,
    };
    let Ok(n) = n.trim().parse::<usize>() else { return E_INVALID };
    let prompt: Option<Vec<usize>> = ids.split(',').map(|t| t.trim().parse::<usize>().ok()).collect();
    let Some(prompt) = prompt else { return E_INVALID };
    if let Err(e) = path_allowed(path, crate::proc::rights::R_READ) {
        return e;
    }
    kronos_out(crate::drivers::gpu_tur::kronos_gpu(path, prompt, n, sim, os_check), buf, buf_len)
}

/// gpu_kronos_logits(position, logits, count, buf, buf_len) (P6-99): the answer to `verifica <token> <pozitie>`: `count`
/// f32 values (the fast engine's logits at that position), or `count` = 0 when the program could not compute them.
/// Then, like `gpu_kronos`, the next question or the end in `buf`. Only the thread that made the request may answer.
fn gpu_kronos_logits(pos: u64, ptr: u64, count: u64, buf: u64, buf_len: u64) -> i64 {
    if count > 1 << 22 || !user_range_ok(ptr, count * 4, false) || buf_len < 256 || !user_range_ok(buf, buf_len, true) {
        return E_FAULT;
    }
    let logits = if count == 0 {
        Err(alloc::string::String::from("motorul programului a refuzat pozitia"))
    } else {
        let mut v = alloc::vec![0f32; count as usize];
        // SAFETY: the range was just checked to be mapped user memory of this program; f32 has no invalid bit patterns
        // and the copy is byte-wise (no alignment needed).
        unsafe { core::ptr::copy_nonoverlapping(ptr as *const u8, v.as_mut_ptr() as *mut u8, count as usize * 4) };
        Ok(v)
    };
    match crate::drivers::gpu_tur::kronos_answer(pos as usize, logits) {
        Some(step) => kronos_out(step, buf, buf_len),
        None => E_INVALID,
    }
}

/// P6-431 (C-197 note of 10 Dec 19:40, point a): the chain's lines in at most `room` bytes. All of them when they fit;
/// otherwise the first lines up to three quarters of the room, then one line saying how many were left out, then the
/// LAST lines that fit (until P6-431 the end was cut: os-654's 4 000 steps lost the `rezultat lant:` line, so the
/// report said "lantul nu a dat un rezultat").
pub(crate) fn kronos_fit_lines(lines: &[alloc::string::String], room: usize) -> alloc::string::String {
    use alloc::string::String;
    let total: usize = lines.iter().map(|l| l.len() + 1).sum();
    let mut out = String::new();
    if total <= room {
        for l in lines {
            out.push_str(l);
            out.push('\n');
        }
        return out;
    }
    // Room for the count line itself (~140 bytes), so the last line is never cut by the copy into `buf`.
    let room = room.saturating_sub(192);
    let head_room = room / 4 * 3;
    let mut head = 0usize;
    for l in lines {
        if out.len() + l.len() + 1 > head_room {
            break;
        }
        out.push_str(l);
        out.push('\n');
        head += 1;
    }
    // The tail, from the end backwards, in what is left (the count line is outside `room`: 96 bytes kept by the caller).
    let mut left = room.saturating_sub(out.len());
    let mut first_tail = lines.len();
    while first_tail > head && lines[first_tail - 1].len() + 1 <= left {
        left -= lines[first_tail - 1].len() + 1;
        first_tail -= 1;
    }
    out.push_str(&alloc::format!(
        "kronos --gpu: raspunsul lantului taiat: {} randuri nu au incaput (din mijloc; P6-431: inceputul si sfarsitul, cu verdictul, raman)\n",
        first_tail - head
    ));
    for l in &lines[first_tail..] {
        out.push_str(l);
        out.push('\n');
    }
    out
}

/// P6-431: [`kronos_fit_lines`] checked on written lines: short = whole; long = starts with the first line, ends with
/// the last (the verdict), says how many it left out, and stays within the room (+ the count line).
pub(crate) fn kronos_fit_self_test() -> bool {
    use alloc::{string::String, vec::Vec};
    let few: Vec<String> = (0..3).map(|k| alloc::format!("rand {}", k)).collect();
    let short = kronos_fit_lines(&few, 1000) == "rand 0\nrand 1\nrand 2\n";
    let mut many: Vec<String> = (0..10_000).map(|k| alloc::format!("kronos --gpu: procesorul in pasul {}: 0123456789", k)).collect();
    many.push(String::from("gpu0: rezultat lant: toti pasii au trecut (1 scrieri)"));
    let room = 64 * 1024;
    let out = kronos_fit_lines(&many, room);
    let kept: usize = out.lines().filter(|l| l.contains("procesorul in pasul") || l.contains("rezultat lant")).count();
    let said = out.lines().any(|l| l.contains(&alloc::format!("{} randuri nu au incaput", many.len() - kept)));
    short
        && out.starts_with("kronos --gpu: procesorul in pasul 0:")
        && out.ends_with("rezultat lant: toti pasii au trecut (1 scrieri)\n")
        && said
        && out.len() <= room
}

/// Writes a `kronos --gpu` step into the program's `buf` (already checked writable); returns the bytes written.
fn kronos_out(step: crate::drivers::gpu_tur::KronosStep, buf: u64, buf_len: u64) -> i64 {
    use crate::drivers::gpu_tur::KronosStep;
    use alloc::{string::String, vec::Vec};
    let out = match step {
        KronosStep::Verifica { token, pos } => alloc::format!("verifica {} {}\n", token, pos),
        KronosStep::Gata(res, lines) => {
            let mut out = match &res {
                Ok(t) => {
                    let ids: Vec<String> = t.iter().map(|x| alloc::format!("{}", x)).collect();
                    alloc::format!("ok {}\n", ids.join(","))
                }
                Err(why) => alloc::format!("eroare {}\n", why.replace('\n', " ")),
            };
            // The chain already wrote its lines to the log (`gpu_i6::finish`).
            // P6-311 (os-551): a line that does not fit is counted and the count said (room kept for it), so a cut
            // report says so instead of silently losing its verdicts.
            let room = (buf_len as usize).saturating_sub(96).saturating_sub(out.len());
            out.push_str(&kronos_fit_lines(&lines, room));
            out
        }
    };
    let n = out.len().min(buf_len as usize);
    // SAFETY: the range was checked to be writable user memory of this program.
    unsafe { core::ptr::copy_nonoverlapping(out.as_ptr(), buf as *mut u8, n) };
    n as i64
}

/// secret(op, path, length): op 1 = this program asks for one secret file (`/usb/claude.key`,
/// `/usb/github.token`); op 0 = it gives up every secret for good. P6-23.
fn secret(op: u64, ptr: u64, len: u64) -> i64 {
    match op {
        0 => crate::proc::with_rights(|r| r.drop_secrets()).map_or(E_INVALID, |()| 0),
        1 => {
            let path = match user_path(ptr, len) {
                Ok(p) => p,
                Err(e) => return e,
            };
            match crate::proc::with_rights(|r| r.check_call(crate::proc::rights::P_RPATH).and_then(|()| r.ask_secret(&path))) {
                Some(Ok(())) => {
                    crate::info!("drepturi: {} a cerut {}", crate::proc::current_name(), path);
                    0
                }
                Some(Err(_)) => E_DENIED,
                None => E_INVALID,
            }
        }
        _ => E_INVALID,
    }
}

/// Ends the program running on this thread with `code` and the thread with it. On an additional thread (K6-04) the
/// whole program ends too (its main thread is stopped and exits with `code`), unless this thread was itself asked to
/// stop: then only this thread ends (the program is ending, or `kill`).
/// P6-TUF-11: a user program faulted (`what` at `rip`, `address` for a page fault): the crash report is written on the
/// program's own thread, then it ends with -1 as before.
pub fn crash_exit(what: &str, rip: u64, address: Option<u64>) -> ! {
    // SAFETY: as in `exit_current`: the fault came from ring 3, so this thread holds no kernel lock.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) }
    let cause = match address {
        Some(a) if a < 0x1000 => alloc::format!("{} la RIP={:#x}: acces la adresa {:#x} (pointer nul)", what, rip, a),
        Some(a) => alloc::format!("{} la RIP={:#x}: acces la adresa {:#x}", what, rip, a),
        None => alloc::format!("{} la RIP={:#x}", what, rip),
    };
    crate::cadere::record(&cause);
    exit_current(-1)
}

pub fn exit_current(code: i64) -> ! {
    // SAFETY: re-enables interrupts if an exception handler called us with them off; we are on the
    // thread's own kernel stack, which stays valid until the scheduler frees it after the switch.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) }
    let id = sched::current_id();
    if let Some(main) = crate::proc::main_of(id) {
        if !sched::killed() {
            crate::proc::end_program(main, code);
        }
        end_thread(code)
    }
    crate::info!("proces: firul {} a iesit cu codul {}", id, crate::proc::exit_code(id, code));
    crate::proc::on_exit(id, code);
    sched::exit()
}

/// Ends only the current additional thread of a program (K6-04): `thread_exit`, or the thread was stopped.
fn end_thread(code: i64) -> ! {
    // SAFETY: as in `exit_current`.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) }
    crate::proc::thread_exited(sched::current_id(), code);
    sched::exit()
}

/// thread_spawn(entry, stack_top, arg0, arg1) (K6-04): a new thread of this program; it starts at `entry` with
/// `rsp = stack_top`, `rdi = arg0`, `rsi = arg1`. The 64 bytes under `stack_top` must be writable program memory.
fn thread_spawn(entry: u64, stack_top: u64, arg0: u64, arg1: u64) -> i64 {
    if entry == 0 || entry >= USER_END {
        return E_INVALID;
    }
    if stack_top < 64 || !user_range_ok(stack_top - 64, 64, true) {
        return E_FAULT;
    }
    crate::proc::thread_spawn(entry, stack_top, arg0, arg1)
}

/// True if every byte of `[addr, addr + len)` is in the program's half and mapped with USER rights
/// (and WRITABLE, if `write`) in the current tables.
pub(super) fn user_range_ok(addr: u64, len: u64, write: bool) -> bool {
    let Some(end) = addr.checked_add(len) else { return false };
    if end > USER_END {
        return false;
    }
    let mut page = addr & !(PAGE_SIZE - 1);
    while page < end {
        if !paging::user_accessible(paging::cr3(), page, write) {
            return false;
        }
        page += PAGE_SIZE;
    }
    true
}

/// write(fd, buf, len): fd 1 and 2 = the console (screen + serial); an open file is written at its
/// position, which then moves on. Returns the number of bytes written.
fn write(fd: u64, buf: u64, len: u64) -> i64 {
    if fd == 0 || len > 64 * 1024 {
        return E_INVALID;
    }
    if !user_range_ok(buf, len, false) {
        return E_FAULT;
    }
    // SAFETY: the whole range was just checked to be mapped user memory of the current address space.
    let bytes = unsafe { core::slice::from_raw_parts(buf as *const u8, len as usize) };
    if fd >= crate::proc::FIRST_FD as u64 {
        match net::socket_of(fd) {
            Some(crate::proc::Socket::Tcp(id)) => return net::tcp_write(id, &alloc::vec::Vec::from(bytes)),
            Some(crate::proc::Socket::Udp(_)) => return E_INVALID, // datagrams: udp_send
            None => {}
        }
        let index = fd as usize - crate::proc::FIRST_FD;
        let Some(Some((path, offset))) =
            crate::proc::with_files(|f| f.get(index).and_then(|o| o.as_ref()).map(|o| (o.path.clone(), o.offset)))
        else {
            return E_BAD_FD;
        };
        // Writing to a file: the program must have promised `wpath` and see the path with write rights (P6-23).
        if crate::proc::with_rights(|r| r.check_call(crate::proc::rights::P_WPATH)).is_some_and(|r| r.is_err()) {
            return E_DENIED;
        }
        if let Err(e) = path_allowed(&path, crate::proc::rights::R_WRITE) {
            return e;
        }
        // Copied first, so no file-system lock is held while touching user memory.
        let data = alloc::vec::Vec::from(bytes);
        let n = match crate::fs::write(&path, offset, &data) {
            Ok(n) => n,
            Err(e) => return fs_error(e),
        };
        crate::proc::with_files(|f| {
            if let Some(Some(o)) = f.get_mut(index) {
                o.offset += n as u64;
            }
        });
        return n as i64;
    }
    console_out(bytes);
    len as i64
}

/// Program text for the console: the program's terminal window, or the screen + serial port (+ the automatic mode's report).
fn console_out(bytes: &[u8]) {
    if let Some(t) = crate::proc::terminal() {
        crate::term::write(t, bytes);
        return;
    }
    let text = core::str::from_utf8(bytes).unwrap_or("<text invalid>");
    // P6-206: the list's background `agent veghe` writes only to the serial port: its lines must not land in the report
    // (or the parsed output) of the command running beside it, nor on the screen.
    let watch = crate::shell::auto::watch_thread();
    if watch != 0 && crate::sched::current_id() == watch {
        crate::serial_print!("{}", text);
        return;
    }
    crate::shell::program_output(text); // the automatic mode's report (P6-41)
    crate::serial_print!("{}", text);
    crate::print!("{}", text);
}

/// read_line(buf, len) (P6-65): waits for one line from the keyboard, or from the terminal window the program was started
/// in; echoes it (Backspace erases); returns its length in bytes (UTF-8, without the Enter), or E_INVALID when the window
/// closed. At most `len` bytes (up to 4 KiB): the keys after that are ignored until Enter.
fn read_line(buf: u64, len: u64) -> i64 {
    use crate::drivers::keyboard::Key;
    if len == 0 || len > 4096 {
        return E_INVALID;
    }
    if !user_range_ok(buf, len, true) {
        return E_FAULT;
    }
    let term = crate::proc::terminal();
    let mut line = alloc::string::String::new();
    loop {
        let key = match term {
            Some(t) => match crate::term::wait_key(t) {
                Some(k) => k,
                None => return E_INVALID,
            },
            None => crate::drivers::keyboard::wait_key(),
        };
        match key {
            Key::Enter => {
                console_out(b"\n");
                break;
            }
            Key::Backspace => {
                if line.pop().is_some() {
                    console_out(b"\x08");
                }
            }
            Key::Char(c) if !c.is_control() && line.len() + c.len_utf8() <= len as usize => {
                line.push(c);
                let mut b = [0u8; 4];
                console_out(c.encode_utf8(&mut b).as_bytes());
            }
            _ => {}
        }
    }
    // SAFETY: [buf, buf + len) was checked to be writable user memory; line.len() <= len.
    unsafe { core::ptr::copy_nonoverlapping(line.as_ptr(), buf as *mut u8, line.len()) };
    line.len() as i64
}

fn fs_error(e: crate::fs::FsError) -> i64 {
    use crate::fs::FsError;
    match e {
        FsError::NotFound | FsError::NotADirectory => E_NOT_FOUND,
        FsError::IsADirectory => E_IS_DIR,
        FsError::AlreadyExists => E_EXISTS,
        FsError::ReadOnly => E_READ_ONLY,
        FsError::NotEmpty => E_NOT_EMPTY,
        FsError::NoSpace => E_NO_SPACE,
        _ => E_INVALID,
    }
}

/// Copies `text` into the program's buffer (address, length), NUL-ended when it fits; returns the bytes copied.
fn put_text(buf: u64, len: u64, text: &str) -> Result<usize, i64> {
    if !user_range_ok(buf, len, true) {
        return Err(E_FAULT);
    }
    let n = text.len().min(len as usize);
    // SAFETY: the range was just checked to be writable user memory of the current address space; n <= len.
    unsafe {
        core::ptr::copy_nonoverlapping(text.as_ptr(), buf as *mut u8, n);
        if n < len as usize {
            (buf as *mut u8).add(n).write(0);
        }
    }
    Ok(n)
}

/// The disks (P6-TUF-29): see `SYS_DISKS`.
fn disks(op: u64, index: u64, buf: u64, len: u64) -> i64 {
    let text = match op {
        0 => crate::block::list_text(),
        1 => match crate::block::health_text(index as usize) {
            Some(t) => t,
            None => return E_NOT_FOUND,
        },
        _ => return E_INVALID,
    };
    put_text(buf, len, &text).map_or_else(|e| e, |n| n as i64)
}

/// The sound card (P6-TUF-24): see `SYS_AUDIO`.
fn audio(op: u64, a2: u64, a3: u64) -> i64 {
    use crate::drivers::hda::{HDA, turn_on};
    match op {
        0 => {
            let text = match HDA.lock().as_ref() {
                Some(h) => h.describe(),
                None if crate::pci::find_all(0x04, 0x03, 0x00).is_empty() => alloc::string::String::from("sunet: nu exista placa de sunet HD Audio\n"),
                None => alloc::string::String::from("sunet: placa de sunet e oprita (pornire: sunet porneste)\n"),
            };
            put_text(a2, a3, &text).map_or_else(|e| e, |n| n as i64)
        }
        1 => {
            if a3 > 256 * 1024 || !user_range_ok(a2, a3, false) {
                return if a3 > 256 * 1024 { E_INVALID } else { E_FAULT };
            }
            // SAFETY: the whole range was just checked to be mapped user memory of the current address space.
            let pcm = unsafe { core::slice::from_raw_parts(a2 as *const u8, a3 as usize) };
            let mut done = 0;
            while done < pcm.len() {
                let n = match HDA.lock().as_mut() {
                    Some(h) => h.write(&pcm[done..]),
                    None => return E_NOT_FOUND,
                };
                done += n;
                if done < pcm.len() {
                    if sched::killed() {
                        break;
                    }
                    sched::sleep_ms(10);
                }
            }
            done as i64
        }
        2 => match turn_on() {
            Ok(t) => put_text(a2, a3, &t).map_or_else(|e| e, |n| n as i64),
            Err(e) => {
                crate::warn!("sunet: {}", e);
                let _ = put_text(a2, a3, &e);
                if e.contains("nu pornesc") { E_BUSY } else { E_NOT_FOUND }
            }
        },
        3 => match HDA.lock().as_mut() {
            Some(h) => {
                h.set_volume(a2.min(100) as u8);
                0
            }
            None => E_NOT_FOUND,
        },
        4 => {
            let deadline = crate::time::uptime_ms().unwrap_or(0) + 5000;
            loop {
                match HDA.lock().as_mut() {
                    Some(h) => {
                        h.update();
                        if h.pending() == 0 {
                            return 0;
                        }
                    }
                    None => return E_NOT_FOUND,
                }
                if sched::killed() || crate::time::uptime_ms().unwrap_or(0) > deadline {
                    return 0;
                }
                sched::sleep_ms(10);
            }
        }
        5 => match HDA.lock().as_mut() {
            Some(h) => {
                h.stop();
                0
            }
            None => E_NOT_FOUND,
        },
        6 => match HDA.lock().as_mut() {
            Some(h) => {
                h.update();
                h.pending() as i64
            }
            None => E_NOT_FOUND,
        },
        // P6-TUF-61: recording (the microphone): system programs only, never an installed module.
        7..=9 if crate::proc::with_rights(|r| r.is_installed_app()).unwrap_or(false) => {
            crate::warn!("drepturi: {}: inregistrarea e doar pentru programele sistemului", crate::proc::current_name());
            E_DENIED
        }
        7 => match HDA.lock().as_mut() {
            Some(h) => match h.record_start() {
                Ok(()) => {
                    crate::info!("sunet: inregistrare pornita de {}", crate::proc::current_name());
                    0
                }
                Err(e) => {
                    crate::warn!("sunet: {}", e);
                    if h.recording { E_BUSY } else { E_NOT_FOUND }
                }
            },
            None => E_NOT_FOUND,
        },
        8 => {
            if a3 > 256 * 1024 || !user_range_ok(a2, a3, true) {
                return if a3 > 256 * 1024 { E_INVALID } else { E_FAULT };
            }
            // SAFETY: the whole range was just checked to be writable user memory of the current address space.
            let out = unsafe { core::slice::from_raw_parts_mut(a2 as *mut u8, a3 as usize) };
            match HDA.lock().as_mut() {
                Some(h) if h.recording => h.record_read(out) as i64,
                Some(_) => E_INVALID,
                None => E_NOT_FOUND,
            }
        }
        9 => match HDA.lock().as_mut() {
            Some(h) => {
                let was = h.recording;
                h.record_stop();
                if was {
                    crate::info!("sunet: inregistrare oprita ({} octeti, {} depasiri)", h.captured, h.overruns);
                }
                0
            }
            None => E_NOT_FOUND,
        },
        _ => E_INVALID,
    }
}

/// Copies a path the program passed as (address, length) into the kernel.
fn user_path(ptr: u64, len: u64) -> Result<alloc::string::String, i64> {
    if len == 0 || len > PATH_MAX {
        return Err(E_INVALID);
    }
    if !user_range_ok(ptr, len, false) {
        return Err(E_FAULT);
    }
    // SAFETY: the range was just checked to be mapped user memory of the current address space.
    let bytes = unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) };
    core::str::from_utf8(bytes).map(alloc::string::String::from).map_err(|_| E_INVALID)
}

/// open(path, path_len): opens a file for reading; returns its descriptor.
fn open(ptr: u64, len: u64) -> i64 {
    let path = match user_path(ptr, len) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if let Err(e) = path_allowed(&path, crate::proc::rights::R_READ) {
        return e;
    }
    let path = match crate::fs::kind(&path) {
        Ok(crate::fs::Kind::File) => path,
        Ok(crate::fs::Kind::Dir) => return E_IS_DIR,
        // P6-TUF-28: a secret that lives only in the open vault (the program asked for it: `path_allowed` above).
        Err(crate::fs::FsError::NotFound) if vault_secret(&path).is_some() => alloc::format!("seif:{}", path),
        Err(e) => return fs_error(e),
    };
    match crate::proc::add_file(crate::proc::OpenFile { path, offset: 0, socket: None }) {
        Some(fd) => fd as i64,
        None => E_TOO_MANY,
    }
}

/// read(fd, buf, len): reads from the current position; returns the bytes read (0 = end of file).
fn read(fd: u64, buf: u64, len: u64) -> i64 {
    // P6-29: up to 1 MiB per call (was 64 KiB): a 105 MiB model is read in ~100 calls instead of ~1700.
    let len = len.min(1024 * 1024);
    if !user_range_ok(buf, len, true) {
        return E_FAULT;
    }
    let Some(index) = (fd as usize).checked_sub(crate::proc::FIRST_FD) else { return E_BAD_FD };
    match net::socket_of(fd) {
        Some(crate::proc::Socket::Tcp(id)) => {
            let mut data = alloc::vec![0u8; len as usize];
            let n = net::tcp_read(id, &mut data);
            if n > 0 {
                // SAFETY: [buf, buf + len) was checked to be writable user memory; n <= len.
                unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), buf as *mut u8, n as usize) };
            }
            return n;
        }
        Some(crate::proc::Socket::Udp(_)) => return E_INVALID, // datagrams: udp_recv
        None => {}
    }
    let Some(Some((path, offset))) =
        crate::proc::with_files(|f| f.get(index).and_then(|o| o.as_ref()).map(|o| (o.path.clone(), o.offset)))
    else {
        return E_BAD_FD;
    };
    // Read into a kernel buffer first, so no file-system lock is held while touching user memory.
    let mut data = alloc::vec![0u8; len as usize];
    let n = if let Some(secret) = path.strip_prefix("seif:") {
        // P6-TUF-28: from the vault; closed meanwhile = the secret is gone.
        let Some(mut value) = vault_secret(secret) else { return E_SEIF_CLOSED };
        let from = (offset as usize).min(value.len());
        let n = (value.len() - from).min(data.len());
        data[..n].copy_from_slice(&value[from..from + n]);
        value.fill(0);
        n
    } else {
        match crate::fs::read(&path, offset, &mut data) {
            Ok(n) => n,
            Err(e) => return fs_error(e),
        }
    };
    // SAFETY: [buf, buf + len) was checked to be writable user memory of the current address space; n <= len.
    unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), buf as *mut u8, n) };
    crate::proc::with_files(|f| {
        if let Some(Some(o)) = f.get_mut(index) {
            o.offset += n as u64;
        }
    });
    n as i64
}

/// The path and position of an open file descriptor (not a socket, not the console).
fn file_of(fd: u64) -> Result<(usize, alloc::string::String, u64), i64> {
    let Some(index) = (fd as usize).checked_sub(crate::proc::FIRST_FD) else { return Err(E_INVALID) };
    match crate::proc::with_files(|f| f.get(index).and_then(|o| o.as_ref()).map(|o| (o.path.clone(), o.offset, o.socket.is_some()))) {
        Some(Some((_, _, true))) => Err(E_INVALID),
        Some(Some((path, offset, false))) => Ok((index, path, offset)),
        _ => Err(E_BAD_FD),
    }
}

/// seek(fd, offset, whence): see SYS_SEEK.
fn seek(fd: u64, offset: i64, whence: u64) -> i64 {
    let (index, path, now) = match file_of(fd) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let base: i64 = match whence {
        0 => 0,
        1 => now as i64,
        2 if path.starts_with("seif:") => return E_INVALID,
        2 => match crate::fs::size(&path) {
            Ok(n) => n as i64,
            Err(e) => return fs_error(e),
        },
        _ => return E_INVALID,
    };
    let Some(to) = base.checked_add(offset).filter(|&p| p >= 0) else { return E_INVALID };
    crate::proc::with_files(|f| {
        if let Some(Some(o)) = f.get_mut(index) {
            o.offset = to as u64;
        }
    });
    to
}

/// truncate(fd, len): see SYS_TRUNCATE.
fn truncate(fd: u64, len: u64) -> i64 {
    let (_, path, _) = match file_of(fd) {
        Ok(f) => f,
        Err(e) => return e,
    };
    if len > i64::MAX as u64 || path.starts_with("seif:") {
        return E_INVALID;
    }
    if let Err(e) = path_allowed(&path, crate::proc::rights::R_WRITE) {
        return e;
    }
    crate::fs::truncate(&path, len).map_or_else(fs_error, |()| 0)
}

/// close(fd)
fn close(fd: u64) -> i64 {
    let Some(index) = (fd as usize).checked_sub(crate::proc::FIRST_FD) else { return E_BAD_FD };
    match crate::proc::with_files(|f| f.get_mut(index).and_then(|o| o.take())) {
        Some(Some(_)) => 0,
        _ => E_BAD_FD,
    }
}

/// stat(path, path_len): the size of a file in bytes (a directory gives E_IS_DIR).
/// P6-TUF-14: (total, free) bytes of the volume holding the path, into 16 bytes at `buf`; returns 16.
fn fs_space(ptr: u64, len: u64, buf: u64) -> i64 {
    let path = match user_path(ptr, len) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if let Err(e) = path_allowed(&path, crate::proc::rights::R_READ) {
        return e;
    }
    let (total, free) = match crate::fs::space(&path) {
        Ok(Some(s)) => s,
        Ok(None) => return E_INVALID,
        Err(e) => return fs_error(e),
    };
    if !user_range_ok(buf, 16, true) {
        return E_FAULT;
    }
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&total.to_le_bytes());
    out[8..].copy_from_slice(&free.to_le_bytes());
    // SAFETY: the range was checked to be writable user memory of this program.
    unsafe { core::ptr::copy_nonoverlapping(out.as_ptr(), buf as *mut u8, 16) };
    16
}

fn stat(ptr: u64, len: u64) -> i64 {
    let path = match user_path(ptr, len) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if let Err(e) = path_allowed(&path, crate::proc::rights::R_READ) {
        return e;
    }
    match crate::fs::kind(&path) {
        Ok(crate::fs::Kind::Dir) => E_IS_DIR,
        Ok(crate::fs::Kind::File) => crate::fs::size(&path).map(|s| s as i64).unwrap_or_else(fs_error),
        Err(crate::fs::FsError::NotFound) if vault_secret(&path).is_some() => vault_secret(&path).map_or(0, |v| v.len() as i64),
        Err(e) => fs_error(e),
    }
}

/// P6-TUF-28: the value of a secret file that is in the open vault (`path` as the program wrote it).
fn vault_secret(path: &str) -> Option<alloc::vec::Vec<u8>> {
    let canon = crate::proc::rights::canonical(path)?;
    if !crate::proc::rights::is_secret(&canon) {
        return None;
    }
    crate::seif::get(&canon)
}

/// SYS_SEIF (P6-TUF-28).
fn seif(op: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> i64 {
    use crate::seif::{self, Error};
    if op == 0 {
        return seif::status() as i64;
    }
    if !crate::proc::with_rights(|r| r.unrestricted()).unwrap_or(true) {
        crate::warn!("drepturi: {}: seiful e doar pentru programele sistemului", crate::proc::current_name());
        return E_DENIED;
    }
    let bytes = |ptr: u64, len: u64| -> Result<alloc::vec::Vec<u8>, i64> {
        if len > 64 * 1024 || !user_range_ok(ptr, len, false) {
            return Err(E_FAULT);
        }
        // SAFETY: the range was checked to be readable user memory of this program.
        Ok(unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) }.to_vec())
    };
    let err = |e: Error| match e {
        Error::None => E_NOT_FOUND,
        Error::Damaged => E_SEIF_DAMAGED,
        Error::WrongPassword => E_SEIF_PASSWORD,
        Error::AlreadyExists => E_EXISTS,
        Error::Closed => E_SEIF_CLOSED,
        Error::TooBig => E_NO_MEMORY,
        Error::Guest => E_DENIED,
        Error::Fs(e) => fs_error(e),
    };
    let r = match op {
        1 | 3 | 6 => {
            let mut password = match bytes(a1, a2) {
                Ok(p) => p,
                Err(e) => return e,
            };
            let r = match op {
                1 => seif::open(&password).map(|n| n as i64),
                3 => {
                    let mut params = seif::DEFAULT;
                    if a3 != 0 {
                        params.m = a3.clamp(8, 1024 * 1024) as u32;
                    }
                    let place = if crate::fs::kind("/usb") == Ok(crate::fs::Kind::Dir) { seif::PLACES[0] } else { seif::PLACES[1] };
                    seif::create(place, &password, params).map(|_| 0)
                }
                _ => seif::change_password(&password).map(|_| 0),
            };
            password.fill(0);
            r
        }
        2 => {
            seif::close();
            Ok(0)
        }
        4 => {
            let (name, mut value) = match (bytes(a1, a2), bytes(a3, a4)) {
                (Ok(n), Ok(v)) => (n, v),
                _ => return E_FAULT,
            };
            let name = alloc::string::String::from_utf8_lossy(&name).into_owned();
            let ok = crate::proc::rights::canonical(&name).is_some_and(|c| crate::proc::rights::is_secret(&c));
            let r = if ok { seif::put(&crate::proc::rights::canonical(&name).unwrap(), &value).map(|_| 0) } else { return E_INVALID };
            value.fill(0);
            r
        }
        5 => match seif::names() {
            Ok(list) => {
                let text = list.join("\n");
                if text.len() as u64 > a2 || !user_range_ok(a1, text.len() as u64, true) {
                    return E_INVALID;
                }
                // SAFETY: the range was checked to be writable user memory of this program.
                unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), a1 as *mut u8, text.len()) };
                Ok(text.len() as i64)
            }
            Err(e) => Err(e),
        },
        // Close by itself after `a1` minutes without use (0 = never); returns the minutes set before.
        8 => {
            let before = seif::idle_ms() / 60_000;
            seif::set_idle_ms(a1.min(7 * 24 * 60) * 60_000);
            Ok(before as i64)
        }
        7 => match bytes(a1, a2) {
            Ok(n) => {
                let name = alloc::string::String::from_utf8_lossy(&n).into_owned();
                seif::remove(&crate::proc::rights::canonical(&name).unwrap_or_default()).map(|g| g as i64)
            }
            Err(e) => return e,
        },
        _ => return E_INVALID,
    };
    r.unwrap_or_else(err)
}

/// spawn(path, length, arg, arg_length) -> id of the new program. Its arguments are its path and, if
/// `arg_length` > 0, the text `arg`.
fn spawn(ptr: u64, len: u64, arg: u64, arg_len: u64) -> i64 {
    let path = match user_path(ptr, len) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let arg = if arg_len == 0 {
        None
    } else {
        match user_path(arg, arg_len) {
            Ok(a) => Some(a),
            Err(e) => return e,
        }
    };
    if let Err(e) = path_allowed(&path, crate::proc::rights::R_READ) {
        return e;
    }
    let args: alloc::vec::Vec<&str> = core::iter::once(path.as_str()).chain(arg.as_deref()).collect();
    match crate::proc::spawn_path(&path, &args) {
        Ok(id) => id as i64,
        Err(crate::proc::SpawnError::NotFound(e)) => fs_error(e),
        Err(_) => E_INVALID,
    }
}

/// list(path, length, buf, buf_len): the names in a directory, one per line ('/' after directories),
/// as many whole lines as fit in `buf`. Returns the number of bytes written.
fn list(ptr: u64, len: u64, buf: u64, buf_len: u64) -> i64 {
    let path = match user_path(ptr, len) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if !user_range_ok(buf, buf_len, true) {
        return E_FAULT;
    }
    if let Err(e) = path_allowed(&path, crate::proc::rights::R_READ) {
        return e;
    }
    let mut entries = match crate::fs::list(&path) {
        Ok(e) => e,
        Err(e) => return fs_error(e),
    };
    // Secrets not asked for, and paths outside the visible ones, are left out of the list (P6-23).
    crate::proc::with_rights(|r| entries.retain(|(name, _)| r.visible_entry(&path, name)));
    // SAFETY: the range was checked to be writable user memory of this program.
    let out = unsafe { core::slice::from_raw_parts_mut(buf as *mut u8, buf_len as usize) };
    let mut n = 0;
    for (name, kind) in entries {
        let dir = kind == crate::fs::Kind::Dir;
        let need = name.len() + dir as usize + 1;
        if n + need > out.len() {
            break;
        }
        out[n..n + name.len()].copy_from_slice(name.as_bytes());
        n += name.len();
        if dir {
            out[n] = b'/';
            n += 1;
        }
        out[n] = b'\n';
        n += 1;
    }
    n as i64
}

/// time() -> date and time from the computer's clock: year << 40 | month << 32 | day << 24 | hour << 16 |
/// minute << 8 | second.
fn time() -> i64 {
    match crate::drivers::rtc::now() {
        Some(t) => ((t.year as i64) << 40)
            | ((t.month as i64) << 32)
            | ((t.day as i64) << 24)
            | ((t.hour as i64) << 16)
            | ((t.minute as i64) << 8)
            | t.second as i64,
        None => E_NOT_FOUND,
    }
}

/// random(buf, len): fills the program's buffer with random bytes (at most 4096); returns len.
fn random(buf: u64, len: u64) -> i64 {
    if len > 4096 {
        return E_INVALID;
    }
    if !user_range_ok(buf, len, true) {
        return E_FAULT;
    }
    // SAFETY: the whole range was just checked to be writable user memory of the current address space.
    let out = unsafe { core::slice::from_raw_parts_mut(buf as *mut u8, len as usize) };
    crate::random::fill(out);
    len as i64
}

/// create(path, length, kind): a new empty file (kind 0) or folder (kind 1).
fn create(ptr: u64, len: u64, kind: u64) -> i64 {
    let path = match user_path(ptr, len) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let kind = match kind {
        0 => crate::fs::Kind::File,
        1 => crate::fs::Kind::Dir,
        _ => return E_INVALID,
    };
    if let Err(e) = path_allowed(&path, crate::proc::rights::R_CREATE) {
        return e;
    }
    crate::fs::create(&path, kind).map_or_else(fs_error, |()| 0)
}

/// rename(from, length, to, length): a file gets a new name on the same disk (P6-08).
fn rename(p1: u64, l1: u64, p2: u64, l2: u64) -> i64 {
    let (from, to) = match (user_path(p1, l1), user_path(p2, l2)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    for p in [&from, &to] {
        if let Err(e) = path_allowed(p, crate::proc::rights::R_CREATE) {
            return e;
        }
    }
    crate::fs::rename(&from, &to).map_or_else(fs_error, |()| 0)
}

/// sync(path, length): what the disk holding `path` still keeps in its cache is written out (P6-08).
fn sync(ptr: u64, len: u64) -> i64 {
    match user_path(ptr, len) {
        Ok(path) => match path_allowed(&path, crate::proc::rights::R_WRITE) {
            Ok(()) => crate::fs::flush(&path).map_or_else(fs_error, |()| 0),
            Err(e) => e,
        },
        Err(e) => e,
    }
}

/// remove(path, length): deletes a file or an empty folder.
fn remove(ptr: u64, len: u64) -> i64 {
    match user_path(ptr, len) {
        Ok(path) => match path_allowed(&path, crate::proc::rights::R_CREATE) {
            Ok(()) => crate::fs::remove(&path).map_or_else(fs_error, |()| 0),
            Err(e) => e,
        },
        Err(e) => e,
    }
}

/// sysinfo(kind, buf, len). Kind 0 = memory and time, 7 u64 values: total memory, used memory, kernel
/// heap used, heap reserved (bytes), uptime (ms), idle processor time (ticks), ticks per second.
/// Kind 1 = running programs, one per line: `id processor_ticks name`. Kind 2 = processors running threads (u64).
/// Returns the bytes written.
fn sysinfo(kind: u64, buf: u64, len: u64) -> i64 {
    use crate::mem::{frame, heap, map::PAGE_SIZE};
    let data: alloc::vec::Vec<u8> = match kind {
        0 => {
            let (heap_used, heap_mapped) = heap::stats();
            let used = frame::used_frames() * PAGE_SIZE;
            let values = [
                used + frame::free_frames() * PAGE_SIZE,
                used,
                heap_used as u64,
                heap_mapped as u64,
                crate::time::uptime_ms().unwrap_or(0),
                sched::cpu_ticks(sched::IDLE).unwrap_or(0),
                crate::arch::x86_64::apic::HZ,
            ];
            values.iter().flat_map(|v| v.to_le_bytes()).collect()
        }
        1 => {
            let mut text = alloc::string::String::new();
            for (id, name) in crate::proc::list() {
                text.push_str(&alloc::format!("{} {} {}\n", id, sched::cpu_ticks(id).unwrap_or(0), name));
            }
            text.into_bytes()
        }
        // P6-19: processors that run threads (1 until `cpu porneste`, or all of them in SMP test builds).
        2 => sched::running_cpus().to_le_bytes().to_vec(),
        // P6-TUF-05: the kernel log (the same lines as the shell's `log`), the newest that fit in `len`, whole lines.
        3 => {
            let mut text = alloc::string::String::new();
            for l in crate::log::recent() {
                text.push_str(&l);
                text.push('\n');
            }
            let mut bytes = text.into_bytes();
            if bytes.len() as u64 > len {
                let cut = bytes.len() - len as usize;
                let start = bytes[cut..].iter().position(|&c| c == b'\n').map_or(bytes.len(), |i| cut + i + 1);
                bytes.drain(..start);
            }
            bytes
        }
        // P6-TUF-06: the "Despre sistem" facts, `key: value` lines (no serial numbers, no addresses).
        4 => {
            let mut text = alloc::string::String::new();
            for l in crate::hw::despre::lines() {
                text.push_str(&l);
                text.push('\n');
            }
            text.into_bytes()
        }
        // P6-TUF-07: `running<TAB>on the stick` when a new version waits for a restart, nothing otherwise.
        5 => match crate::versiune::restart_needed() {
            Some((running, now)) => alloc::format!("{}\t{}", running, now).into_bytes(),
            None => alloc::vec::Vec::new(),
        },
        // P6-TUF-11: the crashes since boot (`cadere::summary`).
        6 => crate::cadere::summary().into_bytes(),
        // P6-560: the Claude bridge, for the bar: nothing when off, then "1" (calls the relay) or "2" (linked).
        9 => match crate::net::punte::shown() {
            0 => alloc::vec::Vec::new(),
            n => alloc::format!("{}", n).into_bytes(),
        },
        // P6-TUF-54: the device manager lines (`hw::dispozitive`).
        8 => {
            let mut text = alloc::string::String::new();
            for l in crate::hw::dispozitive::lines() {
                text.push_str(&l);
                text.push('\n');
            }
            text.into_bytes()
        }
        // P6-TUF-30: the Privacy page (display only). `prog<TAB>id<TAB>name<TAB>Rights::describe` per running program,
        // then `secret<TAB>path` for every secret file present (only its name, never its content) and
        // `nucleu<TAB>path` for the files only the kernel reads.
        7 => {
            use crate::proc::rights::{HUB_DIRS, KERNEL_ONLY_NAMES, SECRET_DIRS, is_secret_name};
            let mut text = alloc::string::String::new();
            for (id, name, rights) in crate::proc::rights_list() {
                text.push_str(&alloc::format!("prog\t{}\t{}\t{}\n", id, name, rights));
            }
            for dir in SECRET_DIRS {
                // P6-528: from the folder's own list: the mail accounts' passwords have names of their own.
                let mut names: alloc::vec::Vec<alloc::string::String> =
                    crate::fs::list(dir).unwrap_or_default().into_iter().map(|(n, _)| n).filter(|n| is_secret_name(&n.to_ascii_lowercase())).collect();
                names.sort();
                for name in names {
                    text.push_str(&alloc::format!("secret\t{}/{}\n", dir, name));
                }
            }
            for dir in HUB_DIRS {
                for name in KERNEL_ONLY_NAMES {
                    let path = alloc::format!("{}/{}", dir, name);
                    if crate::fs::kind(&path).is_ok() {
                        text.push_str(&alloc::format!("nucleu\t{}\n", path));
                    }
                }
            }
            text.into_bytes()
        }
        _ => return E_INVALID,
    };
    if (data.len() as u64) > len {
        return E_INVALID;
    }
    if !user_range_ok(buf, data.len() as u64, true) {
        return E_FAULT;
    }
    // SAFETY: the range was checked to be writable user memory of this program.
    unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), buf as *mut u8, data.len()) };
    data.len() as i64
}

/// module(op, text, text_len, buf, buf_len): the module manager. Op 0 = list: one line per installed
/// module, `name version running|stopped description`, written to `buf` (returns the bytes written);
/// op 1 = install the package at path `text`; 2 = start, 3 = stop, 4 = remove the module named `text`.
fn module(op: u64, ptr: u64, len: u64, buf: u64, buf_len: u64) -> i64 {
    use crate::modmgr::{self, ModError};
    let err = |e: ModError| match e {
        ModError::Fs(e) => fs_error(e),
        ModError::BadPackage(_) | ModError::Spawn => E_MOD_BAD_PACKAGE,
        ModError::AlreadyInstalled => E_EXISTS,
        ModError::NotInstalled => E_NOT_FOUND,
        ModError::MissingDependency(_) => E_MOD_MISSING_DEPENDENCY,
        ModError::NeededBy(_) => E_MOD_NEEDED,
        ModError::Running => E_MOD_RUNNING,
        ModError::NotRunning => E_MOD_NOT_RUNNING,
        ModError::NoProgram => E_MOD_NO_PROGRAM,
        ModError::NoPrevious => E_NOT_FOUND,
    };
    if op == 0 {
        let list = match modmgr::installed() {
            Ok(l) => l,
            Err(e) => return err(e),
        };
        let mut text = alloc::string::String::new();
        for m in list {
            let state = if modmgr::is_running(&m.name) { "running" } else { "stopped" };
            text.push_str(&alloc::format!("{} {} {} {}\n", m.name, m.version, state, m.description));
        }
        if text.len() as u64 > buf_len {
            return E_INVALID;
        }
        if !user_range_ok(buf, text.len() as u64, true) {
            return E_FAULT;
        }
        // SAFETY: the range was checked to be writable user memory of this program.
        unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), buf as *mut u8, text.len()) };
        return text.len() as i64;
    }
    // P6-TUF-27: 7 = the refusals of the installed apps since boot, 8 = every module's asked and approved rights.
    if op == 7 || op == 8 {
        let text = if op == 7 {
            crate::proc::rights::refusals_text()
        } else {
            match modmgr::rights_table() {
                Ok(t) => t,
                Err(e) => return err(e),
            }
        };
        let n = text.len().min(buf_len as usize);
        if !user_range_ok(buf, n as u64, true) {
            return E_FAULT;
        }
        // SAFETY: the range was checked to be writable user memory of this program.
        unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), buf as *mut u8, n) };
        return n as i64;
    }
    let arg = match user_path(ptr, len) {
        Ok(a) => a,
        Err(e) => return e,
    };
    // P6-TUF-73: 11 = the version kept from before the last update of module `arg` (E_NOT_FOUND = none).
    if op == 11 {
        let Some(m) = modmgr::previous(&arg) else { return E_NOT_FOUND };
        let n = m.version.len().min(buf_len as usize);
        if !user_range_ok(buf, n as u64, true) {
            return E_FAULT;
        }
        // SAFETY: the range was checked to be writable user memory of this program.
        unsafe { core::ptr::copy_nonoverlapping(m.version.as_ptr(), buf as *mut u8, n) };
        return n as i64;
    }
    let r = match op {
        1 => modmgr::install(&arg).map(|_| ()),
        // P6-TUF-73: 10 = back to the version from before the last update (and forward again).
        10 => modmgr::rollback(&arg).map(|_| ()),
        // 9: takes back a right: "<name> <right>", or "<name>" for all of them.
        9 => match arg.split_once(' ') {
            Some((name, right)) => modmgr::revoke(name, Some(right)).map(|_| ()),
            None => modmgr::revoke(&arg, None).map(|_| ()),
        },
        2 => modmgr::start(&arg).map(|_| ()),
        3 => modmgr::stop(&arg),
        4 => modmgr::remove(&arg),
        5 => modmgr::upgrade(&arg).map(|_| ()),
        6 => modmgr::approve(&arg).map(|_| ()),
        _ => return E_INVALID,
    };
    r.map_or_else(err, |()| 0)
}

/// term_read(id, buf, len): output of terminal `id` waiting to be shown (0 = nothing new);
/// E_NOT_FOUND once its shell has ended and everything was read.
fn term_read(id: u64, buf: u64, len: u64) -> i64 {
    let len = len.min(16 * 1024);
    if !user_range_ok(buf, len, true) {
        return E_FAULT;
    }
    let mut data = alloc::vec![0u8; len as usize];
    match crate::term::read_output(sched::current_id(), id, &mut data) {
        Some(n) => {
            // SAFETY: the range was checked to be writable user memory of this program; n <= len.
            unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), buf as *mut u8, n) };
            n as i64
        }
        None => E_NOT_FOUND,
    }
}

/// futex(addr, op, value, ms): see SYS_FUTEX.
fn futex(addr: u64, op: u64, value: u64, ms: u64) -> i64 {
    if op > 1 || addr % 4 != 0 || value > u32::MAX as u64 {
        return E_INVALID;
    }
    if !user_range_ok(addr, 4, false) {
        return E_FAULT;
    }
    // The word stays where it is during the call: `mem_unmap` is refused while the program has other threads, and the
    // program's memory is freed only after all its threads ended.
    let Some(word) = paging::translate(addr) else { return E_FAULT };
    if op == 1 {
        return sched::futex_wake(word, value as usize) as i64;
    }
    match sched::futex_wait(word, value as u32, ms) {
        sched::FutexWait::Woken => 0,
        sched::FutexWait::Changed => 1,
        sched::FutexWait::TimedOut => net::E_TIMEOUT,
    }
}

/// clip(op, buf, len): see SYS_CLIP.
fn clip(op: u64, buf: u64, len: u64) -> i64 {
    match op {
        0 => {
            if len > crate::ui::clip::MAX as u64 {
                return E_INVALID;
            }
            if len == 0 {
                return if crate::ui::clip::set(&[]).is_ok() { 0 } else { E_INVALID };
            }
            if !user_range_ok(buf, len, false) {
                return E_FAULT;
            }
            // SAFETY: the range was just checked to be mapped user memory of the current address space.
            let bytes = unsafe { core::slice::from_raw_parts(buf as *const u8, len as usize) };
            match crate::ui::clip::set(bytes) {
                Ok(()) => 0,
                Err(_) => E_INVALID,
            }
        }
        1 => {
            let text = crate::ui::clip::get();
            let n = (text.len() as u64).min(len);
            if n > 0 {
                if !user_range_ok(buf, n, true) {
                    return E_FAULT;
                }
                // SAFETY: the range was checked to be writable user memory of this program; n <= text.len().
                unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), buf as *mut u8, n as usize) };
            }
            text.len() as i64
        }
        2 => crate::ui::clip::sets() as i64,
        _ => E_INVALID,
    }
}

/// Largest region one `mem_map` call may ask for (64 GiB; the free memory is the real limit).
const MEM_MAP_MAX: u64 = 64 << 30;

/// `mem_map(len)` (K6-03): a new zero-filled memory region; returns its address, or `E_INVALID` / `E_NO_MEMORY`.
fn mem_map(len: u64) -> i64 {
    if len == 0 || len > MEM_MAP_MAX {
        return E_INVALID;
    }
    match crate::proc::map_region(len) {
        Ok(m) => {
            if len >= crate::mem::paging::HUGE_PAGE {
                crate::info!(
                    "mem_map: {} KiB la {:#x} ({} pagini de 2 MiB, {} de 4 KiB)",
                    len.div_ceil(1024),
                    m.addr,
                    m.huge_pages,
                    m.small_pages
                );
            }
            m.addr as i64
        }
        Err(_) => E_NO_MEMORY,
    }
}
