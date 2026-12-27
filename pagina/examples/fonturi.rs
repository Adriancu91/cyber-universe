//! The names that pages see for font files (Local Font Access): `cargo run --release --example fonturi -- file.ttf ...`.
//! One line a font: PostScript name | full name | family | style.

fn main() {
    for f in std::env::args().skip(1) {
        let bytes = std::fs::read(&f).unwrap_or_default();
        for n in cyber_pagina::fonturi::names(&bytes) {
            println!("{f}: {} | {} | {} | {}", n.postscript, n.full, n.family, n.style);
        }
    }
}
