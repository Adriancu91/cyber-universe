//! Draws a page into a picture, for looking at it on the host:
//! `cargo run --release --example randeaza -- page.html out.ppm [width] [sheet.css ...]`.
//! The whole page is drawn (up to 6000 px tall); the times of every stage are printed.

use cyber_web::css::media::Device;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::html::{Options, parse};
use cyber_web::paint::{NoImages, Target, build, draw};
use cyber_web::style::{style_document, style_elements};
use std::io::Write;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let html = std::fs::read_to_string(&args[0]).unwrap();
    let width: usize = args.get(2).and_then(|w| w.parse().ok()).unwrap_or(1024);
    let dev = Device { width: width as f32, height: 768.0, print: false };
    let t = Instant::now();
    let doc = parse(&html, Options::default());
    let mut sheets: Vec<Sheet> = args.iter().skip(3).map(|p| Sheet::parse(&std::fs::read_to_string(p).unwrap(), Origin::Author)).collect();
    sheets.extend(style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)));
    let st = style_document(&doc, &sheets, dev);
    let t_style = t.elapsed();
    let fonts = go_fonts();
    let t = Instant::now();
    let lay = cyber_web::layout::layout(&doc, &st, &fonts, &cyber_web::layout::NoResources, width as f32, 768.0);
    let t_layout = t.elapsed();
    let t = Instant::now();
    let list = build(&lay);
    let t_list = t.elapsed();
    let h = (lay.height.ceil() as usize).clamp(1, 6000);
    let mut px = vec![0x00FF_FFFFu32; width * h];
    let t = Instant::now();
    draw(&list, &mut Target { pixels: &mut px, width, height: h, stride: width, scroll_x: 0.0, scroll_y: 0.0 }, &fonts, &NoImages);
    let t_draw = t.elapsed();
    println!(
        "html+css+cascada {t_style:?}, asezare {t_layout:?}, lista {t_list:?} ({} elemente), desen {t_draw:?} ({width}x{h}), {} glife in cache",
        list.items.len(),
        fonts.cached_glyphs()
    );
    let mut f = std::fs::File::create(&args[1]).unwrap();
    write!(f, "P6\n{width} {h}\n255\n").unwrap();
    let bytes: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    f.write_all(&bytes).unwrap();
}

fn go_fonts() -> cyber_web::font::FontSet {
    use cyber_web::font::{FontSet, Generic::*, Slot::*};
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../boot/initrd/fonts/");
    let mut s = FontSet::new();
    for (f, g, slot) in [
        ("Go-Regular.ttf", &[Sans, Serif][..], Regular),
        ("Go-Bold.ttf", &[Sans, Serif][..], Bold),
        ("Go-Italic.ttf", &[Sans, Serif][..], Italic),
        ("Go-Bold-Italic.ttf", &[Sans, Serif][..], BoldItalic),
        ("Go-Mono.ttf", &[Mono][..], Regular),
        ("Go-Mono-Bold.ttf", &[Mono][..], Bold),
    ] {
        let d: &'static [u8] = Box::leak(std::fs::read(format!("{dir}{f}")).unwrap().into_boxed_slice());
        s.add(d, g, slot).unwrap();
    }
    s
}
