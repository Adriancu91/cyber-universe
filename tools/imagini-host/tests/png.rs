//! PNG: interlaced (Adam7) pictures, every filter, against PIL.

use imagini_host::png;

fn check(name: &str, tolerance: i32) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/date/");
    let data = std::fs::read(format!("{dir}{name}")).unwrap();
    let p = png::decode(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
    let r = std::fs::read(format!("{dir}{name}.rgb")).unwrap();
    let (w, h) = (u16::from_le_bytes([r[0], r[1]]) as usize, u16::from_le_bytes([r[2], r[3]]) as usize);
    assert_eq!((p.width, p.height), (w, h), "{name}");
    for (i, px) in p.pixels.iter().enumerate() {
        for (k, sh) in [16, 8, 0].into_iter().enumerate() {
            let d = (px >> sh & 0xFF) as i32 - r[4 + i * 3 + k] as i32;
            assert!(d.abs() <= tolerance, "{name}: pixel {} {}: {:06x}", i % w, i / w, px);
        }
    }
    assert!(p.kind.contains("intretesut"), "{}", p.kind);
}

#[test]
fn adam7() {
    check("adam7.png", 0);
    check("adam7-mic.png", 0);
    // Alpha over white: rounding may differ by one.
    check("adam7-alfa.png", 1);
}
