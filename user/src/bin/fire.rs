//! K6-04: a program with several threads in one address space.
//! `fire [n]` (default 4): n threads add up equal parts of one shared 64 MiB array (8 Mi numbers), several passes;
//! the total must be exact. Also checks: `mem_unmap` is refused while another thread runs (-23) and accepted after
//! `join`; a thread cannot be joined twice; the shared heap stays consistent when every thread allocates and frees
//! at the same time. Exits with 0 if everything is right.
//! Modes for the kernel test: `fire iesire` (a thread calls `exit(42)`: the whole program ends with 42),
//! `fire eroare` (a thread reads address 0: the whole program stops with -1), `fire bucla` (threads that spin forever,
//! stopped from outside with `kill`).
//! P6-494 (`SYS_FUTEX`): `fire futex` checks waiting on an address; `fire futex-somn` = 4 threads asleep without a limit on
//! the same word (stopped from outside); `fire futex-strain` wakes that address in its own memory: it must reach nobody.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{boxed::Box, vec::Vec};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use cyber_user::{futex, println, thread};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const WORDS: usize = 8 << 20; // 8 Mi u64 = 64 MiB
const PASSES: u64 = 4;
const MAX: usize = 16;

static DATA: AtomicU64 = AtomicU64::new(0);
static PARTS: AtomicU64 = AtomicU64::new(0);
/// Each thread writes its own sum here too (memory shared with the main thread).
static SUMS: [AtomicU64; MAX] = [const { AtomicU64::new(0) }; MAX];
static STARTED: AtomicU64 = AtomicU64::new(0);

/// Adds up part `i` of the array, PASSES times; returns the sum of one pass (it fits in i64).
extern "C" fn worker(i: u64) -> i64 {
    STARTED.fetch_add(1, Ordering::SeqCst);
    let parts = PARTS.load(Ordering::SeqCst) as usize;
    let per = WORDS / parts;
    // SAFETY: DATA is the mem_map region of WORDS u64, filled before the threads start and only read now.
    let data = unsafe { core::slice::from_raw_parts(DATA.load(Ordering::SeqCst) as *const u64, WORDS) };
    let part = &data[i as usize * per..(i as usize + 1) * per];
    let mut total = 0u64;
    for _ in 0..PASSES {
        total = total.wrapping_add(part.iter().fold(0u64, |a, &x| a.wrapping_add(x)));
    }
    let one = total / PASSES;
    SUMS[i as usize].store(one, Ordering::SeqCst);
    one as i64
}

/// Allocates and frees on the shared heap; returns how many blocks were checked.
extern "C" fn heap_worker(seed: u64) -> i64 {
    let mut n = 0;
    for round in 0..200u64 {
        let mut v: Vec<Box<[u64; 4]>> = Vec::new();
        for k in 0..20u64 {
            let x = seed * 1_000_000 + round * 100 + k;
            v.push(Box::new([x, x + 1, x + 2, x + 3]));
        }
        for (k, b) in v.iter().enumerate() {
            let x = seed * 1_000_000 + round * 100 + k as u64;
            if **b != [x, x + 1, x + 2, x + 3] {
                return -1;
            }
            n += 1;
        }
    }
    n
}

extern "C" fn sleeper(ms: u64) -> i64 {
    cyber_user::sleep_ms(ms);
    7
}

extern "C" fn exits(_: u64) -> i64 {
    cyber_user::sleep_ms(50);
    cyber_user::exit(42)
}

extern "C" fn faults(_: u64) -> i64 {
    cyber_user::sleep_ms(50);
    // SAFETY: intentionally wrong: address 0 is never mapped; the kernel stops the whole program.
    unsafe { core::ptr::read_volatile(core::ptr::null::<u64>()) as i64 }
}

extern "C" fn spins(_: u64) -> i64 {
    STARTED.fetch_add(1, Ordering::SeqCst);
    let mut x = 0u64;
    loop {
        x = core::hint::black_box(x.wrapping_add(1));
    }
}

