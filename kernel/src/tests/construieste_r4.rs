//! `construieste-r4` (the R4 items cut out of PDF papers without Python) on invented papers written by e25-note's generator
//! (tests/disk/construieste-r4, made by team 25's `legari/construieste-r4/proba/fa_cazuri.py`): every line of `/disk/cr4/cazuri.txt` is one run (name, the exit code Python gave, the program's arguments, tab-separated).
//! The exit code must be Python's; `tools/after-construieste-r4.sh` then compares the sums of the files written and the lines
//! printed with what Python wrote and printed (tests/construieste-r4/asteptat.json). Every frame must come back.

use crate::mem::frame;

pub fn run() {
    let before = frame::free_frames();
    let list = crate::fs::read_all("/disk/cr4/cazuri.txt").expect("test: /disk/cr4/cazuri.txt");
    let list = core::str::from_utf8(&list).expect("test: cazuri.txt nu e UTF-8");
    let mut n = 0;
    for line in list.lines().filter(|l| !l.is_empty()) {
        let mut f = line.split('\t');
        let (name, want) = (f.next().unwrap(), f.next().unwrap().parse::<i64>().unwrap());
        let mut all = alloc::vec!["construieste-r4"];
        all.extend(f);
        crate::info!("construieste-r4 caz {}: incepe", name);
        let id = crate::proc::spawn_path("/bin/construieste-r4", &all).expect("construieste-r4 nu porneste");
        let code = crate::proc::wait(id);
        crate::info!("construieste-r4 caz {}: cod {}", name, code);
        assert!(code == want, "construieste-r4: {}: cod {}, Python a dat {}", name, code, want);
        n += 1;
    }
    let again = |dest: &str| crate::proc::wait(crate::proc::spawn_path("/bin/construieste-r4", &["construieste-r4", "--dest", dest]).expect("construieste-r4 nu porneste"));
    // a name that is a folder: a disk error (4) and no `.part`; put right, the same command makes the same files again
    let (dest, sums) = ("/disk/cr4/B2424-0000", "/disk/cr4/B2424-0000/SHA256SUMS");
    crate::fs::remove(sums).expect("test: SHA256SUMS");
    crate::fs::create_dirs(sums).expect("test: dosar SHA256SUMS");
    let code = again(dest);
    assert!(code == 4, "construieste-r4 cu SHA256SUMS un dosar: cod {}", code);
    assert!(crate::fs::kind("/disk/cr4/B2424-0000/SHA256SUMS.part").is_err(), "construieste-r4: .part ramas langa un dosar");
    crate::fs::remove(sums).expect("test: dosar SHA256SUMS");
    let code = again(dest);
    assert!(code == 0, "construieste-r4 a doua oara: cod {}", code);
    let code = again("");
    assert!(code == 2, "construieste-r4 --dest gol: cod {}", code);
    let code = crate::proc::wait(crate::proc::spawn_path("/bin/construieste-r4", &["construieste-r4", "altceva"]).expect("construieste-r4 nu porneste"));
    assert!(code == 2, "construieste-r4 altceva: cod {}", code);
    while crate::sched::alive() > 1 {
        crate::sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "construieste-r4: cadre pierdute ({} -> {})", before, after);
    crate::info!("test: construieste-r4: {} cazuri cu codul lui Python OK", n);
}
