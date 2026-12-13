//! P6-TUF-89: a plain Rust program on the real `std`. `hello-std unu doi` = step 1 (args, Vec, HashMap, a big
//! allocation); `hello-std ceas` = step 2 (Instant, SystemTime, sleep, a line from stdin); `hello-std stiva` = a stack
//! overflow, which must end the program with a page fault (the free gap the kernel keeps under every region).
use std::collections::HashMap;
use std::hint::black_box;
use std::io::BufRead;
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

#[inline(never)]
fn deep(n: u64) -> u64 {
    let pad = black_box([n as u8; 1024]);
    if n == 0 { pad[0] as u64 } else { deep(n - 1) + pad[1] as u64 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    println!("hello-std: salut din std, argumentele {:?}", args);
    let code = match args.get(1).map(String::as_str) {
        Some("ceas") => step2(),
        Some("stiva") => {
            println!("hello-std: stiva: coboram 1 GiB");
            println!("hello-std: stiva: NU trebuia sa ajung aici ({})", deep(black_box(1 << 20)));
            5
        }
        _ => step1(&args),
    };
    std::process::exit(code);
}
