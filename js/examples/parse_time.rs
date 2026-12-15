//! How long reading a JavaScript file takes: `cargo run --release --example parse_time -- <file> [times]`.
use cyber_js::{Engine, Host, Limits};
struct H;
impl Host for H {}
fn main() {
    let f = std::env::args().nth(1).expect("a file");
    let n: u32 = std::env::args().nth(2).and_then(|n| n.parse().ok()).unwrap_or(20);
    let src = std::fs::read_to_string(&f).expect("readable");
    let run = move || {
        let mut e = Engine::new(H, Limits::default());
        let t = std::time::Instant::now();
        for _ in 0..n {
            e.check_syntax(&src, false).expect("valid");
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
        println!("{ms:.1} ms, {:.1} MB/s", src.len() as f64 / 1e3 / ms);
    };
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
