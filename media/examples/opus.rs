//! The Opus encoder's test set: sounds made here, encoded at several bit rates, written as raw packets (with the
//! encoder's final range), Ogg Opus and WebM, for `tools/proba_opus.py` (libopus + ffmpeg) to check.
//! Usage: cargo run --release --example opus -- <dir> (`LM=0` … `3`: frames of 2.5 … 20 ms; 20 ms without it)

use cyber_media::opus::{self, Encoder};
use cyber_media::webm;
use std::io::Write;

fn lcg(s: &mut u32) -> f32 {
    *s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*s >> 8) as f32 / 8_388_608.0 - 1.0
}

fn tone(f: f32, t: f32) -> f32 {
    (2.0 * std::f32::consts::PI * f * t).sin()
}

/// (name, channels, samples interleaved)
fn sounds() -> Vec<(&'static str, u8, Vec<f32>)> {
    let n = 48_000 * 2;
    let t = |i: usize| i as f32 / 48_000.0;
    let mono = |f: &dyn Fn(usize) -> f32| (0..n).map(f).collect::<Vec<f32>>();
    let stereo = |f: &dyn Fn(usize) -> (f32, f32)| {
        let mut v = Vec::with_capacity(2 * n);
        for i in 0..n {
            let (l, r) = f(i);
            v.push(l);
            v.push(r);
        }
        v
    };
    let mut s = 12345u32;
    let noise: Vec<f32> = (0..n).map(|_| 0.3 * lcg(&mut s)).collect();
    vec![
        ("tacere", 1, vec![0.0; n]),
        ("sinus440", 1, mono(&|i| 0.5 * tone(440.0, t(i)))),
        ("sinus100", 1, mono(&|i| 0.5 * tone(100.0, t(i)))),
        ("sinus8000", 1, mono(&|i| 0.3 * tone(8000.0, t(i)))),
        ("acord", 1, mono(&|i| 0.2 * (tone(261.6, t(i)) + tone(329.6, t(i)) + tone(392.0, t(i))))),
        ("glisando", 1, mono(&|i| {
            let tt = t(i);
            0.4 * (2.0 * std::f32::consts::PI * (50.0 * tt + 3_725.0 * tt * tt)).sin()
        })),
        ("zgomot", 1, noise.clone()),
        ("clicuri", 1, mono(&|i| if i % 4_800 < 4 { 0.9 } else { 0.0 })),
        ("voce", 1, mono(&|i| {
            let tt = t(i);
            let env = 0.5 + 0.5 * tone(3.0, tt);
            env * (1..12).map(|h| tone(140.0 * h as f32, tt) / h as f32).sum::<f32>() * 0.15
        })),
        ("taiat", 1, mono(&|i| tone(220.0, t(i)).clamp(-0.7, 0.7))),
        ("intrare_si_iesire", 1, mono(&|i| {
            let tt = t(i);
            let env = if tt < 0.5 { tt * 2.0 } else if tt > 1.5 { (2.0 - tt) * 2.0 } else { 1.0 };
            0.5 * env * tone(660.0, tt)
        })),
        ("extrem", 1, mono(&|i| match (i / 960) % 7 {
            0 => f32::NAN,
            1 => if i % 2 == 0 { f32::INFINITY } else { f32::NEG_INFINITY },
            2 => 1e30 * tone(300.0, t(i)),
            3 => 0.0,
            4 => if i % 3 == 0 { 2.0 } else { -2.0 },
            5 => 1e-30,
            _ => tone(5000.0, t(i)),
        })),
        ("st_extrem", 2, stereo(&|i| match (i / 1500) % 4 {
            0 => (f32::NAN, 0.9),
            1 => (if i % 2 == 0 { 1.0 } else { -1.0 }, 0.0),
            2 => (1e-38, -1e-38),
            _ => (tone(15000.0, t(i)), -tone(15000.0, t(i))),
        })),
        ("st_doua_note", 2, stereo(&|i| (0.4 * tone(440.0, t(i)), 0.4 * tone(660.0, t(i))))),
        ("st_doar_stanga", 2, stereo(&|i| (0.5 * tone(523.3, t(i)), 0.0))),
        ("st_acelasi", 2, stereo(&|i| {
            let v = 0.2 * (tone(261.6, t(i)) + tone(329.6, t(i)) + tone(392.0, t(i)));
            (v, v)
        })),
        ("st_opus_faza", 2, stereo(&|i| (noise[i], -noise[i]))),
        ("st_voce", 2, stereo(&|i| {
            let tt = t(i);
            let v: f32 = (1..10).map(|h| tone(180.0 * h as f32, tt) / h as f32).sum::<f32>() * 0.12;
            (v, 0.5 * v + 0.1 * tone(1000.0, tt))
        })),
    ]
}

fn main() {
    let dir = std::env::args().nth(1).expect("dir");
    std::fs::create_dir_all(&dir).unwrap();
    let mut list = std::fs::File::create(format!("{dir}/lista.txt")).unwrap();
    let lm: u8 = std::env::var("LM").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let fr = 120usize << lm;
    for (name, ch, pcm) in sounds() {
        let rates: &[(u32, bool)] = if ch == 1 {
            &[(12_000, true), (32_000, true), (64_000, true), (128_000, true), (510_000, true)]
        } else {
            &[(24_000, true), (64_000, true), (64_000, false), (128_000, true), (256_000, false)]
        };
        for &(rate, auto) in rates {
            let mut enc = Encoder::with_frame(ch, rate, lm).unwrap();
            if !auto {
                enc.dual = !enc.dual;
            }
            let c = ch as usize;
            let frames = pcm.len() / c / fr;
            let mut packets = Vec::new();
            let mut raw = Vec::new();
            let start = std::time::Instant::now();
            for f in 0..=frames {
                let a = f * fr * c;
                let chunk: Vec<f32> = if f < frames { pcm[a..a + fr * c].to_vec() } else { vec![0.0; fr * c] };
                let p = enc.encode(&chunk);
                raw.extend_from_slice(&enc.final_range.to_le_bytes());
                raw.extend_from_slice(&(p.len() as u16).to_le_bytes());
                raw.extend_from_slice(&p);
                packets.push(p);
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            let base = format!("{dir}/{name}_{}k{}{}", rate / 1000, if lm == 3 { String::new() } else { format!("_lm{lm}") }, if auto { "" } else if enc.dual { "_dual" } else { "_int" });
            std::fs::write(format!("{base}.pkt"), &raw).unwrap();
            let mut orig = Vec::new();
            for v in &pcm {
                orig.extend_from_slice(&v.to_le_bytes());
            }
            std::fs::write(format!("{base}.f32"), &orig).unwrap();
            std::fs::write(format!("{base}.opus"), opus::ogg_file_of(ch, &packets, fr.saturating_sub(opus::DELAY), fr)).unwrap();
            let track = webm::Track::Opus { channels: ch, input_rate: 48_000, pre_skip: opus::DELAY as u16 };
            let blocks: Vec<webm::Block> = packets
                .iter()
                .enumerate()
                .map(|(i, p)| webm::Block { track: 1, time_ms: (i * fr / 48) as u64, key: true, data: p })
                .collect();
            std::fs::write(format!("{base}.webm"), webm::file(&[track], &blocks)).unwrap();
            writeln!(list, "{base} {ch} {} {fr}", packets.len()).unwrap();
            println!("{name} {}k: {} pachete de {} octeți, {:.0} ms", rate / 1000, packets.len(), enc.packet_size(), ms);
        }
    }
}
