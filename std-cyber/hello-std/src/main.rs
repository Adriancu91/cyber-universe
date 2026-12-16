//! P6-TUF-89: a plain Rust program on the real `std`. `hello-std unu doi` = step 1 (args, Vec, HashMap, a big
//! allocation); `hello-std ceas` = step 2 (Instant, SystemTime, sleep, a line from stdin); `hello-std stiva` = a stack
//! overflow, which must end the program with a page fault (the free gap the kernel keeps under every region);
//! `hello-std fisiere <folder>` = step 3 (std::fs and std::path in a folder that must not exist yet);
//! `hello-std fire` = step 4 (threads, locks, channels, thread-local values, all over SYS_FUTEX).
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{BufRead, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn step1(args: &[String]) -> i32 {
    let v: Vec<u64> = (1..=1000).collect();
    let mut words: HashMap<&str, usize> = HashMap::new();
    for w in "unu doi trei doi trei trei".split(' ') {
        *words.entry(w).or_default() += 1;
    }
    let mut counts: Vec<_> = words.into_iter().collect();
    counts.sort();
    println!("hello-std: Vec suma {}, HashMap {:?}", v.iter().sum::<u64>(), counts);
    let big = vec![7u8; 8 * 1024 * 1024];
    println!("hello-std: 8 MiB alocati, suma {}", big.iter().map(|&b| b as u64).sum::<u64>());
    if args.len() == 3 { 0 } else { 3 }
}

fn step2() -> i32 {
    let t0 = Instant::now();
    std::thread::sleep(Duration::from_millis(50));
    let slept = t0.elapsed();
    let ok_sleep = slept >= Duration::from_millis(50) && slept < Duration::from_secs(2);
    println!("hello-std: somn de 50 ms {}", if ok_sleep { "masurat intre 50 si 2000 ms" } else { "GRESIT" });
    if !ok_sleep {
        println!("hello-std: somnul a durat {:?}", slept);
    }
    // 2024-01-01 00:00:00 UTC
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let ok_date = secs >= 1_704_067_200;
    println!("hello-std: ceasul de perete {}", if ok_date { "dupa 2024" } else { "GRESIT" });
    if !ok_date {
        println!("hello-std: secunde de la 1970: {}", secs);
    }
    let mut line = String::new();
    let n = std::io::stdin().lock().read_line(&mut line).unwrap_or(0);
    println!("hello-std: de la tastatura {:?} ({} octeti)", line, n);
    if ok_sleep && ok_date && line == "salut std\n" { 0 } else { 4 }
}

/// One check of step 3: prints `da` or what went wrong.
fn check(ok: &mut bool, what: &str, r: std::io::Result<bool>) {
    match r {
        Ok(true) => println!("hello-std: fisiere: {} da", what),
        Ok(false) => {
            println!("hello-std: fisiere: {} GRESIT", what);
            *ok = false;
        }
        Err(e) => {
            println!("hello-std: fisiere: {} GRESIT: {}", what, e);
            *ok = false;
        }
    }
}

fn step3(root: &Path) -> i32 {
    let mut ok = true;
    let a = root.join("a");
    let note = a.join("nota.txt");
    check(&mut ok, "create_dir_all", (|| {
        fs::create_dir_all(a.join("b"))?;
        Ok(fs::metadata(a.join("b"))?.is_dir())
    })());
    check(&mut ok, "write + read_to_string", (|| {
        fs::write(&note, "salut fisier\n")?;
        Ok(fs::read_to_string(&note)? == "salut fisier\n")
    })());
    check(&mut ok, "append", (|| {
        let mut f = OpenOptions::new().append(true).open(&note)?;
        f.write_all(b"linia 2\n")?;
        Ok(fs::read_to_string(&note)? == "salut fisier\nlinia 2\n")
    })());
    check(&mut ok, "seek + scriere la mijloc", (|| {
        let mut f = OpenOptions::new().read(true).write(true).open(&note)?;
        f.seek(SeekFrom::Start(6))?;
        f.write_all(b"F")?;
        let mut tail = String::new();
        f.seek(SeekFrom::End(-8))?;
        f.read_to_string(&mut tail)?;
        Ok(tail == "linia 2\n" && fs::read_to_string(&note)?.starts_with("salut Fisier"))
    })());
    check(&mut ok, "set_len + metadata", (|| {
        let f = OpenOptions::new().write(true).open(&note)?;
        f.set_len(5)?;
        Ok(f.metadata()?.len() == 5 && fs::metadata(&note)?.len() == 5 && fs::read(&note)? == b"salut")
    })());
    let nou = a.join("nou.txt");
    check(&mut ok, "rename peste un fisier", (|| {
        fs::write(&nou, "vechi")?;
        fs::rename(&note, &nou)?;
        Ok(fs::read_to_string(&nou)? == "salut" && !fs::exists(&note)?)
    })());
    check(&mut ok, "read_dir", (|| {
        let mut names: Vec<String> = fs::read_dir(&a)?
            .map(|e| e.map(|e| {
                let dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                format!("{}{}", e.file_name().to_string_lossy(), if dir { "/" } else { "" })
            }))
            .collect::<Result<_, _>>()?;
        names.sort();
        println!("hello-std: fisiere: in {}: {:?}", a.display(), names);
        Ok(names == ["b/", "nou.txt"])
    })());
    check(&mut ok, "erorile", (|| {
        let missing = File::open(root.join("lipsa")).err().map(|e| (e.kind(), e.raw_os_error(), e.to_string()));
        println!("hello-std: fisiere: un fisier lipsa: {:?}", missing);
        let again = fs::create_dir(&a).err().map(|e| e.kind());
        let full = fs::remove_dir(&a).err().map(|e| e.kind());
        Ok(matches!(missing, Some((ErrorKind::NotFound, Some(3), _)))
            && again == Some(ErrorKind::AlreadyExists)
            && full == Some(ErrorKind::DirectoryNotEmpty))
    })());
    check(&mut ok, "path", (|| {
        let p = root.join("a").join("b").join("..").join("nou.txt");
        let c = fs::canonicalize(&p)?;
        Ok(c == nou
            && nou.extension().and_then(|e| e.to_str()) == Some("txt")
            && nou.file_stem().and_then(|e| e.to_str()) == Some("nou")
            && nou.parent() == Some(a.as_path())
            && PathBuf::from("/x/y").components().count() == 3
            && Path::new("/x").is_absolute()
            && Path::new("x").is_relative())
    })());
    check(&mut ok, "copy + remove_dir_all", (|| {
        let n = fs::copy(&nou, a.join("b").join("copie.txt"))?;
        fs::remove_dir_all(root)?;
        Ok(n == 5 && !fs::exists(root)?)
    })());
    if ok { 0 } else { 6 }
}

#[inline(never)]
/// One check of step 4: prints `da` or `GRESIT` with what was seen.
fn check4(ok: &mut bool, what: &str, good: bool, seen: String) {
    if good {
        println!("hello-std: fire: {} da", what);
    } else {
        println!("hello-std: fire: {} GRESIT ({})", what, seen);
        *ok = false;
    }
}

fn step4() -> i32 {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Barrier, Condvar, Mutex, OnceLock, RwLock};
    use std::thread;

    let mut ok = true;
    let cpus = thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    check4(&mut ok, "procesoare vazute", cpus >= 1, format!("{}", cpus));
    println!("hello-std: fire: {} procesoare", cpus);

    // 1. Threads that return values.
    let handles: Vec<_> = (0..4u64).map(|k| thread::spawn(move || (k * 1000..(k + 1) * 1000).sum::<u64>())).collect();
    let total: u64 = handles.into_iter().map(|h| h.join().unwrap_or(0)).sum();
    check4(&mut ok, "4 fire intorc sume", total == (0..4000u64).sum::<u64>(), format!("{}", total));

    // 2. A Mutex under contention.
    let counter = Arc::new(Mutex::new(0u64));
    let hs: Vec<_> = (0..4)
        .map(|_| {
            let c = Arc::clone(&counter);
            thread::spawn(move || {
                for _ in 0..20_000 {
                    *c.lock().unwrap() += 1;
                }
            })
        })
        .collect();
    for h in hs {
        let _ = h.join();
    }
    let n = *counter.lock().unwrap();
    check4(&mut ok, "Mutex 4 x 20000", n == 80_000, format!("{}", n));

    // 3. Condvar: 1000 hand-overs between two threads.
    let pair = Arc::new((Mutex::new(0u32), Condvar::new()));
    let p2 = Arc::clone(&pair);
    let other = thread::spawn(move || {
        let (m, cv) = &*p2;
        let mut turn = m.lock().unwrap();
        for _ in 0..500 {
            while *turn % 2 == 0 {
                turn = cv.wait(turn).unwrap();
            }
            *turn += 1;
            cv.notify_one();
        }
    });
    {
        let (m, cv) = &*pair;
        let mut turn = m.lock().unwrap();
        for _ in 0..500 {
            while *turn % 2 == 1 {
                turn = cv.wait(turn).unwrap();
            }
            *turn += 1;
            cv.notify_one();
        }
    }
    let _ = other.join();
    let turns = *pair.0.lock().unwrap();
    check4(&mut ok, "Condvar 1000 predari", turns == 1000, format!("{}", turns));

    // 4. A wait with a time limit that nobody ends.
    let (m, cv) = (Mutex::new(()), Condvar::new());
    let t0 = Instant::now();
    let (_g, res) = cv.wait_timeout(m.lock().unwrap(), Duration::from_millis(50)).unwrap();
    let waited = t0.elapsed();
    check4(
        &mut ok,
        "asteptare de 50 ms",
        res.timed_out() && waited >= Duration::from_millis(50) && waited < Duration::from_secs(2),
        format!("{:?}", waited),
    );

    // 5. thread_local!: a value of each thread, and its destructor when the thread ends.
    static DROPPED: AtomicUsize = AtomicUsize::new(0);
    struct Mark;
    impl Drop for Mark {
        fn drop(&mut self) {
            DROPPED.fetch_add(1, Ordering::SeqCst);
        }
    }
    thread_local! {
        static OWN: Cell<u64> = const { Cell::new(0) };
        static MARK: std::cell::RefCell<Option<Mark>> = const { std::cell::RefCell::new(None) };
    }
    OWN.with(|c| c.set(7));
    let hs: Vec<_> = (1..=5u64)
        .map(|k| {
            thread::spawn(move || {
                MARK.with(|m| *m.borrow_mut() = Some(Mark));
                for _ in 0..k {
                    OWN.with(|c| c.set(c.get() + 1));
                    thread::yield_now();
                }
                OWN.with(|c| c.get())
            })
        })
        .collect();
    let own: Vec<u64> = hs.into_iter().map(|h| h.join().unwrap_or(0)).collect();
    let main_own = OWN.with(|c| c.get());
    let dropped = DROPPED.load(Ordering::SeqCst);
    check4(
        &mut ok,
        "thread_local! al fiecarui fir",
        own == [1, 2, 3, 4, 5] && main_own == 7,
        format!("{:?}, principal {}", own, main_own),
    );
    check4(&mut ok, "destructorii thread_local! la final", dropped == 5, format!("{}", dropped));

    // 6. OnceLock: eight threads race, one value is made.
    static MADE: AtomicUsize = AtomicUsize::new(0);
    static ONCE: OnceLock<u64> = OnceLock::new();
    let hs: Vec<_> = (0..8u64)
        .map(|k| {
            thread::spawn(move || {
                *ONCE.get_or_init(|| {
                    MADE.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(20));
                    100 + k
                })
            })
        })
        .collect();
    let vals: Vec<u64> = hs.into_iter().map(|h| h.join().unwrap_or(0)).collect();
    let made = MADE.load(Ordering::SeqCst);
    check4(&mut ok, "OnceLock o singura data", made == 1 && vals.iter().all(|&v| v == vals[0]), format!("{} {:?}", made, vals));

    // 7. RwLock: readers together, one writer.
    let data = Arc::new(RwLock::new(Vec::<u32>::new()));
    let hs: Vec<_> = (0..4u32)
        .map(|k| {
            let d = Arc::clone(&data);
            thread::spawn(move || {
                let mut seen = 0usize;
                for i in 0..200 {
                    if i % 10 == k as usize {
                        d.write().unwrap().push(k);
                    } else {
                        seen = seen.max(d.read().unwrap().len());
                    }
                }
                seen
            })
        })
        .collect();
    for h in hs {
        let _ = h.join();
    }
    let len = data.read().unwrap().len();
    check4(&mut ok, "RwLock 4 fire", len == 80, format!("{}", len));

    // 8. A channel: three senders, one receiver.
    let (tx, rx) = mpsc::channel::<u64>();
    for k in 0..3u64 {
        let tx = tx.clone();
        thread::spawn(move || {
            for i in 0..1000u64 {
                let _ = tx.send(k * 1000 + i);
            }
        });
    }
    drop(tx);
    let got: Vec<u64> = rx.iter().collect();
    let sum: u64 = got.iter().sum();
    check4(&mut ok, "canal 3 x 1000", got.len() == 3000 && sum == (0..3000u64).sum::<u64>(), format!("{} {}", got.len(), sum));

    // 9. Scoped threads borrow local data; a Barrier; park / unpark; names.
    let mut parts = vec![0u64; 4];
    let barrier = Barrier::new(4);
    thread::scope(|s| {
        for (i, p) in parts.iter_mut().enumerate() {
            let b = &barrier;
            s.spawn(move || {
                b.wait();
                *p = (i as u64 + 1) * 10;
            });
        }
    });
    check4(&mut ok, "thread::scope si Barrier", parts == [10, 20, 30, 40], format!("{:?}", parts));
    let main_thread = thread::current();
    let named = thread::Builder::new()
        .name("ajutor".into())
        .spawn(move || {
            let name = thread::current().name().map(String::from);
            main_thread.unpark();
            name
        })
        .ok();
    thread::park_timeout(Duration::from_secs(5));
    let name = named.and_then(|h| h.join().ok()).flatten();
    check4(&mut ok, "nume si park / unpark", name.as_deref() == Some("ajutor"), format!("{:?}", name));

    // 10. Many threads one after another, joined and not joined: stacks are reused, so memory stays the same.
    let before = mem_used();
    for _ in 0..3 {
        for _ in 0..100 {
            let _ = thread::spawn(|| thread::yield_now()).join();
        }
        let detached: Vec<_> = (0..40).map(|_| thread::spawn(|| thread::sleep(Duration::from_millis(5)))).collect();
        drop(detached);
        thread::sleep(Duration::from_millis(100));
    }
    let after = mem_used();
    let grew = after.saturating_sub(before);
    check4(&mut ok, "420 de fire, stivele refolosite", grew < 200 * 1024 * 1024, format!("+{} MiB", grew >> 20));
    println!("hello-std: fire: memoria a crescut cu {} MiB", grew >> 20);

    if ok { 0 } else { 6 }
}

