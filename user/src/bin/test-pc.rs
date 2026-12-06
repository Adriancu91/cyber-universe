//! Coada #79 (P6-TUF-80): the desktop's way to `test-pc` (the check-up of this computer, read only; the report on the
//! stick). The launcher and the help pages start programs without arguments, so this one opens a terminal with
//! `test-pc` typed in and leaves; the report scrolls by in that terminal.
#![no_std]
#![no_main]

use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(16 * 1024);

fn main() -> i64 {
    let r = cyber_user::spawn_with("/bin/terminal", "test-pc");
    if r < 0 {
        println!("test-pc: nu pot porni terminalul: {}", error_text(r));
        return 1;
    }
    0
}
