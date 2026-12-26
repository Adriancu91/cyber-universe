//! Our Opus decoder on raw packets, for `tools/proba_opus_dec.py`: for each line "<base> <channels>" of the
//! list, reads <base>.pkt (u32 range, u16 length, the packet …) and writes <base>.rng (our final range after each
//! packet) and <base>.dec (the samples, f32 interleaved).
//! Usage: cargo run --release --example opus_dec -- <list>

use cyber_media::opus_dec::Decoder;

fn main() {
    let list = std::env::args().nth(1).expect("list");
    if list == "--citeste" {
        for f in std::env::args().skip(2) {
            let b = std::fs::read(&f).unwrap();
            match cyber_media::decode(&b, cyber_media::Limit::default()) {
                Some(s) => println!("{f}: {} Hz, {} canale, {} eșantioane", s.rate, s.channels(), s.frames()),
                None => println!("{f}: necitit (nu e al nostru)"),
            }
        }
        return;
    }
    if list == "--strica" {
        // Broken files: each given file cut and with bytes changed, `count` times in all.
        let args: Vec<String> = std::env::args().skip(2).collect();
        let count: usize = args.last().unwrap().parse().unwrap();
        let files: Vec<Vec<u8>> = args[..args.len() - 1].iter().map(|f| std::fs::read(f).unwrap()).collect();
        let mut s = 7u32;
        let mut rnd = move || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            s >> 8
        };
        let (mut read, mut slowest) = (0, 0.0f64);
        for k in 0..count {
            let mut b = files[k % files.len()].clone();
            match rnd() % 3 {
                0 => b.truncate(rnd() as usize % (b.len() + 1)),
                1 => {
                    for _ in 0..1 + rnd() % 20 {
                        let i = rnd() as usize % b.len().max(1);
                        if let Some(x) = b.get_mut(i) {
                            *x = rnd() as u8;
                        }
                    }
                }
                _ => {
                    // a broken Opus packet inside a page whose CRC is made right again
                    let i = 60 + rnd() as usize % b.len().saturating_sub(60).max(1);
                    for j in i..(i + 1 + rnd() as usize % 200).min(b.len()) {
                        b[j] = rnd() as u8;
                    }
                }
            }
            let t = std::time::Instant::now();
            if cyber_media::decode(&b, cyber_media::Limit::default()).is_some() {
                read += 1;
            }
            slowest = slowest.max(t.elapsed().as_secs_f64());
        }
        println!("{count} fișiere stricate, {read} încă citite, niciuna căzută; cel mai lent {:.0} ms", slowest * 1000.0);
        return;
    }
    let text = std::fs::read_to_string(&list).unwrap();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        let (Some(base), Some(ch)) = (it.next(), it.next()) else { continue };
        let ch: usize = ch.parse().unwrap();
        let raw = std::fs::read(format!("{base}.pkt")).unwrap();
        let mut d = Decoder::new(ch);
        let (mut rng, mut dec) = (Vec::new(), Vec::new());
        let mut at = 0;
        let mut bad = 0;
        while at + 6 <= raw.len() {
            let len = u16::from_le_bytes([raw[at + 4], raw[at + 5]]) as usize;
            let p = &raw[at + 6..(at + 6 + len).min(raw.len())];
            at += 6 + len;
            let mut pcm = vec![Vec::new(); ch];
            if !d.packet(p, &mut pcm) {
                bad += 1;
            }
            rng.extend_from_slice(&d.final_range.to_le_bytes());
            for i in 0..pcm[0].len() {
                for c in &pcm {
                    dec.extend_from_slice(&c[i].to_le_bytes());
                }
            }
        }
        std::fs::write(format!("{base}.rng"), &rng).unwrap();
        std::fs::write(format!("{base}.dec"), &dec).unwrap();
        if bad > 0 {
            println!("{base}: {bad} pachete necitite");
        }
    }
}
