//! P6-678 (C-215 (B), the menu's "Kronos" category): "Modele Kronos" in the menu. The menu starts programs without
//! arguments, so this one starts `kronos --fereastra-modele` (the chat window, opened with the list of the models on the
//! disks: Up / Down, Enter opens the chosen one, Esc goes back to the chat) and leaves. As `kronos-chat`.
#![no_std]
#![no_main]

use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(16 * 1024);

fn main() -> i64 {
    let r = cyber_user::spawn_with("/bin/kronos", "--fereastra-modele");
    if r < 0 {
        println!("kronos-modele: nu pot porni kronos: {}", error_text(r));
        return 1;
    }
    0
}
