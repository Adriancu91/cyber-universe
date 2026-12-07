//! JPEG: sequential and progressive files against PIL's pixels.

use imagini_host::{jpeg, png::Picture};

fn load(name: &str) -> (Picture, usize, usize, Vec<u8>) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/date/");
    let data = std::fs::read(format!("{dir}{name}")).unwrap();
    let p = jpeg::decode(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
    let r = std::fs::read(format!("{dir}{name}.rgb")).unwrap();
    let (w, h) = (u16::from_le_bytes([r[0], r[1]]) as usize, u16::from_le_bytes([r[2], r[3]]) as usize);
    (p, w, h, r[4..].to_vec())
}

/// (largest difference of a channel, average difference) between our pixels and PIL's.
fn compare(name: &str) -> (u32, f64) {
    let (p, w, h, rgb) = load(name);
    assert_eq!((p.width, p.height), (w, h), "{name}");
    let mut max = 0;
    let mut sum = 0u64;
    for (i, px) in p.pixels.iter().enumerate() {
        for (k, sh) in [16, 8, 0].into_iter().enumerate() {
            let ours = (px >> sh & 0xFF) as i32;
            let d = (ours - rgb[i * 3 + k] as i32).unsigned_abs();
            max = max.max(d);
            sum += d as u64;
        }
    }
    (max, sum as f64 / (w * h * 3) as f64)
}

#[test]
fn sequential_matches_pil() {
    let (max, avg) = compare("secvential.jpg");
    assert!(max <= 6 && avg <= 1.0, "{max} {avg}");
}

#[test]
fn progressive_matches_pil() {
    for name in ["progresiv.jpg", "progresiv-444.jpg", "progresiv-gri.jpg", "progresiv-mare.jpg"] {
        let (max, avg) = compare(name);
        assert!(max <= 6 && avg <= 1.0, "{name}: {max} {avg}");
    }
    assert!(load("progresiv.jpg").0.kind.contains("progresiv"));
}

#[test]
fn progressive_equals_sequential() {
    // The same picture at the same quality: the same coefficients, so the same pixels, whatever the scan order.
    let (a, ..) = load("secvential.jpg");
    let (b, ..) = load("progresiv.jpg");
    assert_eq!(a.pixels, b.pixels);
}
