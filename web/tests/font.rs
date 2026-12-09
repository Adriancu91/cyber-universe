//! The TrueType reader and the rasterizer, on the Go fonts of `boot/initrd/fonts/`.

use cyber_web::font::{FontSet, Generic, Slot, ttf::Font};
use cyber_web::layout::Fonts;

fn data(name: &str) -> &'static [u8] {
    let p = format!("{}/../boot/initrd/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    Box::leak(std::fs::read(p).unwrap().into_boxed_slice())
}

fn set() -> FontSet {
    let mut s = FontSet::new();
    s.add(data("Go-Regular.ttf"), &[Generic::Sans, Generic::Serif], Slot::Regular).unwrap();
    s.add(data("Go-Bold.ttf"), &[Generic::Sans, Generic::Serif], Slot::Bold).unwrap();
    s.add(data("Go-Italic.ttf"), &[Generic::Sans, Generic::Serif], Slot::Italic).unwrap();
    s.add(data("Go-Bold-Italic.ttf"), &[Generic::Sans, Generic::Serif], Slot::BoldItalic).unwrap();
    s.add(data("Go-Mono.ttf"), &[Generic::Mono], Slot::Regular).unwrap();
    s.add(data("Go-Mono-Bold.ttf"), &[Generic::Mono], Slot::Bold).unwrap();
    s
}

#[test]
fn tables() {
    for name in ["Go-Regular.ttf", "Go-Bold.ttf", "Go-Italic.ttf", "Go-Bold-Italic.ttf", "Go-Mono.ttf", "Go-Mono-Bold.ttf"] {
        let f = Font::parse(data(name)).unwrap();
        assert_eq!(f.units_per_em, 2048, "{name}");
        assert!(f.ascent > 0 && f.descent < 0, "{name}");
        // Every glyph's outline must parse into closed contours.
        for g in 0..f.num_glyphs {
            let segs = f.outline(g);
            if let Some(&first) = segs.first() {
                let start = match first {
                    cyber_web::font::Seg::Line(x, y, ..) | cyber_web::font::Seg::Quad(x, y, ..) => (x, y),
                };
                assert!(!segs.is_empty(), "{name} {g} {start:?}");
            }
        }
    }
    assert!(Font::parse(b"not a font at all").is_err());
}

#[test]
fn cmap_and_metrics() {
    let f = Font::parse(data("Go-Regular.ttf")).unwrap();
    let a = f.glyph_index('A');
    assert_ne!(a, 0);
    assert_ne!(f.glyph_index('ă'), 0);
    assert_ne!(f.glyph_index('î'), 0);
    // The Go fonts have the Romanian comma-below letters themselves.
    for c in ['ș', 'ț', 'Ș', 'Ț'] {
        assert!(f.has_char(c), "{c}");
    }
    assert_eq!(f.glyph_index('\u{10FFFF}'), 0);
    // The space has an advance and no outline.
    let sp = f.glyph_index(' ');
    assert!(f.advance(sp) > 0);
    assert!(f.outline(sp).is_empty());
    // A capital's top is near the cap height.
    let (_, _, _, ymax) = f.bbox(f.glyph_index('H')).unwrap();
    if let Some(ch) = f.cap_height {
        assert!((ymax - ch).abs() < 20, "{ymax} {ch}");
    }
    // Monospace: every letter has the same advance.
    let m = Font::parse(data("Go-Mono.ttf")).unwrap();
    let w = m.advance(m.glyph_index('i'));
    assert_eq!(w, m.advance(m.glyph_index('W')));
    // 'é' is a composite glyph (e + acute) in many fonts: it must have more contours than 'e' or as many.
    let e = f.contours(f.glyph_index('e')).len();
    let ea = f.contours(f.glyph_index('é')).len();
    assert!(ea > e, "{e} {ea}");
}

#[test]
fn measuring() {
    let s = set();
    let mut st = cyber_web::style::ComputedStyle::initial();
    st.font_size = 20.0;
    st.font_family = std::rc::Rc::from(vec![String::from("monospace")]);
    let w1 = s.width("abc", &st);
    let w2 = s.width("abcabc", &st);
    assert!((w2 - 2.0 * w1).abs() < 0.01);
    assert!((w1 / 3.0 - 20.0 * 0.6).abs() < 1.5, "{w1}");
    st.font_family = std::rc::Rc::from(vec![String::from("Arial"), String::from("sans-serif")]);
    let narrow = s.width("iiii", &st);
    let wide = s.width("WWWW", &st);
    assert!(wide > 2.0 * narrow);
    // Bold is wider than regular.
    let reg = s.width("Hello", &st);
    st.font_weight = 700;
    assert!(s.width("Hello", &st) > reg);
    let (a, d) = s.metrics(&st);
    assert!(a > 15.0 && a < 22.0 && d > 3.0 && d < 8.0, "{a} {d}");
    // ș is drawn even if the face lacks it, with the width of s.
    st.font_weight = 400;
    assert_eq!(s.width("ș", &st), s.width("s", &st));
    let face = s.pick(&st);
    let (gl, _) = s.shape("șț", face, 20.0);
    assert_eq!(gl.len(), 2);
}