/// The word the sleepers wait on (the same virtual address in every run of this program).
static WORD: AtomicU32 = AtomicU32::new(0);
/// Whose turn it is in the hand-overs: even = the main thread, odd = the partner.
static TURN: AtomicU32 = AtomicU32::new(0);
const HANDOVERS: u32 = 2000;
/// A lock with three states: 0 free, 1 taken, 2 taken and somebody may be asleep.
static LOCK: AtomicU32 = AtomicU32::new(0);
/// Changed only under LOCK, with a separate read and write: two threads inside at once would lose some of the count.
static COUNT: AtomicU64 = AtomicU64::new(0);
const ADDS: u64 = 20_000;

fn lock() {
    let mut state = match LOCK.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst) {
        Ok(_) => return,
        Err(s) => s,
    };
    if state != 2 {
        state = LOCK.swap(2, Ordering::SeqCst);
    }
    while state != 0 {
        futex::wait(&LOCK, 2, None);
        state = LOCK.swap(2, Ordering::SeqCst);
    }
}

fn unlock() {
    if LOCK.swap(0, Ordering::SeqCst) == 2 {
        futex::wake(&LOCK, 1);
    }
}

extern "C" fn adds(_: u64) -> i64 {
    for k in 0..ADDS {
        lock();
        let v = COUNT.load(Ordering::Relaxed);
        if k % 64 == 0 {
            cyber_user::yield_now(); // the others run into the taken lock
        }
        COUNT.store(v + 1, Ordering::Relaxed);
        unlock();
    }
    0
}

/// Takes the turn HANDOVERS times, as player `me` (0 or 1), without any time limit: a lost wake-up would never end.
extern "C" fn plays(me: u64) -> i64 {
    for round in 0..HANDOVERS {
        let mine = round * 2 + me as u32;
        loop {
            let now = TURN.load(Ordering::SeqCst);
            if now == mine {
                break;
            }
            futex::wait(&TURN, now, None);
        }
        TURN.store(mine + 1, Ordering::SeqCst);
        futex::wake(&TURN, 1);
    }
    0
}

/// Sleeps on WORD until it is woken (or for `ms`); 0 = woken, 1 = changed, 2 = time passed.
extern "C" fn sleeps(ms: u64) -> i64 {
    STARTED.fetch_add(1, Ordering::SeqCst);
    match futex::wait(&WORD, 0, if ms == 0 { None } else { Some(ms) }) {
        futex::Wait::Woken => 0,
        futex::Wait::Changed => 1,
        futex::Wait::TimedOut => 2,
    }
}

/// Milliseconds since boot.
fn now_ms() -> u64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms)
}

/// Processor time of this program's main thread, in clock ticks of 10 ms.
fn my_ticks() -> u64 {
    let mut buf = [0u8; 2048];
    let n = cyber_user::programs(&mut buf).clamp(0, 2048) as usize;
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    text.lines().filter(|l| l.ends_with(" fire")).filter_map(|l| l.split(' ').nth(1)?.parse().ok()).max().unwrap_or(u64::MAX)
}

