//! Broken films must not make us fall: each film given is cut at many places and has bytes changed at random, then opened
//! as our own film (`cyber_pagina::filme`), its pictures asked for at many moments (forwards and back) and its sound read.
//! `cargo run --release --example filme_stricate -- <film.webm>... [times]`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tries: usize = args.iter().find_map(|a| a.parse().ok()).unwrap_or(300);
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let (mut opened, mut total, mut pictures) = (0, 0, 0);
    for path in args.iter().filter(|a| a.parse::<usize>().is_err()) {
        let good = std::fs::read(path).expect("the film");
        for k in 0..tries {
            let mut b = good.clone();
            if k % 3 == 0 {
                b.truncate(rnd() as usize % (good.len() + 1));
            } else {
                for _ in 0..1 + rnd() % 8 {
                    let i = rnd() as usize % b.len().max(1);
                    if let Some(x) = b.get_mut(i) {
                        *x = rnd() as u8;
                    }
                }
            }
            total += 1;
            let Some(mut f) = cyber_pagina::filme::Film::open(&b) else { continue };
            opened += 1;
            for _ in 0..12 {
                let t = (rnd() % 10_000) as f64 / 10_000.0 * (f.duration + 0.5);
                if let Some(i) = f.frame_at(t) {
                    if f.show(i) {
                        pictures += 1;
                    }
                }
            }
            let _ = f.told(Some(cyber_pagina::media::Playing { playing: true, at: 0.0, rate: 1.5, volume: 0.5 }), 0.0);
            let _ = f.sound_now(100.0, 44_100.0, 0.2, false);
        }
    }
    println!("{total} filme stricate: {opened} deschise, {pictures} poze, nicio cădere");
}
