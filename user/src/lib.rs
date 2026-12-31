//! Runtime for Cyber Universe OS user programs: system call wrappers, `print!`, the entry point
//! and the panic handler. Every program starts with `cyber_user::entry!(main);`.

#![no_std]

use core::arch::asm;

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
pub const SYS_READ_LINE: u64 = 44;
/// P6-99 (C-148 point 2): the answer to a question of the check after the board (`gpu_kronos` with `verificare os`).
pub const SYS_GPU_KRONOS_LOGITS: u64 = 45;
pub const SYS_CRASH: u64 = 46;
pub const SYS_FS_SPACE: u64 = 47;
pub const SYS_SCREEN_CAPTURE: u64 = 48;
pub const SYS_AUDIO: u64 = 49;
/// P6-TUF-29: disks(op, index, buf, len): op 0 = disk and partition list as text, op 1 = health of disk `index`.
pub const SYS_DISKS: u64 = 50;
pub const SYS_SEIF: u64 = 51;
/// P6-TUF-48: the window frames' theme (1 light, 0 dark).
pub const SYS_UI_THEME: u64 = 52;
/// P6-TUF-86: position in an open file, and its length.
pub const SYS_SEEK: u64 = 55;
pub const SYS_TRUNCATE: u64 = 56;
/// P6-462: the system's copy memory (Ctrl+C / Ctrl+V; UTF-8, at most 64 KiB, only in RAM).
pub const SYS_CLIP: u64 = 57;
/// P6-494: waiting on a `u32` (see the module `futex`).
pub const SYS_FUTEX: u64 = 58;
/// P6-696: the open windows for the desktop's bar (`taskbar`).
pub const SYS_TASKBAR: u64 = 59;

/// P6-62 step 3 (`kronos --gpu`): the request text (`placa`|`sim`, model path, n, ids separated by commas, one per
/// line) runs at the end of the window chain; the answer (`ok 1,2,3` or `eroare ...`, then the chain's lines) goes to
/// `buf`. Returns the bytes written or a negative error.
pub fn gpu_kronos(req: &str, buf: &mut [u8]) -> i64 {
    syscall4(SYS_GPU_KRONOS, req.as_ptr() as u64, req.len() as u64, buf.as_mut_ptr() as u64, buf.len() as u64)
}
/// P6-99: the fast engine's logits at `pos` (empty = could not compute them); `buf` gets the next question or the end.
pub fn gpu_kronos_logits(pos: usize, logits: &[f32], buf: &mut [u8]) -> i64 {
    syscall5(
        SYS_GPU_KRONOS_LOGITS,
        pos as u64,
        logits.as_ptr() as u64,
        logits.len() as u64,
        buf.as_mut_ptr() as u64,
        buf.len() as u64,
    )
}
/// Error: outside this program's promises or rights (P6-23).
pub const E_DENIED: i64 = -24;
pub const E_SEIF_DAMAGED: i64 = -25;
pub const E_SEIF_PASSWORD: i64 = -26;
pub const E_SEIF_CLOSED: i64 = -27;

/// Permissions (P6-23, kernel/src/proc/rights.rs): a program can only narrow what it may do.
pub mod rights {
    use super::{SYS_PROMISE, SYS_SECRET, SYS_UNVEIL, syscall3};
    pub const STDIO: u64 = 1 << 0;
    pub const RPATH: u64 = 1 << 1;
    pub const WPATH: u64 = 1 << 2;
    pub const INET: u64 = 1 << 3;
    pub const PROC: u64 = 1 << 4;
    pub const UI: u64 = 1 << 5;
    pub const MODULE: u64 = 1 << 6;
    pub const AUDIO: u64 = 1 << 7;
    pub const READ: u8 = 1;
    pub const WRITE: u8 = 2;
    pub const CREATE: u8 = 4;
    /// Keeps only the groups in `mask` (they can never come back); returns the mask now in force.
    pub fn promise(mask: u64) -> i64 {
        syscall3(SYS_PROMISE, mask, 0, 0)
    }
    /// From now on only the listed paths are visible (with these rights). 0 or `E_DENIED`.
    pub fn unveil(path: &str, rights: u8) -> i64 {
        syscall3(SYS_UNVEIL, path.as_ptr() as u64, path.len() as u64, rights as u64)
    }
    /// Closes the list of visible paths for good.
    pub fn unveil_close() -> i64 {
        syscall3(SYS_UNVEIL, 0, 0, 0)
    }
    /// Asks for one secret file (`/usb/claude.key`, `/usb/github.token`); other programs do not see it.
    pub fn ask_secret(path: &str) -> i64 {
        syscall3(SYS_SECRET, 1, path.as_ptr() as u64, path.len() as u64)
    }
    /// Gives up every secret for the rest of the program's life.
    pub fn drop_secrets() -> i64 {
        syscall3(SYS_SECRET, 0, 0, 0)
    }
}

/// A shell running for this program (see kernel/src/term.rs).
pub mod term {
    use super::{SYS_TERM_OPEN, SYS_TERM_READ, SYS_TERM_WRITE, syscall3};
    /// Starts a shell for this program; returns its terminal id.
    pub fn open() -> i64 {
        syscall3(SYS_TERM_OPEN, 0, 0, 0)
    }
    /// Output waiting to be shown (0 = nothing new; negative once the shell has ended).
    pub fn read(id: i64, buf: &mut [u8]) -> i64 {
        syscall3(SYS_TERM_READ, id as u64, buf.as_mut_ptr() as u64, buf.len() as u64)
    }
    /// Keys typed in the window ('\n' = Enter, '\u{8}' = Backspace).
    pub fn write(id: i64, text: &str) -> i64 {
        syscall3(SYS_TERM_WRITE, id as u64, text.as_ptr() as u64, text.len() as u64)
    }
}

