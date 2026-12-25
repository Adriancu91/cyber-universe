//! JPEG: small files made with libjpeg (through PIL) decoded about as libjpeg decodes them (their `.rgb` is
//! its answer), our own files read back, and broken files that must not make anything panic.

use cyber_media::jpeg::{decode, encode};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/date/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn compare(name: &str, w: u32, h: u32) {
    let p = decode(&file(&format!("{name}.jpg")), 1 << 20).unwrap();
    assert_eq!((p.w, p.h), (w, h), "{name}");
    let want = file(&format!("{name}.rgb"));
    let (mut sum, mut max) = (0u64, 0i32);
    for i in 0..(w * h) as usize {
        for c in 0..3 {
            let d = (p.rgba[i * 4 + c] as i32 - want[i * 3 + c] as i32).abs();
            sum += d as u64;
            max = max.max(d);
        }
        assert_eq!(p.rgba[i * 4 + 3], 255);
    }
    let mean = sum as f64 / (w * h * 3) as f64;
    assert!(mean <= 1.0 && max <= 12, "{name}: mean {mean} max {max}");
}

#[test]
fn like_libjpeg() {
    compare("pil_64x48_420_q75_prog", 64, 48);
    compare("pil_restart1_prog", 150, 70);
    compare("pil_33x17_cmyk", 33, 17);
    compare("pil_33x17_gray_prog", 33, 17);
}

#[test]
fn ours_read_back() {
    for (w, h) in [(1, 1), (8, 8), (17, 9), (100, 50)] {
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 2) as u8, 200, (i / w * 5) as u8]).collect();
        let lo = encode(w, h, &rgb, 0.1).unwrap();
        let hi = encode(w, h, &rgb, 1.0).unwrap();
        assert!(lo.len() <= hi.len());
        let p = decode(&hi, 1 << 20).unwrap();
        assert_eq!((p.w, p.h), (w, h));
        let mean = (0..(w * h) as usize).map(|i| (0..3).map(|c| (p.rgba[i * 4 + c] as i32 - rgb[i * 3 + c] as i32).unsigned_abs()).sum::<u32>()).sum::<u32>() as f64 / (w * h * 3) as f64;
        assert!(mean < 6.0, "{w}x{h}: {mean}");
    }
    assert!(encode(0, 5, &[], 0.5).is_none());
    assert!(encode(70000, 1, &vec![0; 210000], 0.5).is_none());
    assert!(encode(4, 4, &[0; 10], 0.5).is_none());
}

#[test]
fn broken_files() {
    let good = file("pil_64x48_420_q75_prog.jpg");
    assert!(decode(&good, 64 * 47).is_none(), "more pixels than allowed");
    let mut seed = 7u32;
    for k in 0..3000 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let mut f = good.clone();
        let i = (seed as usize >> 4) % f.len();
        match k % 3 {
            0 => f[i] = (seed >> 24) as u8,
            1 => f.truncate(i),
            _ => f[i] = 0xff,
        }
        let _ = decode(&f, 1 << 20);
    }
    for f in [&b""[..], b"\xff\xd8", b"\xff\xd8\xff", b"\xff\xd8\xff\xc0\x00\x02", b"\xff\xd8\xff\xda\x00\x08\x01\x01\x00\x00\x3f\x00"] {
        assert!(decode(f, 1 << 20).is_none());
    }
}
