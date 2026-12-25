//! `desface` (Kronos's new exams unpacked without Python) on small invented exams (tests/disk/desface): the four exams,
//! then the refusals, which must leave no unpacked file behind. `tools/after-desface.sh` compares the files written with
//! those of Kronos's own Python programs. Every frame must come back.

use crate::mem::frame;

fn desface(args: &[&str]) -> i64 {
    let mut all = alloc::vec!["desface"];
    all.extend_from_slice(args);
    let id = crate::proc::spawn_path("/bin/desface", &all).expect("desface nu porneste");
    crate::proc::wait(id)
}

pub fn run() {
    let before = frame::free_frames();
    crate::fs::create_dirs("/disk/desface/gata").expect("test: /disk/desface/gata");
    crate::fs::create_dirs("/disk/desface/rele").expect("test: /disk/desface/rele");
    for exam in ["rationament", "planificare", "cod"] {
        let code = desface(&[exam, &alloc::format!("/disk/desface/bun/{}", exam), &alloc::format!("/disk/desface/gata/{}", exam)]);
        assert!(code == 0, "desface: {} a esuat (cod {})", exam, code);
    }
    let code = desface(&["context", "/disk/desface/bun/context/", "/disk/desface/gata/context/", "--texte", "/disk/desface/bun/texte.jsonl"]);
    assert!(code == 0, "desface: context cu texte a esuat (cod {})", code);
    let code = desface(&["context", "/disk/desface/bun/context", "/disk/desface/gata/doar-c1"]);
    assert!(code == 0, "desface: context fara texte a esuat (cod {})", code);

    let refused: [(&str, &[&str], i64); 10] = [
        ("fisierul exista deja", &["cod", "/disk/desface/bun/cod", "/disk/desface/gata/cod"], 2),
        ("dosarul rapoartelor", &["cod", "/disk/desface/bun/cod", "/disk/Raport/cod"], 2),
        ("dosarul rapoartelor, cu .", &["cod", "/disk/desface/bun/cod", "/disk/./raport"], 2),
        ("dosarul rapoartelor, cu ..", &["cod", "/disk/desface/bun/cod", "/disk/desface/../raport"], 2),
        ("--texte la cod", &["cod", "/disk/desface/bun/cod", "/disk/desface/rele", "--texte", "/disk/desface/bun/texte.jsonl"], 2),
        ("examenul altuia", &["planificare", "/disk/desface/bun/cod", "/disk/desface/rele"], 3),
        ("fisier de examen schimbat", &["rationament", "/disk/desface/rau/intrare", "/disk/desface/rele"], 3),
        ("alta suma la capat", &["planificare", "/disk/desface/rau/suma", "/disk/desface/rele"], 3),
        ("alta suma la capat, context", &["context", "/disk/desface/rau/suma-c1", "/disk/desface/rele"], 3),
        ("un refuz care citeaza textul", &["planificare", "/disk/desface/rau/citat", "/disk/desface/rele"], 3),
    ];
    for (what, args, want) in refused {
        let code = desface(args);
        assert!(code == want, "desface: {}: cod {}, astept {}", what, code, want);
    }
    let code = desface(&["cod", "/disk/desface/nu-exista", "/disk/desface/rele"]);
    assert!(code == 4, "desface: dosar lipsa: cod {}", code);
    let left = crate::fs::list("/disk/desface/rele").expect("test: /disk/desface/rele").len();
    assert!(left == 0, "desface: refuzurile au lasat {} fisiere", left);

    // what a cut run left (`.part`) fills the disk: the next run takes its room back instead of refusing "MiB liberi"
    let part = "/disk/desface/plin/itemi_rat.jsonl.part";
    crate::fs::create_dirs("/disk/desface/plin").expect("test: /disk/desface/plin");
    crate::fs::create(part, crate::fs::Kind::File).expect("test: .part");
    let zero = alloc::vec![0u8; 256 * 1024];
    let mut at = 0u64;
    while crate::fs::space("/disk").ok().flatten().is_some_and(|(_, free)| free > (1 << 20)) {
        at += crate::fs::write(part, at, &zero).expect("test: umplerea discului") as u64;
    }
    drop(zero);
    let code = desface(&["rationament", "/disk/desface/bun/rationament", "/disk/desface/plin"]);
    assert!(code == 0, "desface: discul plin de un .part ramas ({} octeti): cod {}", at, code);
    for f in crate::fs::list("/disk/desface/plin").expect("test: /disk/desface/plin") {
        crate::fs::remove(&alloc::format!("/disk/desface/plin/{}", f.0)).expect("test: sterg");
    }
    // R21-1: a rename cut right after its new entry left the good name with size 0: it is made again, not refused as "exista deja"
    crate::fs::create("/disk/desface/plin/itemi_rat.jsonl", crate::fs::Kind::File).expect("test: fisierul gol");
    let code = desface(&["rationament", "/disk/desface/bun/rationament", "/disk/desface/plin"]);
    assert!(code == 0, "desface: un fisier gol sub numele bun: cod {}", code);
    for f in crate::fs::list("/disk/desface/plin").expect("test: /disk/desface/plin") {
        crate::fs::remove(&alloc::format!("/disk/desface/plin/{}", f.0)).expect("test: sterg");
    }

    while crate::sched::alive() > 1 {
        crate::sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "desface: cadre pierdute ({} -> {})", before, after);
    crate::info!("test: desface: examenele desfacute fara Python OK");
}
