//! Checks the VP8 encoder and the WebM writer against ffmpeg (a test tool only, in the cloud):
//! a set of made-up films is written as .webm, ffmpeg decodes each, and every decoded frame must be
//! identical, bit for bit, to the encoder's own reconstruction; the luma PSNR against the source is printed.
//! Usage: cargo run --release --example vp8 -- <empty folder> [quality] [key frame every n frames, 1 = all]

use cyber_media::{vp8, webm};
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

/// A made-up frame `t` of a film of kind `k`, RGBA.
fn frame(k: &str, w: usize, h: usize, t: usize, rng: &mut Rng) -> Vec<u8> {
    let mut p = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let (r, g, b) = match k {
                "flat" => (40, 120, 200),
                "black" => (0, 0, 0),
                "white" => (255, 255, 255),
                "gradient" => ((x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, ((x + y + t * 7) % 256) as u8),
                "noise" => (rng.next() as u8, rng.next() as u8, rng.next() as u8),
                "edges" => {
                    let on = ((x + t * 3) / 7 + y / 5) % 2 == 0;
                    if on { (250, 250, 10) } else { (5, 10, 60) }
                }
                "circle" => {
                    let (cx, cy) = (w as i64 / 2 + t as i64 * 2, h as i64 / 2);
                    let d = (x as i64 - cx).pow(2) + (y as i64 - cy).pow(2);
                    if d < (w.min(h) as i64 / 3).pow(2) { (220, 30, 30) } else { (20, 200, 90) }
                }
                "still" => ((x * 255 / w) as u8, ((x / 9 + y / 7) % 2 * 200) as u8, (y * 255 / h) as u8),
                "square" => {
                    let (sx, sy) = (10 + t * 3, 20 + t);
                    if x >= sx && x < sx + 24 && y >= sy && y < sy + 24 { (250, 200, 0) } else { ((x * 2) as u8, 90, (y * 2) as u8) }
                }
                "text" => {
                    let on = (x / 2 + y / 3 * 5 + t) % 11 < 3 && (y / 12) % 2 == 0;
                    if on { (0, 0, 0) } else { (245, 245, 240) }
                }
                _ => ((x ^ y) as u8, (x * 3) as u8, (y * 5 + t) as u8),
            };
            p[i] = r;
            p[i + 1] = g;
            p[i + 2] = b;
        }
    }
    p
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let se: f64 = a.iter().zip(b).map(|(&x, &y)| (x as f64 - y as f64).powi(2)).sum();
    if se == 0.0 {
        return 99.0;
    }
    10.0 * (255.0f64 * 255.0 * a.len() as f64 / se).log10()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&args[1]);
    let quality: f32 = args.get(2).and_then(|q| q.parse().ok()).unwrap_or(0.8);
    std::fs::create_dir_all(&dir).unwrap();
    let cases: &[(&str, usize, usize, usize)] = &[
        ("flat", 64, 48, 3),
        ("black", 16, 16, 2),
        ("white", 33, 17, 2),
        ("gradient", 320, 240, 5),
        ("gradient", 1, 1, 2),
        ("gradient", 7, 5, 3),
        ("noise", 48, 32, 3),
        ("noise", 17, 31, 2),
        ("edges", 160, 120, 4),
        ("edges", 100, 75, 3),
        ("circle", 200, 150, 4),
        ("text", 176, 144, 3),
        ("mix", 250, 130, 3),
        ("mix", 15, 300, 2),
        ("still", 160, 120, 30),
        ("square", 128, 96, 30),
        ("noise", 64, 48, 30),
    ];
    // Every `keyint` frames a key frame (1 = all of them).
    let keyint: usize = args.get(3).and_then(|q| q.parse().ok()).unwrap_or(60);
    let (mut bad, mut worst) = (0, 99.0f64);
    for (n, &(k, w, h, frames)) in cases.iter().enumerate() {
        let mut rng = Rng(0x9e3779b97f4a7c15 ^ n as u64);
        let mut enc = vp8::Encoder::new(w as u32, h as u32, quality).unwrap();
        let mut data = Vec::new();
        let mut keys = Vec::new();
        let mut recon = Vec::new();
        let mut src_y = Vec::new();
        for t in 0..frames {
            let rgba = frame(k, w, h, t, &mut rng);
            let (y, u, v) = vp8::rgba_to_i420(w, h, &rgba).unwrap();
            let (f, key) = enc.encode_frame(&y, &u, &v, t % keyint.max(1) == 0).unwrap();
            data.push(f);
            keys.push(key);
            let (ry, ru, rv) = enc.reconstruction();
            src_y.push((y, ry.clone()));
            recon.extend_from_slice(&ry);
            recon.extend_from_slice(&ru);
            recon.extend_from_slice(&rv);
        }
        let blocks: Vec<webm::Block> = data
            .iter()
            .enumerate()
            .map(|(t, d)| webm::Block { track: 1, time_ms: t as u64 * 40, key: keys[t], data: d })
            .collect();
        let file = webm::file(&[webm::Track::Vp8 { w: w as u32, h: h as u32 }], &blocks);
        let name = format!("{n:02}_{k}_{w}x{h}");
        let path = dir.join(format!("{name}.webm"));
        std::fs::write(&path, &file).unwrap();
        let out = dir.join(format!("{name}.yuv"));
        let r = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-xerror", "-i"])
            .arg(&path)
            .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "yuv420p"])
            .arg(&out)
            .output()
            .unwrap();
        let got = std::fs::read(&out).unwrap_or_default();
        let same = got == recon;
        let p = src_y.iter().map(|(a, b)| psnr(a, b)).fold(99.0f64, f64::min);
        let bytes: usize = data.iter().map(|d| d.len()).sum();
        let err = String::from_utf8_lossy(&r.stderr);
        if !same || !r.status.success() || !err.trim().is_empty() {
            bad += 1;
        }
        worst = worst.min(p);
        println!(
            "{name:24} {} q={} {:>7} B  PSNR Y {:5.1} dB {}",
            if same { "identical" } else { "DIFFERENT" },
            enc.quantizer(),
            bytes,
            p,
            err.trim()
        );
        if !same && got.len() == recon.len() {
            let i = got.iter().zip(&recon).position(|(a, b)| a != b).unwrap();
            println!("    first difference at byte {i}: ffmpeg {} ours {}", got[i], recon[i]);
        } else if !same {
            println!("    ffmpeg gave {} bytes, ours {}", got.len(), recon.len());
        }
    }
    println!("{} films, {bad} wrong, lowest luma PSNR {worst:.1} dB", cases.len());
    if bad > 0 {
        std::process::exit(1);
    }
}
