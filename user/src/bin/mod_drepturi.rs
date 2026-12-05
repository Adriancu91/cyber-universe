//! Program of the test module `drepturi` (tests/modules/drepturi, P6-TUF-27): tries each kind of right once and prints
//! `drepturi-modul: <what>: permis|refuzat`, so the scenario sees which of them the kernel gave the module.
#![no_std]
#![no_main]

use cyber_user::{E_DENIED, E_NOT_FOUND, println};

cyber_user::entry!(main);

/// A path: refused = denied or hidden ("no such file").
fn say(what: &str, r: i64) {
    let word = if r == E_DENIED || r == E_NOT_FOUND { "refuzat" } else { "permis" };
    println!("drepturi-modul: {}: {}", what, word);
}

/// A call group: refused only when the kernel says denied (no sound card or no network is another error).
fn say_call(what: &str, r: i64) {
    println!("drepturi-modul: {}: {}", what, if r == E_DENIED { "refuzat" } else { "permis" });
}

fn write(path: &str) -> i64 {
    let _ = cyber_user::remove(path);
    let r = cyber_user::create(path, false);
    if r < 0 {
        return r;
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return fd;
    }
    let n = cyber_user::write(fd as u64, b"scris de modul\n");
    cyber_user::close(fd);
    n
}

fn main() -> i64 {
    let _ = cyber_user::create("/disk/modules/drepturi/date", true);
    say("datele lui", write("/disk/modules/drepturi/date/note.txt"));
    let fd = cyber_user::open("/disk/documente/a.txt");
    if fd >= 0 {
        cyber_user::close(fd);
    }
    say("citire documente", fd);
    say("scriere documente", write("/disk/documente/b.txt"));
    let mut probe = [0u8; 64];
    say("dosarul config", cyber_user::list("/disk/config", &mut probe));
    say("secretul github", cyber_user::open("/disk/github.token"));
    say("drepturile aprobate", cyber_user::open("/disk/modules/drepturi.drepturi"));
    say_call("retea", cyber_user::net::resolve("test.cyber.local").map(|_| 0).unwrap_or_else(|e| e));
    say_call("sunet", cyber_user::audio_volume(50).map(|_| 0).unwrap_or_else(|e| e));
    let child = cyber_user::spawn("/bin/hello");
    if child >= 0 {
        cyber_user::wait(child);
    }
    say_call("procese", child);
    0
}
