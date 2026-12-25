//! `note-examene` (the mark of the four new exams without Python) on invented cases made from e25-note's vectors
//! (tests/disk/note-examene, made by team 25's `legari/note-examene/proba/fa_cazuri.py`): every line of `/disk/ne/cazuri.txt` is one run (name, the exit code Python gave, the program's arguments, tab-separated).
//! The exit code must be Python's; `tools/after-note-examene.sh` then compares the files written and the lines printed with
//! what Python wrote and printed (tests/note-examene/asteptat.json). Every frame must come back.

use crate::mem::frame;

pub fn run() {
    let before = frame::free_frames();
    let list = crate::fs::read_all("/disk/ne/cazuri.txt").expect("test: /disk/ne/cazuri.txt");
    let list = core::str::from_utf8(&list).expect("test: cazuri.txt nu e UTF-8");
    let mut n = 0;
    for line in list.lines().filter(|l| !l.is_empty()) {
        let mut f = line.split('\t');
        let (name, want) = (f.next().unwrap(), f.next().unwrap().parse::<i64>().unwrap());
        let mut all = alloc::vec!["note-examene"];
        all.extend(f);
        crate::info!("note-examene caz {}: incepe", name);
        let id = crate::proc::spawn_path("/bin/note-examene", &all).expect("note-examene nu porneste");
        let code = crate::proc::wait(id);
        crate::info!("note-examene caz {}: cod {}", name, code);
        assert!(code == want, "note-examene: {}: cod {}, Python a dat {}", name, code, want);
        n += 1;
    }
    // `--iesire` that is a folder: a disk error (4), and no `.part` left beside it
    let line = list.lines().find(|l| l.split('\t').nth(1) == Some("0") && l.contains("\t--iesire\t")).expect("test: un caz bun cu --iesire");
    let mut all = alloc::vec!["note-examene"];
    all.extend(line.split('\t').skip(2));
    let at = all.iter().position(|a| *a == "--iesire").unwrap() + 1;
    all[at] = "/disk/ne";
    let code = crate::proc::wait(crate::proc::spawn_path("/bin/note-examene", &all).expect("note-examene nu porneste"));
    assert!(code == 4, "note-examene cu --iesire un dosar: cod {}", code);
    assert!(crate::fs::kind("/disk/ne.part").is_err(), "note-examene: .part ramas langa un dosar");
    let code = crate::proc::wait(crate::proc::spawn_path("/bin/note-examene", &["note-examene", "altceva"]).expect("note-examene nu porneste"));
    assert!(code == 2, "note-examene altceva: cod {}", code);
    while crate::sched::alive() > 1 {
        crate::sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "note-examene: cadre pierdute ({} -> {})", before, after);
    crate::info!("test: note-examene: {} cazuri cu codul lui Python OK", n);
}
