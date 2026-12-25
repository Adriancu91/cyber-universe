//! `desface context … --parquet` (the C2 / C3 texts straight from the FineWeb-2 parquet file) on small invented parquet
//! files written by pyarrow (tests/disk/desface-parquet): zstd with v2 pages and a dictionary, Snappy with v2 pages, zstd with v1 pages, then
//! the refusals, which must leave no unpacked file behind. `tools/after-desface-parquet.sh` compares the files written with
//! those of Kronos's own `construieste.py`. Every frame must come back.

use crate::mem::frame;

fn desface(args: &[&str]) -> i64 {
    let mut all = alloc::vec!["desface"];
    all.extend_from_slice(args);
    let id = crate::proc::spawn_path("/bin/desface", &all).expect("desface nu porneste");
    crate::proc::wait(id)
}

pub fn run() {
    let before = frame::free_frames();
    crate::fs::create_dirs("/disk/dp/gata").expect("test: /disk/dp/gata");
    crate::fs::create_dirs("/disk/dp/rele").expect("test: /disk/dp/rele");
    for case in ["zstd", "v2", "v1"] {
        let exam = alloc::format!("/disk/dp/{}", case);
        let code = desface(&["context", &exam, &alloc::format!("/disk/dp/gata/{}", case), "--parquet", &alloc::format!("{}/fw.parquet", exam)]);
        assert!(code == 0, "desface: context --parquet {} a esuat (cod {})", case, code);
    }
    let refused: [(&str, &[&str], i64); 8] = [
        ("arhivare necunoscuta (gzip)", &["context", "/disk/dp/gzip", "/disk/dp/rele", "--parquet", "/disk/dp/gzip/fw.parquet"], 3),
        ("niveluri codate altfel decat RLE", &["context", "/disk/dp/niveluri", "/disk/dp/rele", "--parquet", "/disk/dp/niveluri/fw.parquet"], 3),
        ("alta suma a fisierului", &["context", "/disk/dp/zstd", "/disk/dp/rele", "--parquet", "/disk/dp/v2/fw.parquet"], 3),
        ("un document lipsa", &["context", "/disk/dp/lipsa", "/disk/dp/rele", "--parquet", "/disk/dp/lipsa/fw.parquet"], 3),
        ("un document fara text", &["context", "/disk/dp/gol", "/disk/dp/rele", "--parquet", "/disk/dp/gol/fw.parquet"], 3),
        ("--parquet la cod", &["cod", "/disk/dp/zstd", "/disk/dp/rele", "--parquet", "/disk/dp/zstd/fw.parquet"], 2),
        ("--texte si --parquet", &["context", "/disk/dp/zstd", "/disk/dp/rele", "--texte", "/disk/dp/zstd/fw.parquet", "--parquet", "/disk/dp/zstd/fw.parquet"], 2),
        ("parquet lipsa", &["context", "/disk/dp/zstd", "/disk/dp/rele", "--parquet", "/disk/dp/nu-exista.parquet"], 4),
    ];
    for (what, args, want) in refused {
        let code = desface(args);
        assert!(code == want, "desface: {}: cod {}, astept {}", what, code, want);
    }
    let left = crate::fs::list("/disk/dp/rele").expect("test: /disk/dp/rele").len();
    assert!(left == 0, "desface: refuzurile au lasat {} fisiere", left);

    while crate::sched::alive() > 1 {
        crate::sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "desface: cadre pierdute ({} -> {})", before, after);
    crate::info!("test: desface-parquet: C2 / C3 din parquet fara Python OK");
}
