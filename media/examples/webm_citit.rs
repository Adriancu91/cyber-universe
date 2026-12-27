//! Prints what `webm_dec::read` finds in a file: one line per track, then one per frame (track number, time in ms, key, size).
//! `cargo run --release --example webm_citit -- <file.webm>`; `tools/proba_webm.py` compares it with ffprobe.
fn main() {
    let Some(path) = std::env::args().nth(1) else { return eprintln!("folosire: webm_citit <fișier.webm>") };
    let b = std::fs::read(&path).unwrap_or_default();
    let Some(f) = cyber_media::webm_dec::read(&b) else { return println!("nimic") };
    println!("durata {:.6} ascunse {}", f.seconds(), hidden(&b, &f));
    for t in &f.tracks {
        println!("pista {} {:?} {} {}x{} {} {}", t.number, t.kind, t.codec, t.width, t.height, t.rate, t.channels);
    }
    for x in &f.frames {
        println!("cadru {} {:.3} {} {}", f.tracks[x.track].number, x.time_ns as f64 / 1e6, x.key as u8, x.len);
    }
}

#[allow(dead_code)]
fn hidden(b: &[u8], f: &cyber_media::webm_dec::Film) -> usize {
    let Some(v) = f.first(cyber_media::webm_dec::Kind::Video) else { return 0 };
    let mut d = cyber_media::vp8_dec::Decoder::new();
    f.of(v).filter(|x| d.decode(&b[x.start..x.start + x.len]).is_ok_and(|fr| !fr.show)).count()
}
