//! The VP8 encoder and the WebM writer, without outside tools (the check against ffmpeg is `examples/vp8.rs`).

use cyber_media::{vp8, webm};

#[test]
fn vp8_sizes_and_frames() {
    assert!(vp8::Encoder::new(0, 10, 0.8).is_none());
    assert!(vp8::Encoder::new(10, 0, 0.8).is_none());
    assert!(vp8::Encoder::new(16384, 16, 0.8).is_none());
    assert!(vp8::Encoder::new(16383, 16383, 0.8).is_none()); // over the pixel limit
    let mut e = vp8::Encoder::new(35, 19, f32::NAN).unwrap();
    assert!(e.encode(&[0; 10], &[0; 180], &[0; 180]).is_none()); // planes too short
    assert!(e.encode_rgba(&[0; 7]).is_none());
    let rgba: Vec<u8> = (0..35 * 19 * 4).map(|i| (i * 37 % 251) as u8).collect();
    let f = e.encode_rgba(&rgba).unwrap();
    assert_eq!(f[0] & 1, 0); // key frame
    assert_eq!(&f[3..6], &[0x9d, 0x01, 0x2a]);
    assert_eq!(u16::from_le_bytes([f[6], f[7]]), 35);
    assert_eq!(u16::from_le_bytes([f[8], f[9]]), 19);
    let first = (u32::from_le_bytes([f[0], f[1], f[2], 0]) >> 5) as usize;
    assert!(10 + first < f.len());
    let (y, u, v) = e.reconstruction();
    assert_eq!((y.len(), u.len(), v.len()), (35 * 19, 18 * 10, 18 * 10));
    // Better quality, smaller error.
    let (sy, _, _) = vp8::rgba_to_i420(35, 19, &rgba).unwrap();
    let err = |q: f32| {
        let mut e = vp8::Encoder::new(35, 19, q).unwrap();
        e.encode_rgba(&rgba).unwrap();
        let (ry, _, _) = e.reconstruction();
        ry.iter().zip(&sy).map(|(&a, &b)| (a as i64 - b as i64).pow(2)).sum::<i64>()
    };
    assert!(err(1.0) < err(0.5) && err(0.5) < err(0.0));
    // Inter frames: the same picture again costs almost nothing; a key frame can be asked for.
    let (sy, su, sv) = vp8::rgba_to_i420(35, 19, &rgba).unwrap();
    let mut e = vp8::Encoder::new(35, 19, 0.8).unwrap();
    let (k, key) = e.encode_frame(&sy, &su, &sv, false).unwrap();
    assert!(key, "the first frame is always a key frame");
    let (i, key) = e.encode_frame(&sy, &su, &sv, false).unwrap();
    assert!(!key && i[0] & 1 == 1 && i.len() * 4 < k.len(), "{} vs {}", i.len(), k.len());
    assert!(e.encode_frame(&sy, &su, &sv, true).unwrap().1);
    assert_eq!(e.size(), (35, 19));
}

#[test]
fn webm_layout() {
    let tracks = [webm::Track::Vp8 { w: 2, h: 2 }, webm::Track::Opus { channels: 2, input_rate: 48000, pre_skip: 312 }];
    let d = [1u8, 2, 3];
    let blocks: Vec<webm::Block> = (0..100)
        .map(|i| webm::Block { track: 1 + (i % 2) as u8, time_ms: i as u64 * 1000, key: i % 2 == 0, data: &d })
        .collect();
    let f = webm::file(&tracks, &blocks);
    assert_eq!(&f[..4], &[0x1A, 0x45, 0xDF, 0xA3]);
    assert!(f.windows(4).any(|w| w == b"webm"));
    assert!(f.windows(8).any(|w| w == b"OpusHead"));
    // 100 s of blocks, a cluster at most every ~30 s and at a key frame after 5 s: more than one cluster.
    let n = f.windows(4).filter(|w| *w == [0x1F, 0x43, 0xB6, 0x75]).count();
    assert!(n >= 4, "{n} clusters");
}

