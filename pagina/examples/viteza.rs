//! The fixed set of speed scripts of the page (16 Dec 2026; do not change the scripts):
//! `cargo run --release --example viteza [-- <filter> ...]`, from `navigator/pagina/`. Each script of `bench/` runs
//! 5 times in a new page; the best time counts, without the start of the page. The figure is the sum (ms).
use cyber_pagina::arbore::Arbore;
use cyber_pagina::{Limits, Page};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static CLOCK: AtomicU64 = AtomicU64::new(1_000_000);

/// A clock that jumps to the next timer, so that waiting costs nothing.
fn now() -> f64 {
    CLOCK.load(Ordering::Relaxed) as f64
}

fn run() {
    let filters: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("bench");
    let mut files: Vec<_> = std::fs::read_dir(&dir).expect("bench/").flatten().map(|e| e.path()).collect();
    files.retain(|p| p.extension().is_some_and(|x| x == "js"));
    files.sort();
    let (mut total, mut cache) = (0.0, None);
    for p in files {
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        let src = std::fs::read_to_string(&p).expect("script");
        let src = format!("const check = (ok) => console.log(ok ? 'bine' : 'gresit');\n{src}");
        let mut best = f64::INFINITY;
        for _ in 0..5 {
            let mut tree = Arbore::new(true);
            tree.world.url = "https://exemplu.ro/".into();
            tree.world.now_ms = Some(now);
            tree.open("<!doctype html><title>viteza</title><body>");
            let limits = Limits { max_steps: 10_000_000_000, ..Limits::default() };
            let mut page = Page::with_prelude(tree, limits, &mut cache).expect("the prelude runs");
            page.load();
            let t0 = Instant::now();
            let r = page.run_script(&src, &name);
            while let Some(ms) = page.next_timer() {
                CLOCK.fetch_add(ms.ceil() as u64, Ordering::Relaxed);
                page.run_timer();
            }
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let lines: Vec<String> = page.page_mut().world.lines.drain(..).collect();
            if r.is_err() || lines != ["bine"] {
                println!("EROARE {name}: {r:?} {lines:?}");
                std::process::exit(1);
            }
            best = best.min(ms);
        }
        println!("{name:20} {best:9.1} ms");
        total += best;
    }
    println!("VITEZA total {total:.0} ms");
}

fn main() {
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
