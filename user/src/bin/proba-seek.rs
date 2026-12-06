//! P6-TUF-86 (scenario `fs-seek`): checks SYS_SEEK and SYS_TRUNCATE from a program, on the folder given as argument
//! (`proba-seek /disk/seek`). Exits with 0 only if every check passed; one line per check on the console.
//! What a log-structured store needs: append at the end, read at a position, cut a torn tail off, grow with zeros.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec, vec::Vec};
use cyber_user::{E_INVALID, close, create, open, println, read, seek, truncate, write};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

/// Byte `i` of the test pattern.
fn pat(i: usize) -> u8 {
    ((i * 31) ^ (i >> 9)) as u8
}

fn read_all(fd: i64, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len + 16];
    let mut got = 0;
    while got < out.len() {
        let n = read(fd, &mut out[got..]);
        if n <= 0 {
            break;
        }
        got += n as usize;
    }
    out.truncate(got);
    out
}

fn main() -> i64 {
    let dir = cyber_user::args().nth(1).unwrap_or("/disk/seek");
    let _ = create(dir, true);
    let path: String = format!("{}/jurnal.bin", dir);
    if create(&path, false) < 0 {
        println!("proba-seek: nu pot crea {}", path);
        return 1;
    }
    let fd = open(&path);
    if fd < 0 {
        println!("proba-seek: nu pot deschide {} ({})", path, fd);
        return 1;
    }
    let mut bad = 0;
    let mut check = |ok: bool, what: &str| {
        println!("proba-seek: {} {}", what, if ok { "da" } else { "GRESIT" });
        if !ok {
            bad += 1;
        }
    };

    // 1. Three appends at the end (seek to end before each), 5000 bytes in all: crosses several 512-byte clusters.
    let data: Vec<u8> = (0..5000).map(pat).collect();
    let mut appended_ok = true;
    for part in [&data[..1234], &data[1234..3000], &data[3000..]] {
        let end = seek(fd, 0, 2);
        appended_ok &= end >= 0 && write(fd as u64, part) == part.len() as i64;
    }
    check(appended_ok && seek(fd, 0, 2) == 5000, "scriere la capat (3 bucati, 5000 octeti)");

    // 2. Read at a position, then relative moves.
    let mut buf = [0u8; 100];
    let at = seek(fd, 2500, 0);
    let n = read(fd, &mut buf);
    check(at == 2500 && n == 100 && buf[..] == data[2500..2600], "citire la pozitia 2500");
    check(seek(fd, -600, 1) == 2000 && read(fd, &mut buf[..10]) == 10 && buf[..10] == data[2000..2010], "mutare inapoi (-600 de aici)");
    check(seek(fd, -10, 2) == 4990, "pozitie fata de capat (-10)");
    check(seek(fd, -1, 0) == E_INVALID && seek(fd, -6000, 2) == E_INVALID && seek(fd, 0, 7) == E_INVALID, "pozitii gresite refuzate");

    // 3. Overwrite in the middle, at a position.
    seek(fd, 4000, 0);
    let ok = write(fd as u64, b"CYBER") == 5;
    seek(fd, 0, 0);
    let all = read_all(fd, 5000);
    let mut want = data.clone();
    want[4000..4005].copy_from_slice(b"CYBER");
    check(ok && all == want, "suprascriere la 4000");

    // 4. A torn tail: cut to 3100 (frees clusters), the position stays, reading there gives end of file.
    seek(fd, 4500, 0);
    let cut = truncate(fd, 3100);
    let pos = seek(fd, 0, 1);
    check(cut == 0 && pos == 4500 && read(fd, &mut buf) == 0 && seek(fd, 0, 2) == 3100, "scurtare la 3100");
    seek(fd, 0, 0);
    check(read_all(fd, 3100) == data[..3100], "continutul dupa scurtare");

    // 5. Grow with zeros, then append after the zeros.
    let grow = truncate(fd, 4096);
    seek(fd, 0, 2);
    let tail = write(fd as u64, b"COADA") == 5;
    seek(fd, 0, 0);
    let all = read_all(fd, 4101);
    check(
        grow == 0 && tail && all.len() == 4101 && all[..3100] == data[..3100] && all[3100..4096].iter().all(|&b| b == 0) && &all[4096..] == b"COADA",
        "marire cu zerouri + scriere la capat",
    );

    // 6. Cut to nothing and write again from the start.
    check(truncate(fd, 0) == 0 && seek(fd, 0, 2) == 0, "scurtare la 0");
    seek(fd, 0, 0);
    let again = write(fd as u64, b"din nou\n") == 8;
    check(again && seek(fd, 0, 2) == 8, "scriere dupa golire");
    close(fd);

    // 7. The console and a closed descriptor have no position.
    check(seek(1, 0, 0) < 0 && seek(fd, 0, 0) < 0 && truncate(fd, 0) < 0, "fara pozitie pe consola / descriptor inchis");

    // 8. A second file left bigger, for fsck.fat after the run: 2600 bytes cut to 1000.
    let other = format!("{}/scurtat.bin", dir);
    let _ = create(&other, false);
    let fd = open(&other);
    let big: Vec<u8> = (0..2600).map(pat).collect();
    let ok = fd >= 0 && write(fd as u64, &big) == 2600 && truncate(fd, 1000) == 0;
    close(fd);
    check(ok, "al doilea fisier scurtat (2600 -> 1000)");
    cyber_user::sync(dir);

    if bad == 0 {
        println!("proba-seek: OK");
        0
    } else {
        println!("proba-seek: {} verificari gresite", bad);
        1
    }
}
