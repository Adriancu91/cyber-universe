//! How long a new page takes to start, with the prelude already compiled (22 Dec 2026):
//! `cargo run --release --example pornire [-- <pages>]`, from `navigator/pagina/`. The first page compiles the prelude
//! and is not counted; then each new page is made, loaded and dropped. Prints the best and the mean (ms).

use cyber_pagina::arbore::Arbore;
use cyber_pagina::{Limits, Page};
use std::time::Instant;

fn page(cache: &mut Option<cyber_pagina::Prelude>) -> f64 {
    let t0 = Instant::now();
    let mut tree = Arbore::new(true);
    tree.world.url = "https://exemplu.ro/".into();
    tree.open("<!doctype html><title>pornire</title><body><p>text</p>");
    let mut page = Page::with_prelude(tree, Limits::default(), cache).expect("the prelude runs");
    page.load();
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    drop(page);
    ms
}

/// A page after the first (apart, so that a profiler can count only these: `--toggle-collect=*next_page*`).
#[inline(never)]
fn next_page(cache: &mut Option<cyber_pagina::Prelude>) -> f64 {
    page(cache)
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(20);
    let mut cache = None;
    let first = page(&mut cache);
    let times: Vec<f64> = (0..n).map(|_| next_page(&mut cache)).collect();
    let best = times.iter().copied().fold(f64::INFINITY, f64::min);
    let mean = times.iter().sum::<f64>() / n.max(1) as f64;
    println!("prima pagina {first:.1} ms · urmatoarele: cea mai buna {best:.1} ms, media {mean:.1} ms ({n} pagini)");
}
