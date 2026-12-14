//! Runs JavaScript files as scripts: `cargo run --example run -- <file> ...` (print() goes to stdout).
use cyber_js::{Engine, Host, Limits};
struct H;
impl Host for H {
    fn print(&mut self, t: &str) {
        println!("{t}");
    }
}
fn main() {
    let mut e = Engine::new(H, Limits::default());
    for a in std::env::args().skip(1) {
        let src = std::fs::read_to_string(&a).unwrap_or_default();
        if let Err(err) = e.eval_script(&src, &a).and_then(|_| e.run_jobs()) {
            println!("ERR {a}: {err:?}");
        }
    }
}
