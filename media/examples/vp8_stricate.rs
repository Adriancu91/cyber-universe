//! The VP8 decoder on broken frames: the films of the IVF files given are decoded again and again, frame after frame,
//! with some frames changed (bytes changed, cut short), until `n` broken frames; each must give an answer.
//! `cargo run --release --example vp8_stricate -- n film.ivf ...`. Prints how many and the slowest.

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[1].parse().unwrap();
    let mut seed = 12345u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 16) as usize
    };
    let mut films = Vec::new();
    for f in &a[2..] {
        let mut frames = Vec::new();
        let file = std::fs::read(f).unwrap();
        let mut at = 32;
        while at + 12 <= file.len() {
            let len = u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            frames.push(file[at + 12..(at + 12 + len).min(file.len())].to_vec());
            at += 12 + len;
        }
        films.push(frames);
    }
    let (mut done, mut ok, mut slowest) = (0, 0, 0f64);
    while done < n {
        let film = &films[next() % films.len()];
        let mut dec = cyber_media::vp8_dec::Decoder::new();
        for frame in film {
            let mut f = frame.clone();
            let broken = next() % 3 == 0 && !f.is_empty();
            if broken {
                for _ in 0..1 + next() % 8 {
                    let i = next() % f.len();
                    f[i] = next() as u8;
                }
                if next() % 5 == 0 {
                    f.truncate(next() % f.len());
                }
            }
            let t = std::time::Instant::now();
            let r = dec.decode(&f);
            slowest = slowest.max(t.elapsed().as_secs_f64() * 1000.0);
            if broken {
                ok += r.is_ok() as usize;
                done += 1;
            }
        }
    }
    println!("{done} broken frames, {ok} still decoded, slowest {slowest:.1} ms");
}
