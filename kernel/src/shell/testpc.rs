//! `test-pc` (P6-TUF-80, coada #79 of the TUF lab = U8 "testeaza orice PC in 2 minute"): one report about the computer
//! the stick started: the system (as "Despre"), the processors, a memory test, every disk (its health, how fast it reads,
//! how its partitions are mounted), the devices and the ones without a driver, the temperatures, the network, the sound.
//! Reads only: nothing is written on the computer's disks (they are mounted for writing only with `cyber.rw`, which a
//! foreign computer does not have, and this command writes only the report, on the stick). The memory test writes only
//! free memory frames taken for the test and given back. The report goes to `/usb/raport/test-pc-AAAALLZZ-N.txt` and,
//! when there is a network and a token, to the hub (as every report: `gh-trimite --rapoarte`).
//! In the automatic list of the stick (`auto/teste.txt`) it runs at start-up with nothing to press.
//! Inspiration (ideas only): the hardware check-up programs of repair shops (a summary first, then the details).

use alloc::{format, string::String, vec::Vec};

/// The memory tested at most (MiB), and never more than a quarter of the free memory.
const MEMORY_MAX_MIB: u64 = 512;
/// Each disk is read for at most this long or this much (the start of the disk, read only).
const DISK_READ_MS: u64 = 3000;
const DISK_READ_MAX: u64 = 256 << 20;
/// A temperature from here up is a warning.
const HOT_C: i64 = 90;

fn now() -> u64 {
    crate::time::uptime_ms().unwrap_or(0)
}

/// Writes patterns into free memory frames and reads them back: (MiB tested, errors, ms).
fn memory_test() -> (u64, u64, u64) {
    use crate::mem::{frame, map::PAGE_SIZE};
    let t0 = now();
    let free = frame::free_frames();
    let want = (free / 4).min(MEMORY_MAX_MIB * 1024 * 1024 / PAGE_SIZE);
    let mut frames = Vec::with_capacity(want as usize);
    while (frames.len() as u64) < want {
        let Some(f) = frame::alloc_frame() else { break };
        if frame::pinned_by(f).is_some() {
            continue; // a page a card writes to: never touched (and never given out, see the frame test)
        }
        frames.push(f);
    }
    let words = (PAGE_SIZE / 8) as usize;
    let mut errors = 0u64;
    for pass in 0..2u64 {
        for &f in &frames {
            // SAFETY: the frame was just allocated to this test, nothing else uses it; reachable through the HHDM.
            let p = crate::mem::map::phys_to_virt(f) as *mut u64;
            for i in 0..words {
                // Pass 0: each word holds its own address; pass 1: the inverse (every bit flips).
                let v = (f + i as u64 * 8) ^ if pass == 1 { u64::MAX } else { 0 };
                // SAFETY: inside the frame.
                unsafe { p.add(i).write_volatile(v) };
            }
        }
        for &f in &frames {
            let p = crate::mem::map::phys_to_virt(f) as *const u64;
            for i in 0..words {
                let v = (f + i as u64 * 8) ^ if pass == 1 { u64::MAX } else { 0 };
                // SAFETY: inside the frame written above.
                if unsafe { p.add(i).read_volatile() } != v {
                    errors += 1;
                }
            }
        }
    }
    let mib = frames.len() as u64 * PAGE_SIZE / (1024 * 1024);
    for f in frames {
        frame::free_frame(f);
    }
    (mib, errors, now() - t0)
}

/// A rough speed of one processor: millions of simple steps per second (for comparing computers, not a benchmark).
fn cpu_speed() -> u64 {
    let t0 = now();
    let (mut x, mut steps) = (0x9E37_79B9_7F4A_7C15u64, 0u64);
    while now() - t0 < 300 {
        for _ in 0..100_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
        }
        steps += 100_000;
    }
    core::hint::black_box(x);
    steps / (now() - t0).max(1) / 1000
}

