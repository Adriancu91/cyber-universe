//! Opens an HTML file with its scripts and prints what they log: `cargo run --release --example pagina -- file.html`.
//! `FONT=file.ttf` gives letters to `<canvas>` (for the usual families). `INTRARE=1`: the boxes have places, and the page may press keys itself
//! (`__intrare.key('down', 'a', 'KeyA')`), to try editors and menus.
#[path = "comun/litere.rs"]
mod litere;

use cyber_pagina::arbore::Arbore;
use cyber_pagina::{Limits, Page};

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

fn main() {
    let run = || {
        let file = std::env::args().nth(1).expect("an HTML file");
        let text = std::fs::read_to_string(&file).expect("readable");
        let mut tree = Arbore::new(true);
        tree.world.url = format!("file://{}", std::fs::canonicalize(&file).unwrap().display());
        tree.world.now_ms = Some(now);
        tree.world.styled = true;
        let input = std::env::var_os("INTRARE").is_some();
        tree.world.laid = input;
        tree.world.load = Some(|u| {
            let body = std::fs::read_to_string(u.strip_prefix("file://")?).ok()?;
            Some(cyber_pagina::Resource { url: String::new(), content_type: if u.ends_with(".xml") { "application/xml" } else { "text/html" }.into(), body })
        });
        if let Some(b) = std::env::var("FONT").ok().and_then(|f| std::fs::read(f).ok()) {
            for (i, family) in ["sans-serif", "arial", "helvetica", "serif", "monospace"].iter().enumerate() {
                litere::add(u32::MAX - i as u32, family, &b);
            }
            tree.world.letters = Some(cyber_pagina::arbore::Letters { add: litere::add, drop: litere::drop, shape: litere::shape });
        }
        tree.open(&text);
        let mut cache = None;
        let t = std::time::Instant::now();
        if std::env::var("AGAIN").is_ok() {
            let _ = Page::with_prelude(Arbore::new(true), Limits::default(), &mut cache);
            eprintln!("first page: {:?}", t.elapsed());
        }
        let t = std::time::Instant::now();
        let limits = Limits { max_steps: 10_000_000_000, ..Limits::default() };
        let mut page = match Page::with_prelude(tree, limits, &mut cache) {
            Ok(p) => p,
            Err(e) => return println!("prelude: {e:?}"),
        };
        eprintln!("prelude: {:?}", t.elapsed());
        if input {
            page.enable_test_input();
        }
        page.load();
        while let Some(ms) = page.next_timer() {
            std::thread::sleep(std::time::Duration::from_secs_f64(ms / 1000.0));
            page.run_timer();
            for l in page.page_mut().world.lines.drain(..) {
                println!("{l}");
            }
        }
        for l in page.page_mut().world.lines.drain(..) {
            println!("{l}");
        }
        eprintln!("all: {:?}", t.elapsed());
    };
    std::thread::Builder::new().stack_size(256 << 20).spawn(run).unwrap().join().unwrap();
}