pub mod acasa; // P6-TUF-81: where your files live, the guest mode
pub mod gfx;
pub mod heap;
pub mod https;
pub mod net;
pub mod opener;
pub mod settings;
pub mod tema;
pub mod text;

/// Negative results of system calls.
pub const E_INVALID: i64 = -1;
pub const E_NOT_FOUND: i64 = -3;
pub const E_IS_DIR: i64 = -4;

/// Short text for an error result.
pub fn error_text(e: i64) -> &'static str {
    match e {
        -1 => "argument invalid",
        -2 => "adresa invalida",
        E_NOT_FOUND => "nu exista",
        E_IS_DIR => "e director",
        -5 => "descriptor inchis",
        -6 => "prea multe fisiere deschise",
        -7 => "exista deja",
        -8 => "discul nu e marcat pentru scriere",
        -9 => "directorul nu e gol",
        -10 => "nu mai e loc pe disc",
        -11 => "lipseste un modul necesar",
        -12 => "alt modul are nevoie de el",
        -13 => "modulul merge; opreste-l intai",
        -14 => "modulul nu merge",
        -15 => "pachet stricat",
        -16 => "modulul nu are program",
        -17 => "nu a raspuns la timp",
        -18 => "conexiune refuzata sau intrerupta",
        -19 => "reteaua nu are adresa",
        -20 => "conexiune inchisa",
        -21 => "numele nu exista",
        -22 => "memorie insuficienta",
        -23 => "alte fire ale programului ruleaza",
        -24 => "nepermis (in afara promisiunilor sau drepturilor programului)",
        -25 => "seiful e stricat sau nu e un seif",
        -26 => "parola nu deschide seiful",
        -27 => "seiful e inchis",
        -28 => "fisierul de setari e prea mare pentru acest program",
        _ => "eroare",
    }
}

/// Raw system call with up to three arguments (see kernel/src/syscall/README.md).
#[inline(always)]
pub fn syscall3(nr: u64, a1: u64, a2: u64, a3: u64) -> i64 {
    let ret: i64;
    // SAFETY: `syscall` enters the kernel, which checks every argument; only rax, rcx and r11 change.
    unsafe {
        asm!("syscall", inlateout("rax") nr as i64 => ret, in("rdi") a1, in("rsi") a2, in("rdx") a3,
             lateout("rcx") _, lateout("r11") _, options(nostack))
    }
    ret
}