/// `fire futex`: 0 when everything is right, otherwise the number of the check that failed.
fn futex_checks(n: usize) -> i64 {
    let call = |addr: u64, op: u64, value: u64, ms: u64| cyber_user::syscall4(cyber_user::SYS_FUTEX, addr, op, value, ms);
    let word = WORD.as_ptr() as u64;
    // Wrong arguments: not aligned, not ours (nothing mapped at 4; the kernel's half), unknown operation, too big a value.
    let wrong = [call(word + 2, 0, 0, 10), call(4, 0, 0, 10), call(0xFFFF_8000_0000_0000, 0, 0, 10), call(word, 2, 0, 10), call(word, 0, 1 << 32, 10)];
    if wrong != [-1, -2, -2, -1, -1] {
        println!("fire: futex: argumente gresite: {:?}", wrong);
        return 31;
    }
    // Another value: no wait at all, even without a limit. Time 0: only a look.
    if futex::wait(&WORD, 5, None) != futex::Wait::Changed || futex::wait(&WORD, 0, Some(0)) != futex::Wait::TimedOut {
        println!("fire: futex: valoarea schimbata sau timpul 0 tratate gresit");
        return 32;
    }
    // The time limit: never early; and waiting uses no processor time.
    let (t0, c0) = (now_ms(), my_ticks());
    let end = futex::wait(&WORD, 0, Some(500));
    let (ms, ticks) = (now_ms() - t0, my_ticks().wrapping_sub(c0));
    if end != futex::Wait::TimedOut || ms < 500 || c0 == u64::MAX || ticks > 5 {
        println!("fire: futex: limita de 500 ms: {:?} dupa {} ms, {} batai de procesor", end, ms, ticks);
        return 33;
    }
    println!("fire: futex: limita de 500 ms tinuta ({} ms, {} batai de procesor); argumentele gresite refuzate", ms, ticks);
    // Hand-overs between two threads.
    let other = spawn(plays, 1);
    plays(0);
    if thread::join(other) != 0 || TURN.load(Ordering::SeqCst) != 2 * HANDOVERS {
        println!("fire: futex: predarile s-au oprit la {}", TURN.load(Ordering::SeqCst));
        return 34;
    }
    println!("fire: futex: {} de predari intre doua fire, nicio trezire pierduta", 2 * HANDOVERS);
    // The lock.
    let ids: Vec<i64> = (0..n).map(|_| spawn(adds, 0)).collect();
    ids.iter().for_each(|&id| _ = thread::join(id));
    if COUNT.load(Ordering::SeqCst) != n as u64 * ADDS {
        println!("fire: futex: incuietoarea: {} in loc de {}", COUNT.load(Ordering::SeqCst), n as u64 * ADDS);
        return 35;
    }
    println!("fire: futex: incuietoare: {} fire x {} = {}", n, ADDS, n as u64 * ADDS);
    // Three sleepers: wake(0) none, wake(1) exactly one, wake(all) the other two; nobody left for another wake.
    STARTED.store(0, Ordering::SeqCst);
    let ids: Vec<i64> = (0..3).map(|_| spawn(sleeps, 20_000)).collect();
    while STARTED.load(Ordering::SeqCst) < 3 {
        cyber_user::sleep_ms(10);
    }
    cyber_user::sleep_ms(300); // all three are asleep
    let woken = [futex::wake(&WORD, 0), futex::wake(&WORD, 1), futex::wake(&WORD, u32::MAX), futex::wake(&WORD, u32::MAX)];
    let ends: Vec<i64> = ids.iter().map(|&id| thread::join(id)).collect();
    if woken != [0, 1, 2, 0] || ends != [0, 0, 0] {
        println!("fire: futex: treziri {:?} (asteptat [0, 1, 2, 0]), firele {:?}", woken, ends);
        return 36;
    }
    println!("fire: futex: trezit unul din trei, apoi ceilalti doi");
    0
}

fn spawn(f: extern "C" fn(u64) -> i64, arg: u64) -> i64 {
    let (id, _) = thread::spawn_with_stack(f, arg);
    if id < 0 {
        println!("fire: thread_spawn a esuat: {}", cyber_user::error_text(id));
        cyber_user::exit(20);
    }
    id
}

/// P6-488: writes a whole line of its own while the line that contains it is being formatted.
struct Interrupts;

impl core::fmt::Display for Interrupts {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        println!("fire: scris intre bucati");
        f.write_str("bucata")
    }
}

