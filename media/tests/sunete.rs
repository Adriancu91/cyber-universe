//! FLAC files checked against the MD5 their encoder wrote in STREAMINFO (RFC 9639, 8.2), a stream with blocks of
//! changing size made from two of them, WAV files made here, and broken files that must not make anything panic.

use cyber_media::flac::{self, crc8, crc16};
use cyber_media::wav::{a_law, mu_law};
use cyber_media::{Limit, Samples, Sound, decode};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/date/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// MD5 after RFC 1321.
fn md5(data: &[u8]) -> [u8; 16] {
    let s: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4,
        11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let mut m = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&bits.to_le_bytes());
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    for c in m.chunks(64) {
        let w: Vec<u32> = c.chunks(4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect();
        let [mut a, mut b, mut cc, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & cc) | (!b & d), i),
                1 => ((d & b) | (!d & cc), (5 * i + 1) % 16),
                2 => (b ^ cc ^ d, (3 * i + 5) % 16),
                _ => (cc ^ (b | !d), (7 * i) % 16),
            };
            let t = d;
            d = cc;
            cc = b;
            b = b.wrapping_add(a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(w[g]).rotate_left(s[i]));
            a = t;
        }
        h = [h[0].wrapping_add(a), h[1].wrapping_add(b), h[2].wrapping_add(cc), h[3].wrapping_add(d)];
    }
    let mut out = [0u8; 16];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

/// The MD5 that STREAMINFO keeps.
fn said_md5(b: &[u8]) -> [u8; 16] {
    let at = b.windows(4).position(|w| w == b"fLaC").unwrap() + 4 + 4 + 18;
    b[at..at + 16].try_into().unwrap()
}

fn md5_of(s: &Sound) -> [u8; 16] {
    let Samples::Int { bits, ch } = &s.samples else { panic!("FLAC gives whole numbers") };
    let size = bits.div_ceil(8) as usize;
    let mut raw = Vec::new();
    for i in 0..ch[0].len() {
        for c in ch {
            raw.extend_from_slice(&c[i].to_le_bytes()[..size]);
        }
    }
    md5(&raw)
}

