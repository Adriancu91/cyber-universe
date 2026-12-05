//! A small Rust file for the editor test (P6-TUF-20).
use core::fmt;

/* a block comment
   on two lines */
pub struct Punct {
    x: i32,
    y: i32,
}

fn vechi(p: &Punct) -> i32 {
    let s = "un sir cu // fara comentariu";
    let c = 'a';
    println!("{} {}", s, c);
    p.x * 2 + p.y + 0x1F
}

fn main() {
    let p = Punct { x: 3, y: 4 };
    let _ = vechi(&p) + vechi(&p);
}
