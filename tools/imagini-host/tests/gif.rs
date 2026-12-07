//! GIF: the first frame, exactly PIL's pixels (GIF is lossless).

use imagini_host::gif;

fn check(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/date/");
    let data = std::fs::read(format!("{dir}{name}")).unwrap();
    assert!(gif::is_gif(&data));
    let p = gif::decode(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
    let r = std::fs::read(format!("{dir}{name}.rgb")).unwrap();
    let (w, h) = (u16::from_le_bytes([r[0], r[1]]) as usize, u16::from_le_bytes([r[2], r[3]]) as usize);
    assert_eq!((p.width, p.height), (w, h), "{name}");
    let rgb = &r[4..];
    for (i, px) in p.pixels.iter().enumerate() {
        let theirs = (rgb[i * 3] as u32) << 16 | (rgb[i * 3 + 1] as u32) << 8 | rgb[i * 3 + 2] as u32;
        assert_eq!(*px, theirs, "{name}: pixel {} {}", i % w, i / w);
    }
    p.kind
}

#[test]
fn colours_interlace_transparency() {
    assert!(check("culori256.gif").starts_with("GIF 256 culori"));
    assert!(check("culori16.gif").starts_with("GIF 16 culori"));
    check("transparent.gif");
}

#[test]
fn first_frame_of_an_animation() {
    assert!(check("animat.gif").contains("animat"));
}

#[test]
fn broken_files_are_refused() {
    assert!(gif::decode(b"GIF89a").is_err());
    assert!(gif::decode(b"not a gif").is_err());
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/date/");
    let data = std::fs::read(format!("{dir}culori256.gif")).unwrap();
    for cut in [20, 100, data.len() / 2] {
        let _ = gif::decode(&data[..cut]); // must not panic
    }
}