/// Raw system call with four arguments (the fourth goes in r10).
#[inline(always)]
pub fn syscall4(nr: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> i64 {
    let ret: i64;
    // SAFETY: as in `syscall3`.
    unsafe {
        asm!("syscall", inlateout("rax") nr as i64 => ret, in("rdi") a1, in("rsi") a2, in("rdx") a3, in("r10") a4,
             lateout("rcx") _, lateout("r11") _, options(nostack))
    }
    ret
}

/// Raw system call with five arguments (the fourth in r10, the fifth in r8).
#[inline(always)]
pub fn syscall5(nr: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64) -> i64 {
    let ret: i64;
    // SAFETY: as in `syscall3`.
    unsafe {
        asm!("syscall", inlateout("rax") nr as i64 => ret, in("rdi") a1, in("rsi") a2, in("rdx") a3, in("r10") a4,
             in("r8") a5, lateout("rcx") _, lateout("r11") _, options(nostack))
    }
    ret
}

/// The module manager (see kernel/src/syscall/README.md, call 21).
pub mod modules {
    use super::{SYS_MODULE, syscall5};

    /// Installed modules, one per line: `name version running|stopped description`.
    pub fn list(buf: &mut [u8]) -> i64 {
        syscall5(SYS_MODULE, 0, 0, 0, buf.as_mut_ptr() as u64, buf.len() as u64)
    }
    fn op(code: u64, text: &str) -> i64 {
        syscall5(SYS_MODULE, code, text.as_ptr() as u64, text.len() as u64, 0, 0)
    }
    /// Installs the package (.cum) at `path`.
    pub fn install(path: &str) -> i64 {
        op(1, path)
    }
    pub fn start(name: &str) -> i64 {
        op(2, name)
    }
    pub fn stop(name: &str) -> i64 {
        op(3, name)
    }
    pub fn remove(name: &str) -> i64 {
        op(4, name)
    }
    /// P6-TUF-26: replaces an installed module with the newer package at `path`, keeping its `date/` folder.
    pub fn upgrade(path: &str) -> i64 {
        op(5, path)
    }
    /// P6-TUF-73: back to the version kept from before the last update (the current one is kept in its place).
    pub fn rollback(name: &str) -> i64 {
        op(10, name)
    }
    /// P6-TUF-73: the version kept from before the last update of `name` (bytes written; E_NOT_FOUND = none).
    pub fn previous(name: &str, buf: &mut [u8]) -> i64 {
        syscall5(SYS_MODULE, 11, name.as_ptr() as u64, name.len() as u64, buf.as_mut_ptr() as u64, buf.len() as u64)
    }
    /// P6-TUF-27: approves the rights the installed module asks for (after Adrian's yes).
    pub fn approve(name: &str) -> i64 {
        op(6, name)
    }
    /// P6-TUF-27: the installed apps' refusals since boot: the count, then `module<TAB>what<TAB>seconds` lines.
    pub fn refusals(buf: &mut [u8]) -> i64 {
        syscall5(SYS_MODULE, 7, 0, 0, buf.as_mut_ptr() as u64, buf.len() as u64)
    }
    /// P6-TUF-27: `name<TAB>asked,...<TAB>approved,...` for every installed module.
    pub fn rights_table(buf: &mut [u8]) -> i64 {
        syscall5(SYS_MODULE, 8, 0, 0, buf.as_mut_ptr() as u64, buf.len() as u64)
    }
    /// P6-TUF-27: takes back one approved right (`Some`) or all of them.
    pub fn revoke(name: &str, right: Option<&str>) -> i64 {
        let mut b = [0u8; 256];
        let mut n = name.len().min(256);
        b[..n].copy_from_slice(&name.as_bytes()[..n]);
        if let Some(r) = right {
            let m = (r.len() + 1).min(256 - n);
            if m > 0 {
                b[n] = b' ';
                b[n + 1..n + m].copy_from_slice(&r.as_bytes()[..m - 1]);
                n += m;
            }
        }
        syscall5(SYS_MODULE, 9, b.as_ptr() as u64, n as u64, 0, 0)
    }
}

/// Starts the program at `path`. Returns its id or a negative error.
/// One line typed at the keyboard (or in the terminal window the program runs in), echoed while typed (P6-65):
/// its length in `buf` (UTF-8, without Enter), or a negative error (the window closed). At most 4 KiB.
pub fn read_line(buf: &mut [u8]) -> i64 {
    syscall3(SYS_READ_LINE, buf.as_mut_ptr() as u64, buf.len().min(4096) as u64, 0)
}

pub fn spawn(path: &str) -> i64 {
    syscall4(SYS_SPAWN, path.as_ptr() as u64, path.len() as u64, 0, 0)
}

/// Starts the program at `path` with one argument (e.g. the file to open).
pub fn spawn_with(path: &str, arg: &str) -> i64 {
    syscall4(SYS_SPAWN, path.as_ptr() as u64, path.len() as u64, arg.as_ptr() as u64, arg.len() as u64)
}

/// Waits for the program `id` to end and returns its exit code (negative error if there is no such program).
pub fn wait(id: i64) -> i64 {
    syscall3(SYS_WAIT, id as u64, 0, 0)
}

/// Writes the names in directory `path` into `buf`, one per line ('/' after directories).
/// Returns the bytes written or a negative error.
pub fn list(path: &str, buf: &mut [u8]) -> i64 {
    syscall4(SYS_LIST, path.as_ptr() as u64, path.len() as u64, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// Memory and time figures from the kernel.
#[derive(Clone, Copy, Debug, Default)]
pub struct MemInfo {
    pub total: u64,
    pub used: u64,
    pub heap_used: u64,
    pub heap_reserved: u64,
    pub uptime_ms: u64,
    /// Processor time when nothing else had work, in ticks.
    pub idle_ticks: u64,
    pub ticks_per_second: u64,
}

pub fn mem_info() -> Option<MemInfo> {
    let mut v = [0u64; 7];
    let r = syscall3(SYS_SYSINFO, 0, v.as_mut_ptr() as u64, 56);
    (r == 56).then(|| MemInfo {
        total: v[0],
        used: v[1],
        heap_used: v[2],
        heap_reserved: v[3],
        uptime_ms: v[4],
        idle_ticks: v[5],
        ticks_per_second: v[6],
    })
}

/// Processors that run threads now (P6-19); 1 if the kernel does not say.
pub fn cpus() -> u64 {
    let mut v = [0u64; 1];
    let r = syscall3(SYS_SYSINFO, 2, v.as_mut_ptr() as u64, 8);
    if r == 8 && v[0] > 0 { v[0] } else { 1 }
}

/// The running programs, one per line: `id processor_ticks name`. Returns the bytes written to `buf`.
pub fn programs(buf: &mut [u8]) -> i64 {
    syscall3(SYS_SYSINFO, 1, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// The newest kernel log lines (`[  12.345] INFO  module: text`, one per line) that fit in `buf`, whole lines.
/// Returns the bytes written or a negative error.
pub fn kernel_log(buf: &mut [u8]) -> i64 {
    syscall3(SYS_SYSINFO, 3, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// The facts about this computer and the OS (`key: value` lines, no serial numbers or addresses). Returns the bytes
/// written to `buf` or a negative error (P6-TUF-06).
pub fn about(buf: &mut [u8]) -> i64 {
    syscall3(SYS_SYSINFO, 4, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// P6-TUF-07: when a new OS version waits on the stick for a restart, (the running one, the new one), in `buf`.
pub fn restart_needed(buf: &mut [u8]) -> Option<(&str, &str)> {
    let n = syscall3(SYS_SYSINFO, 5, buf.as_mut_ptr() as u64, buf.len() as u64);
    if n <= 0 {
        return None;
    }
    core::str::from_utf8(&buf[..n as usize]).ok()?.split_once('\t')
}

/// P6-560 (C-202): the Claude bridge: 0 = off, 1 = started (it calls the relay), 2 = linked.
pub fn claude_bridge() -> u8 {
    let mut b = [0u8; 4];
    let n = syscall3(SYS_SYSINFO, 9, b.as_mut_ptr() as u64, b.len() as u64);
    if n == 1 { b[0].wrapping_sub(b'0') } else { 0 }
}

/// P6-TUF-56: the lock screen (the kernel's `SYS_LOCK`). Unlocking is only by typing the vault's password on it.
pub mod lock {
    use super::syscall3;
    const SYS_LOCK: u64 = 54;
    /// Locks the screen now (the vault closes too). `E_NOT_FOUND`: there is no vault, whose password would unlock it.
    pub fn now() -> i64 {
        syscall3(SYS_LOCK, 0, 0, 0)
    }
    pub fn is_locked() -> bool {
        syscall3(SYS_LOCK, 1, 0, 0) == 1
    }
    /// Lock after `m` minutes without a key press or mouse move (0 = never), from now on.
    pub fn set_idle_minutes(m: u64) {
        syscall3(SYS_LOCK, 2, m, 0);
    }
    pub fn idle_minutes() -> u64 {
        syscall3(SYS_LOCK, 3, 0, 0).max(0) as u64
    }
}

/// P6-TUF-30: the Privacy page's facts (see the kernel's sysinfo kind 7): `prog`, `secret` and `nucleu` rows,
/// tab-separated. Returns the bytes written to `buf` or a negative error (E_INVALID: `buf` too small).
pub fn privacy(buf: &mut [u8]) -> i64 {
    syscall3(SYS_SYSINFO, 7, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// P6-TUF-54: the device manager's facts (the kernel's sysinfo kind 8): `pci`, `usb` and `nucleu` rows,
/// tab-separated. Returns the bytes written to `buf` or a negative error (E_INVALID: `buf` too small).
pub fn devices(buf: &mut [u8]) -> i64 {
    syscall3(SYS_SYSINFO, 8, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// Stops the program `id` (it ends with code -9).
pub fn kill(id: u64) -> i64 {
    syscall3(SYS_KILL, id, 0, 0)
}

/// Creates an empty file, or a folder if `dir`.
pub fn create(path: &str, dir: bool) -> i64 {
    syscall3(SYS_CREATE, path.as_ptr() as u64, path.len() as u64, dir as u64)
}

/// Deletes a file or an empty folder.
pub fn remove(path: &str) -> i64 {
    syscall3(SYS_REMOVE, path.as_ptr() as u64, path.len() as u64, 0)
}

/// Gives the file `from` the name `to` (same disk; `to` must not exist).
pub fn rename(from: &str, to: &str) -> i64 {
    syscall4(SYS_RENAME, from.as_ptr() as u64, from.len() as u64, to.as_ptr() as u64, to.len() as u64)
}

/// Writes out what the disk holding `path` still keeps in its cache.
pub fn sync(path: &str) -> i64 {
    syscall3(SYS_SYNC, path.as_ptr() as u64, path.len() as u64, 0)
}

/// Date and time from the computer's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// The current date and time, if the computer has a clock.
pub fn time() -> Option<DateTime> {
    let r = syscall3(SYS_TIME, 0, 0, 0);
    if r < 0 {
        return None;
    }
    let b = |shift: u32| (r >> shift) as u8;
    Some(DateTime { year: (r >> 40) as u16, month: b(32), day: b(24), hour: b(16), minute: b(8), second: b(0) })
}

/// Fills `buf` (at most 4096 bytes) with random bytes from the kernel.
pub fn random(buf: &mut [u8]) -> bool {
    syscall3(SYS_RANDOM, buf.as_mut_ptr() as u64, buf.len() as u64, 0) == buf.len() as i64
}

/// P6-462 (PLAN-OS 2.7 b): puts `text` in the system's copy memory (Ctrl+C). Negative = refused (longer than 64 KiB).
pub fn clip_set(text: &str) -> i64 {
    syscall3(SYS_CLIP, 0, text.as_ptr() as u64, text.len() as u64)
}

/// P6-462: copies the system's copy memory (UTF-8) into `buf`; returns its full length (larger than `buf.len()` = call
/// again with a bigger buffer; 0 = nothing copied; negative = not allowed).
pub fn clip_get(buf: &mut [u8]) -> i64 {
    syscall3(SYS_CLIP, 1, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// P6-TUF-48 (coada #46): the window frames and the desktop behind them in the light or dark theme, at once.
pub fn set_ui_theme(light: bool) -> i64 {
    syscall3(SYS_UI_THEME, light as u64, 0, 0)
}

/// Width and height of the screen in pixels.
pub fn screen_size() -> Option<(usize, usize)> {
    let r = syscall3(SYS_SCREEN_SIZE, 0, 0, 0);
    (r > 0).then(|| ((r as u64 & 0xFFFF_FFFF) as usize, (r as u64 >> 32) as usize))
}

/// Ends the program with `code`.
pub fn exit(code: i64) -> ! {
    syscall3(SYS_EXIT, code as u64, 0, 0);
    unreachable!()
}

/// The most bytes one `write` system call takes (the kernel refuses more).
pub const WRITE_MAX: usize = 64 * 1024;

/// Writes `bytes` to the file descriptor `fd` (1 = console; an open file: at its position). Returns bytes written or a negative error.
/// P6-TUF-69 (found by `test-unelte`): longer data goes in pieces of `WRITE_MAX` (the kernel refuses a larger call, so a
/// 100 KiB screenshot, document or archive used to fail with "argument invalid"); an error after some pieces returns
/// what was written.
pub fn write(fd: u64, bytes: &[u8]) -> i64 {
    let mut done = 0usize;
    while done < bytes.len() || bytes.is_empty() {
        let part = &bytes[done..(done + WRITE_MAX).min(bytes.len())];
        let n = syscall3(SYS_WRITE, fd, part.as_ptr() as u64, part.len() as u64);
        if n < 0 {
            return if done == 0 { n } else { done as i64 };
        }
        done += n as usize;
        if bytes.is_empty() || (n as usize) < part.len() {
            break;
        }
    }
    done as i64
}

/// Opens the file at `path` for reading. Returns a descriptor (>= 3) or a negative error.
pub fn open(path: &str) -> i64 {
    syscall3(SYS_OPEN, path.as_ptr() as u64, path.len() as u64, 0)
}

/// Reads into `buf` from the current position. Returns bytes read (0 = end of file) or a negative error.
pub fn read(fd: i64, buf: &mut [u8]) -> i64 {
    syscall3(SYS_READ, fd as u64, buf.as_mut_ptr() as u64, buf.len() as u64)
}

/// P6-TUF-86: moves the position of an open file: `whence` 0 = from the start, 1 = from here, 2 = from the end.
/// Returns the new position or a negative error.
pub fn seek(fd: i64, offset: i64, whence: u64) -> i64 {
    syscall3(SYS_SEEK, fd as u64, offset as u64, whence)
}

/// P6-TUF-86: makes the open file exactly `len` bytes long (the position stays where it was).
pub fn truncate(fd: i64, len: u64) -> i64 {
    syscall3(SYS_TRUNCATE, fd as u64, len, 0)
}

/// Closes a descriptor.
pub fn close(fd: i64) -> i64 {
    syscall3(SYS_CLOSE, fd as u64, 0, 0)
}

/// P6-TUF-14: (total bytes, free bytes) of the disk or stick that holds `path`, or a negative error (`-1` for a file
/// system in memory).
pub fn fs_space(path: &str) -> Result<(u64, u64), i64> {
    let mut b = [0u8; 16];
    let r = syscall3(SYS_FS_SPACE, path.as_ptr() as u64, path.len() as u64, b.as_mut_ptr() as u64);
    if r < 0 {
        return Err(r);
    }
    let total = u64::from_le_bytes(b[..8].try_into().unwrap_or([0; 8]));
    let free = u64::from_le_bytes(b[8..].try_into().unwrap_or([0; 8]));
    Ok((total, free))
}

/// A picture of the screen (`window` = false) or of its topmost window (true), without the mouse cursor and without this
/// program's own windows (P6-TUF-18), into `buf` (0x00RRGGBB, row after row). Returns (width, height).
pub fn screen_capture(window: bool, buf: &mut [u32]) -> Result<(usize, usize), i64> {
    let r = syscall3(SYS_SCREEN_CAPTURE, window as u64, buf.as_mut_ptr() as u64, buf.len() as u64);
    if r < 0 {
        return Err(r);
    }
    Ok(((r & 0xFFFF) as usize, ((r >> 16) & 0xFFFF) as usize))
}

/// Sound (P6-TUF-24): the PCM format the card plays (16-bit little-endian stereo, interleaved).
pub const AUDIO_RATE: u32 = 48_000;

/// P6-TUF-29: the disks the OS saw, as tab-separated text (see the kernel's `block::list_text`): `disc` and `parte`
/// rows. Returns the length written into `buf`.
pub fn disks_list(buf: &mut [u8]) -> usize {
    syscall4(SYS_DISKS, 0, 0, buf.as_mut_ptr() as u64, buf.len() as u64).max(0) as usize
}

/// P6-TUF-29: the health of disk `index` (asked now, read-only commands): `verdict\t<bun|atentie|rau|necunoscut>\t<why>`
/// then `<name>\t<value>` rows. Err: no such disk.
pub fn disk_health(index: usize, buf: &mut [u8]) -> Result<usize, i64> {
    let r = syscall4(SYS_DISKS, 1, index as u64, buf.as_mut_ptr() as u64, buf.len() as u64);
    if r < 0 { Err(r) } else { Ok(r as usize) }
}

/// Text about the sound card (or why there is none) into `buf`; returns its length.
pub fn audio_info(buf: &mut [u8]) -> usize {
    syscall3(SYS_AUDIO, 0, buf.as_mut_ptr() as u64, buf.len() as u64).max(0) as usize
}

/// Starts the sound card (needed on real hardware). Its text, or the reason it was refused, goes into `buf`
/// (NUL-ended): Ok(length) or Err((error, length)).
pub fn audio_start(buf: &mut [u8]) -> Result<usize, (i64, usize)> {
    let r = syscall3(SYS_AUDIO, 2, buf.as_mut_ptr() as u64, buf.len() as u64);
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if r < 0 { Err((r, end)) } else { Ok((r as usize).min(buf.len())) }
}

/// Plays 16-bit stereo 48 kHz PCM (waits while the card's ring is full); returns the bytes taken.
pub fn audio_write(pcm: &[u8]) -> Result<usize, i64> {
    let r = syscall3(SYS_AUDIO, 1, pcm.as_ptr() as u64, pcm.len() as u64);
    if r < 0 { Err(r) } else { Ok(r as usize) }
}

/// Volume of the card, 0..=100 (100 = 0 dB).
pub fn audio_volume(v: u8) -> Result<(), i64> {
    let r = syscall3(SYS_AUDIO, 3, v as u64, 0);
    if r < 0 { Err(r) } else { Ok(()) }
}

/// Waits until everything written was played (at most a few seconds).
pub fn audio_drain() -> Result<(), i64> {
    let r = syscall3(SYS_AUDIO, 4, 0, 0);
    if r < 0 { Err(r) } else { Ok(()) }
}

/// Bytes written to the card and not yet played (what is still in its ring).
pub fn audio_pending() -> Result<usize, i64> {
    let r = syscall3(SYS_AUDIO, 6, 0, 0);
    if r < 0 { Err(r) } else { Ok(r as usize) }
}

/// P6-TUF-61: starts recording from the card's input (microphone or line in), 16-bit stereo at 48 kHz. System programs
/// only; `E_NOT_FOUND` when the card has no input, `E_BUSY` while another recording runs.
pub fn audio_record_start() -> Result<(), i64> {
    let r = syscall3(SYS_AUDIO, 7, 0, 0);
    if r < 0 { Err(r) } else { Ok(()) }
}

/// Takes what was recorded since the last call (whole frames, at most `buf.len()` bytes; 0 = nothing new yet). Call it
/// at least every half second: the card's ring holds about 0.68 s, and a recording nobody reads for 2 s stops.
pub fn audio_record_read(buf: &mut [u8]) -> Result<usize, i64> {
    let r = syscall3(SYS_AUDIO, 8, buf.as_mut_ptr() as u64, buf.len() as u64);
    if r < 0 { Err(r) } else { Ok(r as usize) }
}

/// Stops the recording.
pub fn audio_record_stop() -> Result<(), i64> {
    let r = syscall3(SYS_AUDIO, 9, 0, 0);
    if r < 0 { Err(r) } else { Ok(()) }
}

/// Stops the sound at once.
pub fn audio_stop() -> Result<(), i64> {
    let r = syscall3(SYS_AUDIO, 5, 0, 0);
    if r < 0 { Err(r) } else { Ok(()) }
}

/// Size of the file at `path`, or a negative error.
pub fn stat(path: &str) -> i64 {
    syscall3(SYS_STAT, path.as_ptr() as u64, path.len() as u64, 0)
}

static mut ARGC: usize = 0;
static mut ARGV: *const (u64, u64) = core::ptr::null();

/// Called by `entry!` with what the kernel passed in rdi and rsi.
#[doc(hidden)]
pub fn set_args(argc: usize, argv: *const (u64, u64)) {
    // SAFETY: called once, before `main`, by the only thread of the program.
    unsafe {
        ARGC = argc;
        ARGV = argv;
    }
}

/// The program's arguments (argument 0 = its name).
pub fn args() -> impl Iterator<Item = &'static str> {
    // SAFETY: written once by `set_args` before `main`; the kernel put `argc` (address, length) pairs
    // of UTF-8 text on our stack, which stays in place for the program's whole life.
    let (argc, argv) = unsafe { (ARGC, ARGV) };
    (0..argc).map(move |i| {
        // SAFETY: as above; i < argc.
        let (ptr, len) = unsafe { *argv.add(i) };
        // SAFETY: as above; the kernel copied valid UTF-8.
        unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(ptr as *const u8, len as usize)) }
    })
}

/// Gives the processor to another thread.
pub fn yield_now() {
    syscall3(SYS_YIELD, 0, 0, 0);
}

/// Sleeps at least `ms` milliseconds.
pub fn sleep_ms(ms: u64) {
    syscall3(SYS_SLEEP_MS, ms, 0, 0);
}

/// Console output used by `print!`.
pub struct Console;

impl core::fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        // An empty piece (e.g. an empty "{}") is not written: the kernel refuses an empty buffer, and the error would
        // stop the rest of the line.
        if !s.is_empty() && write(1, s.as_bytes()) < 0 { Err(core::fmt::Error) } else { Ok(()) }
    }
}

/// The pieces of one `print!`, gathered so that they leave in one `write` call (P6-488). `core::fmt` hands over a line
/// piece by piece; as separate calls, text from the kernel or another program could land in the middle of the line.
struct Line {
    buf: [u8; 256],
    len: usize,
}

impl Line {
    fn flush(&mut self) -> core::fmt::Result {
        let n = core::mem::take(&mut self.len);
        if n > 0 && write(1, &self.buf[..n]) < 0 { Err(core::fmt::Error) } else { Ok(()) }
    }
}

impl core::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        // A piece is never split, so a call never ends inside a UTF-8 character; one that cannot fit goes out directly.
        if s.len() > self.buf.len() - self.len {
            self.flush()?;
            if s.len() > self.buf.len() {
                return core::fmt::Write::write_str(&mut Console, s);
            }
        }
        self.buf[self.len..self.len + s.len()].copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}

#[doc(hidden)]
#[inline(never)] // the buffer lives on the stack only while printing
pub fn _print(args: core::fmt::Arguments) {
    use core::fmt::Write;
    let mut line = Line { buf: [0; 256], len: 0 };
    let _ = line.write_fmt(args);
    let _ = line.flush();
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => { $crate::_print(format_args!($($arg)*)) };
}

#[macro_export]
macro_rules! println {
    () => { $crate::print!("\n") };
    ($($arg:tt)*) => { $crate::print!("{}\n", format_args!($($arg)*)) };
}

/// Defines the program's entry point: calls `main` and exits with the code it returns.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        // The kernel enters with a 16-byte aligned stack pointer; a function expects it 8 bytes below a 16-byte
        // boundary (System V ABI). With hardware SSE (P6-29) a misaligned stack faults on aligned vector moves, so
        // `_start` aligns it and calls the Rust entry (argc in rdi and argv in rsi are left untouched).
        core::arch::global_asm!(
            ".globl _start",
            "_start:",
            "and rsp, -16",
            "call {entry}",
            "ud2",
            entry = sym __cyber_start,
        );
        extern "C" fn __cyber_start(argc: usize, argv: *const (u64, u64)) -> ! {
            $crate::set_args(argc, argv);
            let f: fn() -> i64 = $main;
            $crate::exit(f())
        }
    };
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("program: panica: {}", info.message());
    // P6-TUF-11: the kernel writes the crash report (raport/cadere-<program>.txt) and ends the program with 101.
    let mut m = Fixed { buf: [0; 240], len: 0 };
    let _ = core::fmt::Write::write_fmt(&mut m, format_args!("{}", info.message()));
    syscall3(SYS_CRASH, m.buf.as_ptr() as u64, m.len as u64, 0);
    exit(101)
}

/// A panic message without a heap (cut at 240 bytes).
struct Fixed {
    buf: [u8; 240],
    len: usize,
}

impl core::fmt::Write for Fixed {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

/// P6-TUF-11: the crashes since boot: how many, and the newest one as (program, cause), in `buf`.
pub fn last_crash(buf: &mut [u8]) -> (u32, Option<(&str, &str)>) {
    let n = syscall3(SYS_SYSINFO, 6, buf.as_mut_ptr() as u64, buf.len() as u64);
    if n <= 0 {
        return (0, None);
    }
    let Ok(text) = core::str::from_utf8(&buf[..n as usize]) else { return (0, None) };
    let mut lines = text.lines();
    let count = lines.next().and_then(|l| l.trim().parse().ok()).unwrap_or(0);
    let last = lines.last().and_then(|l| {
        let mut f = l.split('\t');
        let _number = f.next()?;
        Some((f.next()?, f.next()?))
    });
    (count, last)
}

/// A new zero-filled memory region of `len` bytes (K6-03): returns its address (aligned to 2 MiB), or a negative error
/// (`-22` = not enough memory). Large regions use 2 MiB pages. Freed with `mem_unmap` or when the program ends.
pub fn mem_map(len: usize) -> Result<*mut u8, i64> {
    let r = syscall3(SYS_MEM_MAP, len as u64, 0, 0);
    if r < 0 { Err(r) } else { Ok(r as *mut u8) }
}

/// Frees the region returned by `mem_map` (`len` = its length, or 0). Returns 0 or a negative error (`-23` while other
/// threads of the program still run: join them first).
pub fn mem_unmap(addr: *mut u8, len: usize) -> i64 {
    syscall3(SYS_MEM_UNMAP, addr as u64, len as u64, 0)
}

/// Threads of one program (K6-04): they share its memory, files and windows and run on all processors.
pub mod thread {
    use super::{SYS_THREAD_EXIT, SYS_THREAD_JOIN, SYS_THREAD_SPAWN, syscall3, syscall4};

    /// Stack size `spawn_with_stack` takes from `mem_map` for each thread.
    pub const STACK: usize = 256 * 1024;

    /// First code of a new thread (the kernel starts it with rdi = the function, rsi = its argument).
    extern "C" fn start(f: u64, arg: u64) -> ! {
        // SAFETY: `f` was an `extern "C" fn(u64) -> i64` given to `spawn` by this program.
        let f: extern "C" fn(u64) -> i64 = unsafe { core::mem::transmute(f as usize) };
        exit(f(arg))
    }

    /// Starts `f(arg)` on a new thread whose stack is `stack` (memory of this program that stays valid until the
    /// thread ends). Returns the thread id, or a negative error (`-6` = too many threads). When `f` returns, the
    /// thread ends with that value (see `join`).
    pub fn spawn(f: extern "C" fn(u64) -> i64, arg: u64, stack: &'static mut [u8]) -> i64 {
        // At a function's first instruction the stack pointer is 8 bytes below a 16-byte boundary (System V ABI).
        let top = ((stack.as_mut_ptr() as usize + stack.len()) & !15) - 8;
        syscall4(SYS_THREAD_SPAWN, start as extern "C" fn(u64, u64) -> ! as usize as u64, top as u64, f as usize as u64, arg)
    }

    /// Like `spawn`, with a new stack of `STACK` bytes from `mem_map` (freed when the program ends, or with
    /// `mem_unmap` after `join`). Returns (thread id or negative error, stack address).
    pub fn spawn_with_stack(f: extern "C" fn(u64) -> i64, arg: u64) -> (i64, *mut u8) {
        match super::mem_map(STACK) {
            // SAFETY: a fresh region of STACK bytes owned by this program.
            Ok(p) => (spawn(f, arg, unsafe { core::slice::from_raw_parts_mut(p, STACK) }), p),
            Err(e) => (e, core::ptr::null_mut()),
        }
    }

    /// Waits until thread `id` of this program ends; returns its exit value (or a negative error: `-3` = no such
    /// thread, or it was already joined).
    pub fn join(id: i64) -> i64 {
        syscall3(SYS_THREAD_JOIN, id as u64, 0, 0)
    }

    /// Ends the calling thread with `code` (on the main thread: the whole program, like `exit`).
    pub fn exit(code: i64) -> ! {
        syscall3(SYS_THREAD_EXIT, code as u64, 0, 0);
        unreachable!()
    }
}

/// P6-494: waiting on a value in memory without using the processor (kernel `SYS_FUTEX`): what locks, condition variables
/// and one-time starts are built on.
pub mod futex {
    use super::{SYS_FUTEX, syscall4};
    use core::sync::atomic::AtomicU32;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Wait {
        /// Another thread called `wake` (check the value again all the same).
        Woken,
        /// The value was not `expected`: no wait.
        Changed,
        /// `ms` milliseconds passed.
        TimedOut,
    }

    /// Sleeps while `word` holds `expected`, until `wake(word, …)` or for at least `ms` milliseconds (`None` = no limit;
    /// the clock has steps of 10 ms).
    pub fn wait(word: &AtomicU32, expected: u32, ms: Option<u64>) -> Wait {
        match syscall4(SYS_FUTEX, word.as_ptr() as u64, 0, expected as u64, ms.unwrap_or(u64::MAX)) {
            0 => Wait::Woken,
            1 => Wait::Changed,
            _ => Wait::TimedOut,
        }
    }

    /// Wakes at most `n` threads sleeping on `word`, the longest waiting first; returns how many (`u32::MAX` = all).
    pub fn wake(word: &AtomicU32, n: u32) -> i64 {
        syscall4(SYS_FUTEX, word.as_ptr() as u64, 1, n as u64, 0)
    }
}

/// P6-TUF-28: the vault (kernel `SYS_SEIF`). Values never come back through these calls: a program reads a secret by
/// opening its path after `rights::ask_secret`, as before.
pub mod seif {
    use super::{SYS_SEIF, syscall5};
    /// 0 = no vault, 1 = closed, 2 = open.
    pub fn status() -> i64 {
        syscall5(SYS_SEIF, 0, 0, 0, 0, 0)
    }
    /// Opens it; the number of secrets inside, or an error (`E_SEIF_PASSWORD`, `E_SEIF_DAMAGED`).
    pub fn open(password: &[u8]) -> i64 {
        syscall5(SYS_SEIF, 1, password.as_ptr() as u64, password.len() as u64, 0, 0)
    }
    pub fn close() -> i64 {
        syscall5(SYS_SEIF, 2, 0, 0, 0, 0)
    }
    /// A new empty vault (left open); `m_kib` 0 = the normal 64 MiB.
    pub fn create(password: &[u8], m_kib: u64) -> i64 {
        syscall5(SYS_SEIF, 3, password.as_ptr() as u64, password.len() as u64, m_kib, 0)
    }
    /// Puts a secret (its path, e.g. /usb/github.token) in the open vault.
    pub fn put(name: &str, value: &[u8]) -> i64 {
        syscall5(SYS_SEIF, 4, name.as_ptr() as u64, name.len() as u64, value.as_ptr() as u64, value.len() as u64)
    }
    /// The names in the open vault, one per line.
    pub fn list(buf: &mut [u8]) -> i64 {
        syscall5(SYS_SEIF, 5, buf.as_mut_ptr() as u64, buf.len() as u64, 0, 0)
    }
    pub fn change_password(new: &[u8]) -> i64 {
        syscall5(SYS_SEIF, 6, new.as_ptr() as u64, new.len() as u64, 0, 0)
    }
    pub fn remove(name: &str) -> i64 {
        syscall5(SYS_SEIF, 7, name.as_ptr() as u64, name.len() as u64, 0, 0)
    }
    /// The vault closes by itself after `minutes` without use (0 = never).
    pub fn close_after(minutes: u64) -> i64 {
        syscall5(SYS_SEIF, 8, minutes, 0, 0, 0)
    }
}

/// P6-696 (C-215 (B)): the open windows as the desktop's bar shows them (the kernel's `SYS_TASKBAR`; only the system's own
/// programs).
pub mod taskbar {
    use crate::{SYS_TASKBAR, syscall3};

    /// The open windows into `buf` as `id<TAB>1|0<TAB>title` lines (1 = the one with the focus), in the order they were
    /// opened; returns the full length (more than `buf.len()` = cut), or an error code.
    pub fn list(buf: &mut [u8]) -> i64 {
        syscall3(SYS_TASKBAR, 0, buf.as_mut_ptr() as u64, buf.len() as u64)
    }

    /// Window `id` in front, with the focus. 0 = done.
    pub fn raise(id: u32) -> i64 {
        syscall3(SYS_TASKBAR, 1, id as u64, 0)
    }

    /// The caller's desktop has its menu open at (x, y), `w` x `h`, above the windows and with the keys; `w` = 0: closed.
    pub fn menu(x: usize, y: usize, w: usize, h: usize) -> i64 {
        syscall3(SYS_TASKBAR, 2, (x | y << 16) as u64, (w | h << 16) as u64)
    }
}
