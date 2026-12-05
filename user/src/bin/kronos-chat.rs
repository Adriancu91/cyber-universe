//! Coada #42 (P6-TUF-44): the desktop's way into the Kronos chat window. The launcher and the help pages start
//! programs without arguments, so this one starts `kronos --fereastra` (the default model on the stick, the history
//! `/usb/kronos/conversatie.txt`) and leaves.
#![no_std]
#![no_main]

use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(16 * 1024);

fn main() -> i64 {
    let r = cyber_user::spawn_with("/bin/kronos", "--fereastra");
    if r < 0 {
        println!("kronos-chat: nu pot porni kronos: {}", error_text(r));
        return 1;
    }
    0
}