#[test]
fn md5_itself() {
    let hex = |h: [u8; 16]| h.iter().map(|x| format!("{x:02x}")).collect::<String>();
    assert_eq!(hex(md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(hex(md5(b"The quick brown fox jumps over the lazy dog")), "9e107d9d372bb6826bd81d3542a419d6");
}

#[test]
fn flac_files_as_their_encoder_said() {
    for (name, rate, channels, bits) in [
        ("stereo16.flac", 44100, 2, 16),
        ("surround.flac", 48000, 6, 16),
        ("mono24.flac", 48000, 1, 24),
        ("wasted24.flac", 22050, 1, 24),
        ("noise.flac", 8000, 1, 16),
        ("silence.flac", 8000, 2, 16),
        ("var_a.flac", 22050, 1, 16),
        ("var_b.flac", 22050, 1, 16),
    ] {
        let b = file(name);
        let s = decode(&b, Limit::default()).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((s.rate, s.channels()), (rate, channels), "{name}");
        assert!(matches!(s.samples, Samples::Int { bits: x, .. } if x == bits), "{name}");
        assert_ne!(said_md5(&b), [0; 16], "{name}: no MD5 to check against");
        assert_eq!(md5_of(&s), said_md5(&b), "{name}");
        // Frames found = the file, nothing skipped.
        let spans = flac::frames(&b);
        let (_, first) = flac::info(&b).unwrap();
        assert_eq!(spans[0].0, first, "{name}");
        assert_eq!(spans.last().map(|(a, n)| a + n), Some(b.len()), "{name}");
    }
}

/// Writes the "coded number" of a frame header (RFC 9639, 9.1.5).
fn coded(v: u64) -> Vec<u8> {
    if v < 0x80 {
        return vec![v as u8];
    }
    let n = match v {
        ..0x800 => 2,
        ..0x1_0000 => 3,
        ..0x20_0000 => 4,
        ..0x400_0000 => 5,
        ..0x8000_0000 => 6,
        _ => 7,
    };
    let mut out = vec![0u8; n];
    let mut x = v;
    for i in (1..n).rev() {
        out[i] = 0x80 | (x & 0x3F) as u8;
        x >>= 6;
    }
    out[0] = (0xFF00u16 >> n) as u8 | x as u8;
    out
}

/// The same frame, told as starting at sample `first` of a stream with blocks of changing size.
fn variable(frame: &[u8], first: u64) -> Vec<u8> {
    let lead = frame[4].leading_ones() as usize;
    let old = if lead == 0 { 1 } else { lead };
    let mut h = vec![0xFF, 0xF9, frame[2], frame[3]];
    h.extend(coded(first));
    // What follows the number and comes before the CRC-8: the odd block size and sample rate, if any.
    let (bs, sr) = (frame[2] >> 4, frame[2] & 15);
    let extra = [0, 0, 0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0][bs as usize] + [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 2, 0][sr as usize];
    let rest = 4 + old;
    h.extend_from_slice(&frame[rest..rest + extra]);
    h.push(crc8(&h));
    h.extend_from_slice(&frame[rest + extra + 1..frame.len() - 2]);
    let c = crc16(&h);
    h.extend_from_slice(&c.to_be_bytes());
    h
}

#[test]
fn blocks_of_changing_size() {
    let (a, b) = (file("var_a.flac"), file("var_b.flac"));
    let (fa, fb) = (flac::frames(&a), flac::frames(&b));
    let (_, start) = flac::info(&a).unwrap();
    // 1152 + 1152 + 1152 + 1152 = 4608: four small blocks, one big, four small, then the rest small.
    let mut out = a[..start].to_vec();
    // STREAMINFO: the largest block is now 4608.
    out[8 + 2..8 + 4].copy_from_slice(&4608u16.to_be_bytes());
    let mut first = 0u64;
    let mut push = |out: &mut Vec<u8>, from: &[u8], (at, n): (usize, usize), block: u64| {
        out.extend(variable(&from[at..at + n], first));
        first += block;
    };
    for &s in &fa[0..4] {
        push(&mut out, &a, s, 1152);
    }
    push(&mut out, &b, fb[1], 4608);
    for &s in &fa[8..] {
        push(&mut out, &a, s, 1152);
    }
    let whole = decode(&a, Limit::default()).unwrap();
    let mixed = decode(&out, Limit::default()).unwrap();
    assert_eq!(flac::frames(&out).len(), fa.len() - 3);
    assert_eq!(mixed, whole);
    // The number in the header has 7 bytes past 2^31 samples.
    assert_eq!(coded(1 << 33).len(), 7);
}

fn wav(tag: u16, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    let align = channels * bits.div_ceil(8);
    for v in [tag, channels] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&8000u32.to_le_bytes());
    b.extend_from_slice(&(8000 * align as u32).to_le_bytes());
    for v in [align, bits] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    // An unknown chunk of odd length, padded, before the samples.
    b.extend_from_slice(b"junk\x03\0\0\0abc\0");
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(data);
    b
}

#[test]
fn wav_kinds() {
    let s = decode(&wav(1, 2, 8, &[0, 255, 128, 129]), Limit::default()).unwrap();
    assert_eq!(s.samples, Samples::Int { bits: 8, ch: vec![vec![-128, 0], vec![127, 1]] });
    let s = decode(&wav(1, 1, 24, &[0xFF, 0xFF, 0x7F, 0, 0, 0x80, 1, 0, 0]), Limit::default()).unwrap();
    assert_eq!(s.samples, Samples::Int { bits: 24, ch: vec![vec![8_388_607, -8_388_608, 1]] });
    let s = decode(&wav(3, 1, 32, &0.25f32.to_le_bytes()), Limit::default()).unwrap();
    assert_eq!(s.samples, Samples::Float(vec![vec![0.25]]));
    let s = decode(&wav(3, 1, 64, &(-0.5f64).to_le_bytes()), Limit::default()).unwrap();
    assert_eq!(s.to_f32(), vec![vec![-0.5f32]]);
    // G.711: the loudest and the quietest codes.
    assert_eq!([mu_law(0x00), mu_law(0x80), mu_law(0xFF), mu_law(0x7F)], [-32124, 32124, 0, 0]);
    assert_eq!([a_law(0xD5), a_law(0x55), a_law(0xAA), a_law(0x2A)], [8, -8, 32256, -32256]);
    let s = decode(&wav(7, 1, 8, &[0x00, 0xFF]), Limit::default()).unwrap();
    assert_eq!(s.samples, Samples::Int { bits: 16, ch: vec![vec![-32124, 0]] });
    // Samples cut in the middle of a frame are left out; a data chunk longer than the file is read to its end.
    let mut b = wav(1, 2, 16, &[1, 0, 2, 0, 3]);
    let s = decode(&b, Limit::default()).unwrap();
    assert_eq!(s.samples, Samples::Int { bits: 16, ch: vec![vec![1], vec![2]] });
    let n = b.len();
    b[n - 9..n - 5].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(decode(&b, Limit::default()).unwrap().frames(), 1);
    // Kinds not known here.
    assert_eq!(decode(&wav(2, 1, 4, &[0; 8]), Limit::default()), None);
    assert_eq!(decode(&wav(1, 0, 16, &[0; 8]), Limit::default()), None);
}

#[test]
fn limits_hold() {
    let b = file("stereo16.flac");
    let s = decode(&b, Limit { samples: 2000 }).unwrap();
    assert_eq!(s.frames(), 1000);
    let w = wav(1, 1, 16, &[0; 4000]);
    assert_eq!(decode(&w, Limit { samples: 10 }).unwrap().frames(), 10);
}

#[test]
fn broken_files_do_not_panic() {
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let names = ["stereo16.flac", "surround.flac", "mono24.flac", "wasted24.flac", "noise.flac", "silence.flac"];
    let mut files: Vec<Vec<u8>> = names.iter().map(|n| file(n)).collect();
    files.push(wav(1, 2, 16, &[7; 400]));
    files.push(wav(6, 1, 8, &[7; 100]));
    for f in &files {
        for _ in 0..400 {
            let mut b = f.clone();
            match next() % 3 {
                0 => b.truncate((next() % (b.len() as u64 + 1)) as usize),
                1 => {
                    for _ in 0..1 + next() % 8 {
                        let i = (next() % b.len() as u64) as usize;
                        b[i] = next() as u8;
                    }
                }
                _ => {
                    let i = (next() % b.len().min(120) as u64) as usize;
                    b[i] ^= 1 << (next() % 8);
                }
            }
            let _ = decode(&b, Limit { samples: 1 << 22 });
        }
    }
    // Only false starts: a header that says a lot, again and again.
    let mut b = file("noise.flac")[..42].to_vec();
    b[4] |= 0x80;
    for _ in 0..20000 {
        b.extend_from_slice(&[0xFF, 0xF8, 0x79, 0x18, 0x00, 0x00]);
    }
    let _ = decode(&b, Limit::default());
    assert_eq!(decode(b"fLaC", Limit::default()), None);
    assert_eq!(decode(b"", Limit::default()), None);
}

#[test]
fn imdct_is_the_sum() {
    for n in [64usize, 256, 2048] {
        let x: Vec<f32> = (0..n / 2).map(|k| ((k * 7919) % 101) as f32 / 50.0 - 1.0).collect();
        let mut out = vec![0f32; n];
        cyber_media::vorbis::Imdct::new(n).run(&x, &mut out);
        for (i, o) in out.iter().enumerate() {
            let want: f64 = x
                .iter()
                .enumerate()
                .map(|(k, &v)| v as f64 * (2.0 * std::f64::consts::PI / n as f64 * (i as f64 + 0.5 + n as f64 / 4.0) * (k as f64 + 0.5)).cos())
                .sum();
            assert!((*o as f64 - want).abs() < 1e-3, "n={n} i={i}: {o} {want}");
        }
    }
}

fn floats(s: &Sound) -> Vec<Vec<f32>> {
    match &s.samples {
        Samples::Float(c) => c.clone(),
        _ => panic!("Vorbis gives floats"),
    }
}

#[test]
fn vorbis_sounds_like_what_was_put_in() {
    // 0.3 s of 440 Hz at 0.5 and 1000 Hz at 0.25: the whole length (the last page's granule), the same waves.
    let s = decode(&file("sine.ogg"), Limit::default()).unwrap();
    assert_eq!((s.rate, s.channels(), s.frames()), (22050, 2, 6615));
    let c = floats(&s);
    for (ch, (f, a)) in [(440.0, 0.5), (1000.0, 0.25)].iter().enumerate() {
        let worst = (500..6000)
            .map(|i| (c[ch][i] as f64 - a * (2.0 * std::f64::consts::PI * f * i as f64 / 22050.0).sin()).abs())
            .fold(0.0, f64::max);
        assert!(worst < 0.03, "channel {ch}: {worst}");
    }
    // 5.1: the channels come out in WAVE order (left, right, centre, low frequencies, back left, back right).
    let s = decode(&file("surround.ogg"), Limit::default()).unwrap();
    assert_eq!((s.rate, s.channels(), s.frames()), (48000, 6, 4800));
    for (k, c) in floats(&s).iter().enumerate() {
        let peak = c[1000..4000].iter().fold(0f32, |m, x| m.max(x.abs()));
        // libvorbis codes the low-frequency channel coarsely (0.54 for 0.4, as ffmpeg's own decoder also finds).
        let room = if k == 3 { 0.2 } else { 0.03 };
        assert!((peak - 0.1 * (k + 1) as f32).abs() < room, "channel {k}: {peak}");
    }
}

#[test]
fn broken_ogg_does_not_panic() {
    let mut rng = 0x1234_5678_9ABC_DEF1u64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    for f in [file("sine.ogg"), file("surround.ogg")] {
        for _ in 0..1500 {
            let mut b = f.clone();
            match next() % 3 {
                0 => b.truncate((next() % (b.len() as u64 + 1)) as usize),
                1 => {
                    for _ in 0..1 + next() % 8 {
                        let i = (next() % b.len() as u64) as usize;
                        b[i] = next() as u8;
                    }
                }
                _ => {
                    // Inside a page, with the page's CRC made right again, so that the decoder sees the damage.
                    let i = (next() % b.len() as u64) as usize;
                    b[i] ^= 1 << (next() % 8);
                    let start = b[..=i].windows(4).rposition(|w| w == b"OggS");
                    if let Some(p) = start {
                        if let Some(&n) = b.get(p + 26) {
                            let len = 27 + n as usize + b.get(p + 27..p + 27 + n as usize).map_or(0, |l| l.iter().map(|&x| x as usize).sum());
                            if p + len <= b.len() && i >= p + 27 {
                                b[p + 22..p + 26].fill(0);
                                let c = cyber_media::ogg::crc(&b[p..p + len]);
                                b[p + 22..p + 26].copy_from_slice(&c.to_le_bytes());
                            }
                        }
                    }
                }
            }
            let _ = decode(&b, Limit { samples: 1 << 22 });
        }
    }
}

#[test]
fn flac_in_ogg() {
    let b = file("stereo16_ogg.ogg");
    let s = decode(&b, Limit::default()).unwrap();
    assert_eq!((s.rate, s.channels(), s.frames()), (44100, 2, 4410));
    // ffmpeg writes no MD5 into Ogg: the same sound, made as a native FLAC (which has one), gives the same samples.
    let twin = file("stereo16_twin.flac");
    let t = decode(&twin, Limit::default()).unwrap();
    assert_eq!(md5_of(&t), said_md5(&twin));
    assert_eq!(s, t);
}
