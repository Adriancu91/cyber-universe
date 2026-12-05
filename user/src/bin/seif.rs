//! Seif (P6-TUF-28, coada #26): the vault for passwords and keys, from the terminal.
//!   seif stare                      no vault / closed / open (and the names inside when open)
//!   seif creeaza [--test]           a new vault, asking for the password twice (--test: 1 MiB, only for the QEMU test)
//!   seif deschide                   asks for the password and opens it (the key stays in the kernel)
//!   seif inchide                    wipes the key and the values from memory
//!   seif importa                    moves the plain secret files (github.token, claude.key, ...) into the vault: each
//!                                   is put in, read back through the vault, then overwritten with zeros and deleted
//!   seif lista                      the names inside (never the values)
//!   seif schimba-parola             a new password (new salt, the same secrets)
//! `--parola-din <fisier>` reads the password from a file instead of the keyboard (tests only: a test password, never
//! a real one). The values never pass through this program except while importing a file it already reads.
//! A forgotten password means a lost vault: tokens and keys can be made again on GitHub or at Anthropic.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::{error_text, println, rights, seif};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

/// The secret files the OS knows (kernel `proc::rights::SECRET_*`).
const SECRETS: [&str; 4] = ["github.token", "claude.key", "claude.cheie", "remote.cheie"];
const DIRS: [&str; 3] = ["/usb", "/disk", "/etc"];

fn read_all(path: &str) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    buf.fill(0);
    Some(out)
}

fn password(args: &[&str], prompt: &str) -> Option<Vec<u8>> {
    if let Some(i) = args.iter().position(|a| *a == "--parola-din") {
        let mut p = read_all(args.get(i + 1)?)?;
        while p.last().is_some_and(|c| *c == b'\n' || *c == b'\r') {
            p.pop();
        }
        return Some(p);
    }
    println!("{}", prompt);
    let mut buf = [0u8; 256];
    let n = cyber_user::read_line(&mut buf);
    if n <= 0 {
        return None;
    }
    let p = buf[..n as usize].to_vec();
    buf.fill(0);
    Some(p)
}

fn import() -> i64 {
    let mut moved = 0;
    for dir in DIRS {
        for name in SECRETS {
            let path = alloc::format!("{}/{}", dir, name);
            if rights::ask_secret(&path) != 0 || cyber_user::stat(&path) < 0 {
                continue;
            }
            let Some(mut value) = read_all(&path) else { continue };
            let r = seif::put(&path, &value);
            if r < 0 {
                println!("seif: {}: nu a intrat in seif ({}); fisierul ramane", path, error_text(r));
                value.fill(0);
                continue;
            }
            // Overwrite the plain file with zeros, delete it, then read the secret back through the vault.
            let fd = cyber_user::open(&path);
            if fd >= 0 {
                let zeros = alloc::vec![0u8; value.len()];
                cyber_user::write(fd as u64, &zeros);
                cyber_user::close(fd);
            }
            let removed = cyber_user::remove(&path);
            let back = read_all(&path);
            let same = back.as_deref() == Some(&value[..]);
            value.fill(0);
            if removed < 0 || !same {
                println!("seif: {}: ATENTIE: verificarea a esuat (sters {}, citit inapoi {})", path, removed >= 0, same);
                return 1;
            }
            println!("seif: {} mutat in seif (fisierul text sters, citirea din seif verificata)", path);
            moved += 1;
        }
    }
    println!("seif: {} secrete mutate", moved);
    0
}

fn list() -> i64 {
    let mut buf = [0u8; 4096];
    let n = seif::list(&mut buf);
    if n < 0 {
        println!("seif: {}", error_text(n));
        return 1;
    }
    let text = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
    if text.is_empty() {
        println!("seif: gol");
    }
    for l in text.lines() {
        println!("seif:   {}", l);
    }
    0
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let check = |r: i64, ok: &str| -> i64 {
        if r < 0 {
            println!("seif: {}", error_text(r));
            1
        } else {
            println!("seif: {}", ok);
            0
        }
    };
    match args.first().copied() {
        None | Some("stare") => {
            let s = seif::status();
            println!("seif: {}", ["nu exista niciun seif", "inchis", "deschis"].get(s.max(0) as usize).unwrap_or(&"?"));
            if s == 2 { list() } else { 0 }
        }
        Some("creeaza") => {
            println!("seif: ATENTIE: o parola uitata inseamna seif pierdut (tokenurile se pot face din nou)");
            let Some(mut p) = password(&args, "Parola noua:") else { return 1 };
            if args.iter().all(|a| *a != "--parola-din") {
                let Some(mut again) = password(&args, "Inca o data:") else { return 1 };
                let same = again == p;
                again.fill(0);
                if !same {
                    p.fill(0);
                    println!("seif: parolele nu sunt la fel");
                    return 1;
                }
            }
            if p.len() < 8 {
                p.fill(0);
                println!("seif: parola are nevoie de cel putin 8 caractere");
                return 1;
            }
            let m = if args.contains(&"--test") { 1024 } else { 0 };
            let r = seif::create(&p, m);
            p.fill(0);
            check(r, "creat si deschis")
        }
        Some("deschide") => {
            let Some(mut p) = password(&args, "Parola seifului:") else { return 1 };
            let r = seif::open(&p);
            p.fill(0);
            check(r, &alloc::format!("deschis ({} secrete)", r.max(0)))
        }
        Some("inchide") => check(seif::close(), "inchis (cheia stearsa din memorie)"),
        Some("importa") => import(),
        Some("lista") => list(),
        Some("schimba-parola") => {
            let Some(mut p) = password(&args, "Parola noua:") else { return 1 };
            let r = seif::change_password(&p);
            p.fill(0);
            check(r, "parola schimbata")
        }
        _ => {
            println!("folosire: seif [stare] | creeaza | deschide | inchide | importa | lista | schimba-parola");
            2
        }
    }
}
