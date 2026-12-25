//! Compares the JPEG decoder with libjpeg on the set of `tools/set_jpeg.py`, then breaks every file `N` times.
//! `cargo run --release --example jpeg -- <folder> [N]`. Also writes `<folder>/enc/X.jpg`: the reference pixels encoded
//! by us at 0.92, for `tools/set_jpeg.py --check` (PIL decodes them back).
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = &args[1];
    let breaks: usize = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".jpg")).collect();
    names.sort();
    let _ = std::fs::create_dir_all(format!("{dir}/enc"));
    let (mut good, mut bad) = (0, Vec::new());
    let (mut worst_mean, mut worst_max) = (0f64, 0i32);
    for n in &names {
        let stem = &n[..n.len() - 4];
        let file = std::fs::read(format!("{dir}/{n}")).unwrap();
        let want = std::fs::read(format!("{dir}/{stem}.rgb")).unwrap();
        let size = std::fs::read_to_string(format!("{dir}/{stem}.size")).unwrap();
        let wh: Vec<u32> = size.split_whitespace().map(|v| v.parse().unwrap()).collect();
        let Some(p) = cyber_media::jpeg::decode(&file, 1 << 26) else {
            bad.push(format!("{stem}: not decoded"));
            continue;
        };
        if (p.w, p.h) != (wh[0], wh[1]) {
            bad.push(format!("{stem}: size {}x{} not {}x{}", p.w, p.h, wh[0], wh[1]));
            continue;
        }
        let (mut sum, mut max) = (0u64, 0i32);
        for i in 0..(p.w * p.h) as usize {
            for c in 0..3 {
                let d = (p.rgba[i * 4 + c] as i32 - want[i * 3 + c] as i32).abs();
                sum += d as u64;
                max = max.max(d);
            }
        }
        let mean = sum as f64 / (p.w * p.h * 3) as f64;
        worst_mean = worst_mean.max(mean);
        worst_max = worst_max.max(max);
        if mean <= 1.0 && max <= 12 {
            good += 1;
        } else {
            bad.push(format!("{stem}: mean {mean:.3} max {max}"));
        }
        if let Some(e) = cyber_media::jpeg::encode(wh[0], wh[1], &want, 0.92) {
            std::fs::write(format!("{dir}/enc/{stem}.jpg"), e).unwrap();
        }
    }
    println!("decoded like libjpeg: {good} / {} (worst mean {worst_mean:.3}, worst max {worst_max})", names.len());
    for b in &bad {
        println!("  {b}");
    }
    if breaks == 0 {
        return;
    }
    // Broken copies: bytes changed, cut short, pieces repeated.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let (mut tried, mut slowest) = (0, 0u128);
    for n in &names {
        let file = std::fs::read(format!("{dir}/{n}")).unwrap();
        for k in 0..breaks {
            let mut f = file.clone();
            match k % 4 {
                0 => {
                    for _ in 0..1 + rnd() % 8 {
                        let i = (rnd() as usize) % f.len();
                        f[i] = rnd() as u8;
                    }
                }
                1 => f.truncate((rnd() as usize) % f.len()),
                2 => {
                    let i = (rnd() as usize) % f.len();
                    f[i] = 0xff;
                }
                _ => {
                    let (a, b) = ((rnd() as usize) % f.len(), (rnd() as usize) % f.len());
                    let (a, b) = (a.min(b), a.max(b));
                    let piece = f[a..b].to_vec();
                    f.splice(a..a, piece);
                }
            }
            let t = Instant::now();
            let _ = cyber_media::jpeg::decode(&f, 1 << 24);
            slowest = slowest.max(t.elapsed().as_millis());
            tried += 1;
        }
    }
    println!("broken files: {tried}, no crash, slowest {slowest} ms");
}