/// Memory in use (SYS_SYSINFO 0, second number), to see that stacks are reused.
fn mem_used() -> u64 {
    let mut out = [0u64; 7];
    let r: i64;
    // SAFETY: SYS_SYSINFO 0 writes 7 u64 into `out`; the kernel checks the buffer.
    unsafe {
        std::arch::asm!("syscall", inlateout("rax") 17i64 => r, in("rdi") 0u64, in("rsi") out.as_mut_ptr(),
                        in("rdx") 56u64, lateout("rcx") _, lateout("r11") _, options(nostack));
    }
    if r < 0 { 0 } else { out[1] }
}

fn deep(n: u64) -> u64 {
    let pad = black_box([n as u8; 1024]);
    if n == 0 { pad[0] as u64 } else { deep(n - 1) + pad[1] as u64 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    println!("hello-std: salut din std, argumentele {:?}", args);
    let code = match args.get(1).map(String::as_str) {
        Some("ceas") => step2(),
        Some("fire") => step4(),
        Some("fisiere") => step3(Path::new(args.get(2).map(String::as_str).unwrap_or("/acasa/std"))),
        Some("stiva") => {
            println!("hello-std: stiva: coboram 1 GiB");
            println!("hello-std: stiva: NU trebuia sa ajung aici ({})", deep(black_box(1 << 20)));
            5
        }
        _ => step1(&args),
    };
    std::process::exit(code);
}
