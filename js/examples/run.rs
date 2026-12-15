//! Runs JavaScript files: `cargo run --example run -- [-m] <file> ...` (print() goes to stdout).
//! With `-m` the files run as modules; imports are read relative to the importing file.
use cyber_js::{Engine, Host, Limits};
use std::path::Path;
struct H;
impl Host for H {
    fn print(&mut self, t: &str) {
        println!("{t}");
    }
    /// `TZ=Europe/Bucharest` gives the local time zone.
    fn time_zone(&mut self) -> Option<String> {
        std::env::var("TZ").ok()
    }
    fn load_module(&mut self, specifier: &str, referrer: &str) -> Option<(String, String)> {
        let dir = Path::new(referrer).parent().unwrap_or(Path::new("."));
        let p = dir.join(specifier);
        let src = std::fs::read_to_string(&p).ok()?;
        let name = std::fs::canonicalize(&p).ok()?.to_string_lossy().into_owned();
        Some((name, src))
    }
}
fn main() {
    let mut e = Engine::new(H, Limits::default());
    let mut module = false;
    for a in std::env::args().skip(1) {
        if a == "-m" {
            module = true;
            continue;
        }
        let src = std::fs::read_to_string(&a).unwrap_or_default();
        let name = std::fs::canonicalize(&a).map(|p| p.to_string_lossy().into_owned()).unwrap_or(a.clone());
        if std::env::var("DUMP").is_ok() {
            println!("{}", e.disassemble(&src).unwrap_or_default());
            continue;
        }
        let r = if module { e.eval_module(&src, &name) } else { e.eval_script(&src, &name) };
        if let Err(err) = r.and_then(|_| e.run_jobs()) {
            println!("ERR {a}: {err:?}");
        }
    }
}