/// The VP8 decoder: it shows what our encoder kept, and nothing broken brings it down.
#[test]
fn vp8_decoding() {
    use cyber_media::vp8_dec::{Decoder, Error};
    let (w, h) = (37usize, 29usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut seed = 99u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        seed >> 8
    };
    let y: Vec<u8> = (0..w * h).map(|i| ((i % w) * 7 + (i / w) * 3 + (next() % 20) as usize) as u8).collect();
    let u: Vec<u8> = (0..cw * ch).map(|i| (i * 5) as u8).collect();
    let v: Vec<u8> = (0..cw * ch).map(|i| 255 - (i * 3) as u8).collect();
    let mut frames = Vec::new();
    for quality in [0.1, 0.5, 0.95] {
        let mut enc = vp8::Encoder::new(w as u32, h as u32, quality).unwrap();
        let f = enc.encode(&y, &u, &v).unwrap();
        let mut dec = Decoder::new();
        let got = dec.decode(&f).unwrap();
        let (ry, ru, rv) = enc.reconstruction();
        assert_eq!((got.width, got.height, got.show), (w, h, true));
        assert!(got.y == ry && got.u == ru && got.v == rv, "quality {quality}");
        // A frame predicted from the one before: only after it.
        let moved: Vec<u8> = y.iter().map(|&p| p.wrapping_add(9)).collect();
        let (next_frame, key) = enc.encode_frame(&moved, &u, &v, false).unwrap();
        assert!(!key);
        assert_eq!(Decoder::new().decode(&next_frame), Err(Error::Broken));
        let got = dec.decode(&next_frame).unwrap();
        let (ry, ru, rv) = enc.reconstruction();
        assert!(got.y == ry && got.u == ru && got.v == rv, "quality {quality}, the second frame");
        frames.push(f);
        frames.push(next_frame);
    }
    assert_eq!(Decoder::new().decode(&[]), Err(Error::Broken));
    assert_eq!(Decoder::new().decode(&[0x10, 0, 0, 0x9d, 0x01, 0x2a, 0, 0]), Err(Error::Broken));
    let mut huge = frames[0].clone();
    huge[6..10].copy_from_slice(&[0xff, 0x3f, 0xff, 0x3f]);
    assert_eq!(Decoder::new().decode(&huge), Err(Error::TooBig));
    // Broken frames: bytes changed, cut short, sizes made up. Any answer, but an answer.
    let mut d = Decoder::new();
    for i in 0..20_000 {
        if i % 2 == 0 {
            let _ = d.decode(&frames[0]);
        }
        let mut f = frames[i % frames.len()].clone();
        for _ in 0..1 + next() % 6 {
            let at = next() as usize % f.len();
            f[at] = next() as u8;
        }
        if i % 7 == 0 {
            f.truncate(next() as usize % f.len());
        }
        if i % 11 == 0 && f.len() > 10 {
            f[6] = next() as u8;
            f[8] = next() as u8;
            f[7] &= 0x01;
            f[9] &= 0x01;
        }
        if let Ok(got) = d.decode(&f) {
            assert_eq!(got.y.len(), got.width * got.height);
        }
    }
}

#[test]
fn reading_webm() {
    use cyber_media::webm::{self, Block, Track};
    use cyber_media::webm_dec::{self, Kind};
    let tracks = [Track::Vp8 { w: 33, h: 17 }, Track::Opus { channels: 2, input_rate: 48_000, pre_skip: 312 }];
    let data: Vec<Vec<u8>> = (0..40u8).map(|i| vec![i; 3 + i as usize]).collect();
    let blocks: Vec<Block> = (0..40).map(|i| Block { track: 1 + (i % 2) as u8, time_ms: i as u64 * 400, key: i % 10 == 0, data: &data[i] }).collect();
    let file = webm::file(&tracks, &blocks);
    let f = webm_dec::read(&file).expect("read back");
    assert_eq!(f.tracks.len(), 2);
    assert_eq!((f.tracks[0].kind, f.tracks[0].codec.as_str(), f.tracks[0].width, f.tracks[0].height), (Kind::Video, "V_VP8", 33, 17));
    assert_eq!((f.tracks[1].kind, f.tracks[1].codec.as_str(), f.tracks[1].channels), (Kind::Audio, "A_OPUS", 2));
    assert_eq!(f.frames.len(), 40);
    for (i, x) in f.frames.iter().enumerate() {
        assert_eq!((x.track, x.time_ns, x.key || i % 2 == 1), (i % 2, i as i64 * 400_000_000, i % 10 == 0 || i % 2 == 1));
        assert_eq!(&file[x.start..x.start + x.len], &data[i][..]);
    }
    // Every cut gives what came before it, never more, never a fall.
    for cut in 0..file.len() {
        if let Some(g) = webm_dec::read(&file[..cut]) {
            assert!(g.frames.len() <= 40 && g.frames.iter().all(|x| x.start + x.len <= cut));
        }
    }

    // One block of three frames, with each kind of lacing (Xiph, fixed, EBML).
    let head = webm::header(&[Track::Opus { channels: 1, input_rate: 48_000, pre_skip: 0 }]);
    let el = |id: &[u8], body: &[u8]| -> Vec<u8> {
        let mut v = id.to_vec();
        v.push(0x01);
        v.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
        v.extend_from_slice(body);
        v
    };
    let frames: [&[u8]; 3] = [&[1; 300], &[2; 5], &[3; 7]];
    let fixed: [&[u8]; 3] = [&[4; 6], &[5; 6], &[6; 6]];
    let mut xiph = vec![0x81, 0, 0, 0x82, 2, 255, 45, 5];
    xiph.extend(frames.concat());
    let mut fix = vec![0x81, 0, 1, 0x84, 2];
    fix.extend(fixed.concat());
    // EBML: 300 (two bytes), then 5 − 300 = −295 as a signed two-byte number (bias 8191).
    let d = (-295i32 + 8191) as u16 | 0x4000;
    let mut ebml = vec![0x81, 0, 2, 0x86, 2, 0x41, 0x2C, (d >> 8) as u8, d as u8];
    ebml.extend(frames.concat());
    let mut body = vec![0xE7, 0x81, 0];
    for b in [&xiph, &fix, &ebml] {
        body.extend(el(&[0xA3], b));
    }
    let mut file = head;
    file.extend(el(&[0x1F, 0x43, 0xB6, 0x75], &body));
    let f = webm_dec::read(&file).expect("read");
    let got: Vec<&[u8]> = f.frames.iter().map(|x| &file[x.start..x.start + x.len]).collect();
    assert_eq!(got, [frames[0], frames[1], frames[2], fixed[0], fixed[1], fixed[2], frames[0], frames[1], frames[2]]);
    assert_eq!(f.frames.iter().map(|x| x.time_ns / 1_000_000).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 1, 2, 2, 2]);
}
