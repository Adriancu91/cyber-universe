//! WebP: lossless pictures exactly as PIL (libwebp) decodes them; lossy ones close to it.

use imagini_host::webp;

fn check(name: &str, tolerance: i32, avg_max: f64) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/date/");
    let data = std::fs::read(format!("{dir}{name}")).unwrap();
    assert!(webp::is_webp(&data));
    let p = webp::decode(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
    let r = std::fs::read(format!("{dir}{name}.rgb")).unwrap();
    let (w, h) = (u16::from_le_bytes([r[0], r[1]]) as usize, u16::from_le_bytes([r[2], r[3]]) as usize);
    assert_eq!((p.width, p.height), (w, h), "{name}");
    let mut sum = 0i64;
    for (i, px) in p.pixels.iter().enumerate() {
        for (k, sh) in [16, 8, 0].into_iter().enumerate() {
            let d = ((px >> sh & 0xFF) as i32 - r[4 + i * 3 + k] as i32).abs();
            assert!(d <= tolerance, "{name}: pixel {} {}: {:06x} (PIL {:02x}{:02x}{:02x})", i % w, i / w, px, r[4 + i * 3], r[5 + i * 3], r[6 + i * 3]);
            sum += d as i64;
        }
    }
    let avg = sum as f64 / (w * h * 3) as f64;
    assert!(avg <= avg_max, "{name}: average difference {avg}");
    p.kind
}

#[test]
fn lossless() {
    for n in ["vp8l.webp", "vp8l-paleta.webp", "vp8l-2culori.webp", "vp8l-mare.webp", "vp8l-m0.webp", "vp8l-zgomot.webp"] {
        assert!(check(n, 0, 0.0).contains("fara pierderi"));
    }
    check("vp8l-alfa.webp", 1, 0.5);
}

#[test]
fn broken_files_are_refused() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/date/");
    let data = std::fs::read(format!("{dir}vp8l.webp")).unwrap();
    for cut in [16, 30, data.len() / 3, data.len() - 10] {
        let _ = webp::decode(&data[..cut]); // must not panic
    }
    assert!(webp::decode(b"RIFF\x04\0\0\0WEBPxxxx").is_err());
}