/// Whether a row has a temperature ("45 C") at or above `HOT_C`.
fn hot(text: &str) -> bool {
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || c == '\t' || c == ':' || c == ',').filter(|w| !w.is_empty()).collect();
    words.windows(2).any(|w| w[1].starts_with('C') && w[0].parse::<i64>().is_ok_and(|n| n >= HOT_C))
}

/// The report's text and the list of what needs attention.
pub fn build() -> (String, Vec<String>) {
    let t0 = now();
    let mut out = String::new();
    let mut warn: Vec<String> = Vec::new();
    let stamp = crate::drivers::rtc::now()
        .map(|t| format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute))
        .unwrap_or_else(|| String::from("ora necunoscuta"));
    out += &format!("data: {}\n", stamp);

    out += "\n-- Sistemul --\n";
    for l in crate::hw::despre::lines() {
        out += &format!("{}\n", l);
    }

    out += "\n-- Procesorul --\n";
    out += &format!("{}; {} procesoare pornite; ~{} milioane de pasi simpli pe secunda pe unul\n", super::cpu_name(), crate::arch::x86_64::smp::online(), cpu_speed());

    out += "\n-- Memoria --\n";
    let (mib, errors, ms) = memory_test();
    {
        use crate::mem::{frame, map::PAGE_SIZE};
        let total = (frame::free_frames() + frame::used_frames()) * PAGE_SIZE / (1024 * 1024);
        out += &format!("{} MiB in total; testati {} MiB (scris si citit de 2 ori) in {} ms: {} erori\n", total, mib, ms, errors);
    }
    if errors > 0 {
        warn.push(format!("memoria: {} erori la test", errors));
    }

    out += "\n-- Discurile (doar citire) --\n";
    let disks = crate::block::list_text();
    if disks.is_empty() {
        out += "niciun disc vazut\n";
    }
    for row in disks.lines() {
        let f: Vec<&str> = row.split('\t').collect();
        match f.as_slice() {
            ["disc", i, name, model, sectors] => {
                let i: usize = i.parse().unwrap_or(usize::MAX);
                let mib = sectors.parse::<u64>().unwrap_or(0) * 512 / (1 << 20);
                let size = if mib >= 1024 { format!("{} GiB", mib / 1024) } else { format!("{} MiB", mib) };
                out += &format!("disc {} ({}): {}, {}\n", i, name, model, size);
                let health = crate::block::health_text(i).unwrap_or_default();
                for h in health.lines() {
                    let hf: Vec<&str> = h.splitn(3, '\t').collect();
                    if hf[0] == "verdict" {
                        let verdict = hf.get(1).copied().unwrap_or("?");
                        let why = hf.get(2).copied().unwrap_or("").trim();
                        out += &format!("  sanatatea: {}{}\n", verdict, if why.is_empty() { String::new() } else { format!(" ({})", why) });
                        if verdict == "atentie" || verdict == "rau" {
                            warn.push(format!("discul {} ({}): sanatatea {}", i, model, verdict));
                        }
                    } else if h.to_lowercase().contains("temperatur") {
                        out += &format!("  {}\n", h.replace('\t', ": "));
                        if hot(h) {
                            warn.push(format!("discul {}: fierbinte ({})", i, h.replace('\t', " ")));
                        }
                    }
                }
                match crate::block::read_speed(i, DISK_READ_MAX, DISK_READ_MS) {
                    Some((bytes, ms)) if ms > 0 => {
                        out += &format!("  citire: {} MiB in {} ms = {} MiB/s (inceputul discului)\n", bytes >> 20, ms, (bytes >> 20) * 1000 / ms)
                    }
                    Some(_) => out += "  citire: prea putin de citit\n",
                    None => {
                        out += "  citire: EROARE\n";
                        warn.push(format!("discul {}: eroare la citire", i));
                    }
                }
            }
            ["parte", _, n, table, kind, _, sectors, content, rw, at] => {
                let mib = sectors.parse::<u64>().unwrap_or(0) * 512 / (1 << 20);
                let how = match (*at, *rw) {
                    ("-", _) => String::from("nemontata"),
                    (a, "da") => format!("montata la {} cu scriere (cyber.rw)", a),
                    (a, _) => format!("montata la {} doar pentru citire", a),
                };
                out += &format!("  partitia {} ({} {}): {}, {} MiB, {}\n", n, table, kind, content, mib, how);
            }
            _ => {}
        }
    }

    out += "\n-- Dispozitivele --\n";
    let devices = crate::hw::dispozitive::lines();
    let (pci, usb) = (devices.iter().filter(|l| l.starts_with("pci\t")).count(), devices.iter().filter(|l| l.starts_with("usb\t")).count());
    out += &format!("{} functii PCI, {} dispozitive USB\n", pci, usb);
    let missing: Vec<String> = devices
        .iter()
        .filter(|l| (l.starts_with("pci\t") || l.starts_with("usb\t")) && l.contains("fara driver"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            format!("{} {} {} - {}", f[0], f.get(2).unwrap_or(&""), f.get(3).unwrap_or(&""), f.get(4).unwrap_or(&""))
        })
        .collect();
    if missing.is_empty() {
        out += "fara driver: niciunul\n";
    } else {
        out += &format!("fara driver ({}):\n", missing.len());
        for m in &missing {
            out += &format!("  {}\n", m);
        }
    }

    out += "\n-- Temperaturile --\n";
    let temp = crate::hw::temp::line();
    out += &format!("{}\n", temp);
    if let Ok(r) = crate::hw::temp::read()
        && let Some(t) = r.package.or(r.core.map(|c| c.1))
        && t as i64 >= HOT_C
    {
        warn.push(format!("procesorul: {} C", t));
    }

    out += "\n-- Reteaua --\n";
    out += &match crate::net::config() {
        Some(c) if c.ip != [0, 0, 0, 0] => String::from("placa cu driver, are adresa (DHCP)\n"),
        Some(_) => String::from("placa cu driver, fara adresa (cablu? DHCP?)\n"),
        None => String::from("nicio placa de retea cu driver\n"),
    };
    out += "\n-- Sunetul --\n";
    out += &format!("{}\n", crate::drivers::hda::state());

    out += "\n-- Ce s-a scris --\n";
    out += "test-pc scrie doar acest raport, pe stick (raport/); discurile calculatorului fara cyber.rw sunt montate doar pentru citire; memoria testata a fost data inapoi\n";
    let verdict = if warn.is_empty() { String::from("BUN") } else { format!("ATENTIE ({})", warn.len()) };
    let head = format!("== Testul calculatorului (test-pc) ==\nverdict: {}\n{}durata: {} s\n", verdict, warn.iter().map(|w| format!("  - {}\n", w)).collect::<String>(), (now() - t0).div_ceil(1000));
    (head + &out, warn)
}

/// `test-pc [--fara-hub]`: builds the report, prints it, writes it on the stick, sends it to the hub.
pub fn command(args: &[&str], out: &mut dyn FnMut(&str)) {
    let send = match args {
        [] => true,
        ["--fara-hub"] => false,
        _ => {
            out("folosire: test-pc [--fara-hub]   (testeaza calculatorul ~1 minut, doar citire; raportul pe stick)\n");
            return;
        }
    };
    out("test-pc: citesc sistemul, testez memoria si discurile (doar citire)...\n");
    let (text, warn) = build();
    for l in text.lines() {
        out(&format!("test-pc: {}\n", l));
    }
    match super::raport::write_named("test-pc-", &text) {
        Ok(path) => {
            out(&format!("test-pc: raportul in {}\n", path));
            if send {
                super::raport::send_to_hub();
            }
        }
        Err(e) => out(&format!("test-pc: raportul nu s-a scris ({}); il ai doar pe ecran\n", e)),
    }
    out(&format!("test-pc: gata: {}\n", if warn.is_empty() { String::from("BUN") } else { format!("ATENTIE: {}", warn.join("; ")) }));
}
