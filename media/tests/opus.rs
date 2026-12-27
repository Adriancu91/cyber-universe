// The Opus encoder on its own: packets of the promised size, the same bytes for the same sound, no fall on any
// input, an Ogg Opus file whose pages read back. Bit exactness against the reference decoder is checked by
// `examples/opus.rs` + `tools/proba_opus.py` (they need libopus and ffmpeg).

use cyber_media::ogg;
use cyber_media::opus::{self, Encoder};

fn frames(enc: &mut Encoder, pcm: &[f32]) -> Vec<Vec<u8>> {
    let step = opus::FRAME * enc.channels() as usize;
    pcm.chunks(step).map(|c| enc.encode(c)).collect()
}

#[test]
fn packets_have_their_size_and_header() {
    for ch in [1u8, 2] {
        for rate in [0u32, 6_000, 12_000, 24_000, 64_000, 96_000, 160_000, 320_000, 510_000, 2_000_000] {
            let mut enc = Encoder::new(ch, rate).unwrap();
            let pcm: Vec<f32> = (0..opus::FRAME * ch as usize * 6).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect();
            for p in frames(&mut enc, &pcm) {
                assert_eq!(p.len(), enc.packet_size());
                assert_eq!(p[0], if ch == 2 { 0xFC } else { 0xF8 });
            }
        }
    }
    assert!(Encoder::new(0, 64_000).is_none());
    assert!(Encoder::new(3, 64_000).is_none());
}

#[test]
fn same_sound_same_bytes() {
    let pcm: Vec<f32> = (0..opus::FRAME * 2 * 10).map(|i| ((i as f32) * 0.013).sin() * 0.3).collect();
    let a = frames(&mut Encoder::new(2, 128_000).unwrap(), &pcm);
    let b = frames(&mut Encoder::new(2, 128_000).unwrap(), &pcm);
    assert_eq!(a, b);
}

#[test]
fn strange_input_does_not_fall() {
    let mut s = 1u32;
    let mut rnd = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        s
    };
    let specials = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN, 1e-45, -0.0, 3.0, -7.5];
    for ch in [1u8, 2] {
        for rate in [12_000u32, 20_000, 33_000, 64_000, 200_000, 510_000] {
            let mut enc = Encoder::new(ch, rate).unwrap();
            for round in 0..40 {
                let n = opus::FRAME * ch as usize;
                let len = match round % 5 {
                    0 => 0,
                    1 => n / 3,
                    _ => n,
                };
                let pcm: Vec<f32> = (0..len)
                    .map(|_| {
                        let r = rnd();
                        match r % 4 {
                            0 => specials[(r >> 8) as usize % specials.len()],
                            1 => (r >> 9) as f32 / 4_194_304.0 - 1.0,
                            2 => 0.0,
                            _ => if r & 0x100 != 0 { 1.0 } else { -1.0 },
                        }
                    })
                    .collect();
                let p = enc.encode(&pcm);
                assert_eq!(p.len(), enc.packet_size());
            }
        }
    }
}

#[test]
fn ogg_opus_pages_read_back() {
    let pcm: Vec<f32> = (0..opus::FRAME * 120).map(|i| ((i as f32) * 0.02).sin() * 0.4).collect();
    let mut enc = Encoder::new(1, 64_000).unwrap();
    let packets = frames(&mut enc, &pcm);
    let file = opus::ogg_file(1, &packets, 100);
    let got = ogg::stream(&file, |p| p.starts_with(b"OpusHead"), 1 << 20).unwrap();
    assert_eq!(got.len(), packets.len() + 2);
    assert!(got[1].data.starts_with(b"OpusTags"));
    for (a, b) in got[2..].iter().zip(&packets) {
        assert_eq!(&a.data, b);
    }
}

#[test]
fn our_packets_decode_back() {
    use cyber_media::opus_dec::Decoder;
    let pcm: Vec<f32> = (0..opus::FRAME * 40).map(|i| 0.5 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin()).collect();
    let mut enc = Encoder::new(1, 64_000).unwrap();
    let mut dec = Decoder::new(1);
    let mut out = vec![Vec::new()];
    for chunk in pcm.chunks(opus::FRAME) {
        let p = enc.encode(chunk);
        assert!(dec.packet(&p, &mut out));
        assert_eq!(dec.final_range, enc.final_range);
    }
    let y = &out[0][opus::DELAY..];
    let (mut e, mut d) = (0f64, 0f64);
    for i in 960..y.len() {
        e += (pcm[i] as f64).powi(2);
        d += (pcm[i] as f64 - y[i] as f64).powi(2);
    }
    assert!(10.0 * (e / d).log10() > 20.0);
    // A SILK packet (configuration 0) is not read here.
    assert!(!dec.packet(&[0x00, 0x12, 0x34], &mut out));
    // Broken packets: never a fall.
    let mut s = 3u32;
    for _ in 0..3000 {
        let len = (s >> 20) as usize % 300;
        let p: Vec<u8> = (0..len)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (s >> 24) as u8 | 0x80
            })
            .collect();
        let mut o = vec![Vec::new(), Vec::new()];
        Decoder::new(2).packet(&p, &mut o);
    }
}

#[test]
fn shorter_frames_decode_back_and_do_not_fall() {
    // Frames of 2.5, 5, 10 ms: our decoder ends every packet in the encoder's range state, the tone comes back; a
    // silent frame in a variable bit rate takes 3 bytes; strange input does not fall.
    for lm in 0..3u8 {
        for ch in [1u8, 2] {
            for rate in [12_000u32, 64_000, 256_000] {
                let mut enc = Encoder::with_frame(ch, rate, lm).unwrap();
                let n = enc.frame();
                assert_eq!(n, 120 << lm);
                let c = ch as usize;
                let pcm: Vec<f32> = (0..n * c * 40).map(|i| 0.5 * (2.0 * std::f32::consts::PI * 440.0 * (i / c) as f32 / 48_000.0).sin()).collect();
                let mut dec = cyber_media::opus_dec::Celt::new(c);
                let mut out = vec![Vec::new(); c];
                for chunk in pcm.chunks(n * c) {
                    let p = enc.encode(chunk);
                    assert_eq!(p.len(), enc.packet_size());
                    assert_eq!(p[0] >> 3, 28 + lm);
                    let r = dec.frame(&p[1..], c, lm as usize, 21, &mut out);
                    assert_eq!(r, enc.final_range, "lm {lm} ch {ch} rate {rate}");
                }
                if rate >= 64_000 {
                    let (mut e, mut d) = (0f64, 0f64);
                    for i in 2000..n * 40 - 200 {
                        let x = pcm[(i - opus::DELAY) * c] as f64;
                        e += x * x;
                        d += (x - out[0][i] as f64).powi(2);
                    }
                    assert!(10.0 * (e / d).log10() > 8.0, "lm {lm} ch {ch} rate {rate}: {}", 10.0 * (e / d).log10());
                }
                enc.vbr = true;
                // (The frames after the sound still hold some of it.)
                assert_eq!(enc.encode(&vec![0.0; n * c]).len(), enc.packet_size());
                for _ in 0..3 {
                    let _ = enc.encode(&vec![0.0; n * c]);
                }
                assert_eq!(enc.encode(&vec![0.0; n * c]).len(), 3);
                for v in [f32::NAN, f32::INFINITY, -3.0, 1e-40] {
                    let _ = enc.encode(&vec![v; n * c]);
                }
            }
        }
    }
    assert!(Encoder::with_frame(1, 64_000, 4).is_none());
}