fn main() -> i64 {
    match cyber_user::args().nth(1) {
        Some("iesire") => {
            let id = spawn(exits, 0);
            thread::join(id); // the program ends while waiting here
            println!("fire: join s-a intors, desi firul a cerut iesirea programului");
            return 1;
        }
        Some("eroare") => {
            let id = spawn(faults, 0);
            thread::join(id);
            println!("fire: join s-a intors dupa eroarea firului");
            return 1;
        }
        Some("bucla") => {
            for _ in 0..3 {
                spawn(spins, 0);
            }
            while STARTED.load(Ordering::SeqCst) < 3 {
                cyber_user::yield_now();
            }
            println!("fire: 3 fire pornite, in bucla");
            spins(0);
            return 1;
        }
        Some("futex") => return futex_checks(4),
        Some("futex-somn") => {
            for _ in 0..3 {
                spawn(sleeps, 0);
            }
            let end = sleeps(0);
            println!("fire: futex-somn: trezit din afara ({})", end);
            return 1;
        }
        Some("futex-strain") => {
            let woken = futex::wake(&WORD, u32::MAX);
            println!("fire: futex: alt program, aceeasi adresa: {} fire trezite", woken);
            return woken;
        }
        _ => {}
    }
    let n: usize = cyber_user::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(4).clamp(1, MAX);

    // 0. A printed line leaves in one piece, whatever is written while it is being put together.
    println!("fire: rand {} intreg", Interrupts);

    // 1. Shared array, n threads, exact total.
    let base = match cyber_user::mem_map(WORDS * 8) {
        Ok(p) => p as *mut u64,
        Err(e) => {
            println!("fire: mem_map refuzat: {}", cyber_user::error_text(e));
            return 2;
        }
    };
    // SAFETY: a fresh region of WORDS u64, owned by this program.
    let data = unsafe { core::slice::from_raw_parts_mut(base, WORDS) };
    for (i, x) in data.iter_mut().enumerate() {
        *x = i as u64;
    }
    DATA.store(base as u64, Ordering::SeqCst);
    PARTS.store(n as u64, Ordering::SeqCst);
    let ids: Vec<i64> = (0..n as u64).map(|i| spawn(worker, i)).collect();
    let mut total = 0u64;
    for (i, &id) in ids.iter().enumerate() {
        let r = thread::join(id);
        if r < 0 || r as u64 != SUMS[i].load(Ordering::SeqCst) {
            println!("fire: firul {} a dat {} (in memorie {})", i, r, SUMS[i].load(Ordering::SeqCst));
            return 3;
        }
        total += r as u64;
    }
    let expected = (WORDS as u64) * (WORDS as u64 - 1) / 2;
    if total != expected {
        println!("fire: suma {} in loc de {}", total, expected);
        return 4;
    }
    println!("fire: {} fire x {} treceri peste 64 MiB comuni, suma exacta {}", n, PASSES, total);

    // 2. Joining twice, or a thread that does not exist.
    if thread::join(ids[0]) != cyber_user::E_NOT_FOUND || thread::join(999_999) != cyber_user::E_NOT_FOUND {
        println!("fire: join dublu sau pe un fir inexistent acceptat");
        return 5;
    }

    // 3. mem_unmap waits for the other threads.
    let s = spawn(sleeper, 300);
    let busy = cyber_user::mem_unmap(base as *mut u8, WORDS * 8);
    let slept = thread::join(s);
    let freed = cyber_user::mem_unmap(base as *mut u8, WORDS * 8);
    if busy != -23 || slept != 7 || freed != 0 {
        println!("fire: mem_unmap cu fire: {} (asteptat -23), join {}, dupa join {}", busy, slept, freed);
        return 6;
    }
    println!("fire: mem_unmap refuzat cat timp ruleaza alt fir, acceptat dupa join");

    // 4. The heap shared by threads that allocate at the same time.
    let before = HEAP.free();
    let hs: Vec<i64> = (1..=n as u64).map(|k| spawn(heap_worker, k)).collect();
    let mut blocks = 0;
    for id in hs {
        let r = thread::join(id);
        if r < 0 {
            println!("fire: heap comun stricat");
            return 7;
        }
        blocks += r;
    }
    let after = HEAP.free();
    if before != after {
        println!("fire: heap: {} octeti liberi inainte, {} dupa", before, after);
        return 8;
    }
    println!("fire: heap comun: {} fire, {} blocuri verificate, memoria libera revine exact", n, blocks);
    0
}
