//! P6-TUF-89: a plain Rust program on the real `std`. `hello-std unu doi` = step 1 (args, Vec, HashMap, a big
//! allocation); `hello-std ceas` = step 2 (Instant, SystemTime, sleep, a line from stdin); `hello-std stiva` = a stack
//! overflow, which must end the program with a page fault (the free gap the kernel keeps under every region);
//! `hello-std fisiere <folder>` = step 3 (std::fs and std::path in a folder that must not exist yet).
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
fn deep(n: u64) -> u64 {
    let pad = black_box([n as u8; 1024]);
    if n == 0 { pad[0] as u64 } else { deep(n - 1) + pad[1] as u64 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    println!("hello-std: salut din std, argumentele {:?}", args);
    let code = match args.get(1).map(String::as_str) {
        Some("ceas") => step2(),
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
