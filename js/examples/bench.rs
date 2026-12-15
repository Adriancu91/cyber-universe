//! The fixed set of 10 speed scripts (centre's note of 15 Dec 2026; do not change the scripts):
//! `cargo run --release --example bench [-- <filter> ...]`, from `navigator/js/`. Each script of `bench/` runs
//! 5 times in a fresh engine; the best time counts. The figure is the sum of the best times (ms).
use cyber_js::{Engine, Host, Limits};
use std::time::Instant;

struct H;
impl Host for H {}

fn main() {
    let filters: Vec<String> = std::env::args().skip(1).collect();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("bench");
    let mut files: Vec<_> = std::fs::read_dir(&dir).expect("bench/").flatten().map(|e| e.path()).collect();
    files.retain(|p| p.extension().is_some_and(|x| x == "js"));
    files.sort();
    let mut total = 0.0;
    for p in files {
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        let src = std::fs::read_to_string(&p).expect("script");
        let mut best = f64::INFINITY;
        for _ in 0..5 {
            let mut e = Engine::new(H, Limits { max_steps: 2_000_000_000, ..Limits::default() });
            let t0 = Instant::now();
            let r = e.eval_script(&src, &name).and_then(|_| e.run_jobs());
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if let Err(err) = r {
                println!("EROARE {name}: {err:?}");
                std::process::exit(1);
            }
            best = best.min(ms);
        }
        println!("{name:20} {best:9.1} ms");
        total += best;
    }
    println!("BENCH total {total:.0} ms");
}