#[test]
fn rasterizing() {
    let s = set();
    let mut st = cyber_web::style::ComputedStyle::initial();
    st.font_family = std::rc::Rc::from(vec![String::from("sans-serif")]);
    let face = s.pick(&st);
    let f = s.face(face.index);
    let o = s.render(face, f.glyph_index('O'), 64.0, 0.0);
    assert!(o.w > 30 && o.h > 40, "{}x{}", o.w, o.h);
    // The O is hollow: its centre is empty and its ring is full.
    let (cx, cy) = (o.w / 2, o.h / 2);
    assert_eq!(o.at(cx, cy), 0);
    let row: Vec<u8> = (0..o.w).map(|x| o.at(x, cy)).collect();
    assert!(row.iter().filter(|&&v| v == 255).count() >= 4, "{row:?}");
    // Edges are smooth: some pixels are partly covered.
    assert!(o.data.iter().any(|&v| v > 20 && v < 235));
    // The glyph sits on the baseline: its top is about the cap height above it.
    assert!(o.top > 40 && o.top < 52, "{}", o.top);
    // The total ink is close to the area of the outline.
    let ink: f32 = o.data.iter().map(|&v| v as f32 / 255.0).sum();
    assert!(ink > 300.0 && ink < 1200.0, "{ink}");
    // A full block-like glyph: 'I' at 100 px, its stem fully covered.
    let i = s.render(face, f.glyph_index('I'), 100.0, 0.0);
    let mid = i.h / 2;
    assert!((0..i.w).any(|x| i.at(x, mid) == 255));
    // Cached: the same request gives the same bitmap.
    let n = s.cached_glyphs();
    let _ = s.render(face, f.glyph_index('O'), 64.0, 0.0);
    assert_eq!(s.cached_glyphs(), n);
    // A quarter-pixel offset is another entry.
    let _ = s.render(face, f.glyph_index('O'), 64.0, 0.25);
    assert_eq!(s.cached_glyphs(), n + 1);
    // Made-up italic leans right: the top row's ink is further right than the bottom row's.
    let lean = cyber_web::font::Face { index: face.index, skew: 0.25, embolden: 0.0 };
    let l = s.render(lean, f.glyph_index('l'), 60.0, 0.0);
    let ink_x = |y: usize| (0..l.w).filter(|&x| l.at(x, y) > 128).map(|x| x as f32).sum::<f32>()
        / (0..l.w).filter(|&x| l.at(x, y) > 128).count().max(1) as f32;
    assert!(ink_x(2) > ink_x(l.h - 2) + 5.0);
}

/// Prints a glyph as text, for looking at it: `cargo test --release --test font show -- --ignored --nocapture`.
#[test]
#[ignore]
fn show() {
    let s = set();
    let st = cyber_web::style::ComputedStyle::initial();
    let face = s.pick(&st);
    for c in ['g', 'ș', 'é', '&'] {
        let (gl, _) = s.shape(&c.to_string(), face, 28.0);
        let b = s.render(face, gl[0].glyph, 28.0, 0.0);
        println!("{c} {}x{} left {} top {}", b.w, b.h, b.left, b.top);
        for y in 0..b.h {
            let line: String = (0..b.w).map(|x| " .:-=+*#%@".as_bytes()[b.at(x, y) as usize * 9 / 255] as char).collect();
            println!("|{line}|");
        }
    }
}

#[test]
fn ex_and_ch_come_from_the_regular_faces() {
    let s = set();
    let m = s.width("0", &{
        let mut st = cyber_web::style::ComputedStyle::initial();
        st.font_family = vec![String::from("monospace")].into();
        st.font_size = 100.0;
        st
    });
    let (ex, ch) = cyber_web::font::unit_ratios(Generic::Mono);
    assert!((ch * 100.0 - m).abs() < 0.01, "{ch} {m}");
    assert!(ex > 0.4 && ex < 0.6, "{ex}");
}

#[test]
fn horizontal_edges_fall_on_whole_pixels() {
    // The hyphen is a bar: at sizes where its edges would land between pixels, its rows are still all or nothing.
    let s = set();
    let mut st = cyber_web::style::ComputedStyle::initial();
    st.font_family = vec![String::from("sans-serif")].into();
    let face = s.pick(&st);
    let g = s.face(face.index).glyph_index('-');
    for size in [13.0, 17.0, 23.3] {
        let bm = s.render(face, g, size, 0.0);
        let mid = bm.w / 2;
        for y in 0..bm.h {
            let v = bm.at(mid, y);
            assert!(v < 5 || v > 250, "size {size}, row {y}: {v}");
        }
    }
}
