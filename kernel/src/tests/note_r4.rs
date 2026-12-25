//! `note-r4` (the R4 exam's mark without Python) on the invented cases of e25-note's vectors (tests/disk/note-r4): every
//! line of `/disk/nr4/cazuri.txt` is one run (name, the exit code Python gave, the program's arguments, tab-separated).
//! The exit code must be Python's; `tools/after-note-r4.sh` then compares the files written and the lines printed with
//! what Python wrote and printed (tests/note-r4/asteptat.json). Every frame must come back.

use crate::mem::frame;

pub fn run() {
    let before = frame::free_frames();
    let list = crate::fs::read_all("/disk/nr4/cazuri.txt").expect("test: /disk/nr4/cazuri.txt");
    let list = core::str::from_utf8(&list).expect("test: cazuri.txt nu e UTF-8");
    let mut n = 0;
    for line in list.lines().filter(|l| !l.is_empty()) {
        let mut f = line.split('\t');
        let (name, want) = (f.next().unwrap(), f.next().unwrap().parse::<i64>().unwrap());
        let mut all = alloc::vec!["note-r4"];
        all.extend(f);
        crate::info!("note-r4 caz {}: incepe", name);
        let id = crate::proc::spawn_path("/bin/note-r4", &all).expect("note-r4 nu porneste");
        let code = crate::proc::wait(id);
        crate::info!("note-r4 caz {}: cod {}", name, code);
        assert!(code == want, "note-r4: {}: cod {}, Python a dat {}", name, code, want);
        n += 1;
    }
    // `--iesire` that is a folder: a disk error (4), and no `.part` left beside it
    let line = list.lines().find(|l| l.split('\t').nth(1) == Some("0") && l.contains("\t--iesire\t")).expect("test: un caz bun cu --iesire");
    let mut all = alloc::vec!["note-r4"];
    all.extend(line.split('\t').skip(2));
    let at = all.iter().position(|a| *a == "--iesire").unwrap() + 1;
    all[at] = "/disk/nr4";
    let code = crate::proc::wait(crate::proc::spawn_path("/bin/note-r4", &all).expect("note-r4 nu porneste"));
    assert!(code == 4, "note-r4 cu --iesire un dosar: cod {}", code);
    assert!(crate::fs::kind("/disk/nr4.part").is_err(), "note-r4: .part ramas langa un dosar");
    let code = crate::proc::wait(crate::proc::spawn_path("/bin/note-r4", &["note-r4", "altceva"]).expect("note-r4 nu porneste"));
    assert!(code == 2, "note-r4 altceva: cod {}", code);
    while crate::sched::alive() > 1 {
        crate::sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "note-r4: cadre pierdute ({} -> {})", before, after);
    crate::info!("test: note-r4: {} cazuri cu codul lui Python OK", n);
}
