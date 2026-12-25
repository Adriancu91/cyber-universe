//! `kronos --note-ec1` (Kronos's conversation notes N1-N5) on the tiny model and a small folder of nonsense texts
//! (tests/disk/note-ec1): once as it is meant to run, once with every token from an empty cache, once stopped twice on the
//! way and taken up again (EC1-3), then the refusals.
//! `tools/after-kronos-note-ec1.sh` compares the files written with those of Kronos's own tool. Every frame must come back.

use crate::mem::frame;

fn kronos(more: &[&str]) -> i64 {
    let mut args = alloc::vec!["kronos", "--model", "/disk/kronos/mic_q8_0.kgr"];
    args.extend_from_slice(more);
    let id = crate::proc::spawn_path("/bin/kronos", &args).expect("kronos nu porneste");
    crate::proc::wait(id)
}

/// The files of the journal of the report `/disk/ec1/note_taiata.json` (EC1-3), with their sizes.
fn journal() -> alloc::vec::Vec<(alloc::string::String, u64)> {
    let mut all: alloc::vec::Vec<_> = crate::fs::list("/disk/ec1")
        .expect("test: dosarul")
        .into_iter()
        .filter(|(n, _)| n.starts_with("note_taiata.json.") && n.ends_with(".partial"))
        .map(|(n, _)| {
            let path = alloc::format!("/disk/ec1/{}", n);
            let size = crate::fs::size(&path).expect("test: jurnalul");
            (path, size)
        })
        .collect();
    all.sort();
    all
}

/// Runs the notes and stops the program as soon as its journal has `files` files with something in the last one.
fn cut(files: usize) {
    let id = crate::proc::spawn_path("/bin/kronos", &["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--note-ec1", "/disk/ec1", "--iesire", CUT])
        .expect("kronos nu porneste");
    loop {
        let j = journal();
        if j.len() == files && j[files - 1].1 > 32 {
            break;
        }
        assert!(crate::proc::running(id), "note-ec1: a ajuns la capat fara {} fisiere de jurnal", files);
        crate::sched::sleep_ms(5);
    }
    assert!(crate::proc::kill(id), "test: kronos nu se opreste");
    let code = crate::proc::wait(id);
    assert!(code != 0, "note-ec1: rularea oprita a iesit cu 0");
    assert!(crate::fs::size(CUT).is_err(), "note-ec1: rularea oprita are raport");
}

const CUT: &str = "/disk/ec1/note_taiata.json";

/// EC1-3: a run stopped after N1, one stopped later, a byte damaged in the second journal, then one left to its end.
fn cut_runs() {
    cut(1);
    crate::info!("test: note-ec1: oprita prima data, jurnalul {:?}", journal());
    cut(2);
    let j = journal();
    crate::info!("test: note-ec1: oprita a doua oara, jurnalul {:?}", j);
    // the fourth result of the second file (32 bytes of header, 16 each)
    let mut all = crate::fs::read_all(&j[1].0).expect("test: jurnalul");
    assert!(all.len() >= 32 + 5 * 16, "test: al doilea jurnal are {} octeti", all.len());
    all[32 + 3 * 16] ^= 1;
    crate::fs::remove(&j[1].0).expect("test: jurnalul");
    crate::fs::create(&j[1].0, crate::fs::Kind::File).expect("test: jurnalul");
    assert!(crate::fs::write(&j[1].0, 0, &all).expect("test: jurnalul") == all.len(), "test: jurnalul scris scurt");
    drop(all);
    // a report cut while it was written: under `.part`, so it does not count as a report
    let part = "/disk/ec1/note_taiata.json.part";
    crate::fs::create(part, crate::fs::Kind::File).expect("test: raportul taiat");
    crate::fs::write(part, 0, b"{\"versiune\": ").expect("test: raportul taiat");
    let code = kronos(&["--note-ec1", "/disk/ec1", "--iesire", CUT]);
    assert!(code == 0, "note-ec1: rularea reluata a esuat (cod {})", code);
    assert!(journal().is_empty(), "note-ec1: jurnalul a ramas dupa raport: {:?}", journal());
    crate::info!("test: note-ec1: rularea oprita de doua ori a ajuns la capat");
}

pub fn run() {
    let before = frame::free_frames();
    // an empty report = the place test of a run cut at that moment: it is taken away, not "exista deja"
    crate::fs::create("/disk/ec1/docs/conversatie/ec1/note_mic_q8_0.json", crate::fs::Kind::File).expect("test: raport gol");
    let code = kronos(&["--note-ec1", "/disk/ec1/"]);
    assert!(code == 0, "note-ec1: a esuat (cod {})", code);
    let code = kronos(&["--note-ec1", "/disk/ec1", "--examen-verifica", "--iesire", "/disk/ec1/note_zero.json"]);
    assert!(code == 0, "note-ec1: fara cache a esuat (cod {})", code);
    let code = kronos(&["--note-ec1", "/disk/ec1"]);
    assert!(code == 2, "note-ec1: raportul care exista deja nu a fost refuzat (cod {})", code);
    // the 20 answers of another run under the same name: kept as they are, and the report does not name them
    let twenty = "/disk/ec1/docs/conversatie/ec1/20_raspunsuri_mic_q8_0.md";
    let good = crate::fs::read_all(twenty).expect("test: cele 20");
    let put = |b: &[u8]| {
        crate::fs::remove(twenty).expect("test: sterg cele 20");
        crate::fs::create(twenty, crate::fs::Kind::File).expect("test: cele 20");
        crate::fs::write(twenty, 0, b).expect("test: cele 20") == b.len()
    };
    assert!(put(b"raspunsurile altei rulari\n"), "test: cele 20 scrise scurt");
    let code = kronos(&["--note-ec1", "/disk/ec1", "--iesire", "/disk/ec1/note_alte.json"]);
    assert!(code == 0, "note-ec1: cu cele 20 ale altei rulari a esuat (cod {})", code);
    assert!(crate::fs::read_all(twenty).expect("test: cele 20") == b"raspunsurile altei rulari\n", "note-ec1: a scris peste cele 20 ale altei rulari");
    let report = crate::fs::read_all("/disk/ec1/note_alte.json").expect("test: raportul");
    let report = core::str::from_utf8(&report).expect("test: raportul");
    assert!(report.contains("\"douazeci\": \"\""), "note-ec1: raportul numeste cele 20 ale altei rulari");
    assert!(put(&good), "test: cele 20 puse la loc scurt");
    drop(good);
    cut_runs();
    let code = kronos(&["--note-ec1", "/disk/ec1-stricat"]);
    assert!(code == 3, "note-ec1: fisiere lipsa sau schimbate acceptate (cod {})", code);
    let code = kronos(&["--note-ec1", "/disk/ec1", "--intreaba", "x"]);
    assert!(code == 2, "note-ec1: impreuna cu --intreaba nu a fost refuzat (cod {})", code);
    while crate::sched::alive() > 1 {
        crate::sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "note-ec1: cadre pierdute ({} -> {})", before, after);
    crate::info!("test: note-ec1: notele EC-1 OK");
}
