//! Speed of the cascade: `cargo run --release --example stil -- page.html [sheet.css ...]`.
//! Prints the times for HTML, CSS and the cascade, and how many distinct styles were made.

use cyber_web::css::media::Device;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::html::{Options, parse};
use cyber_web::style::{ComputedStyle, style_document, style_elements};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let html = std::fs::read_to_string(&args[0]).unwrap();
    let dev = Device { width: 1024.0, height: 768.0, print: false };
    let t = Instant::now();
    let doc = parse(&html, Options::default());
    let t_html = t.elapsed();
    let t = Instant::now();
    let mut sheets: Vec<Sheet> = args[1..].iter().map(|p| Sheet::parse(&std::fs::read_to_string(p).unwrap(), Origin::Author)).collect();
    sheets.extend(style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)));
    let t_css = t.elapsed();
    let rules: usize = sheets.iter().map(|s| s.rules.len()).sum();
    let mut all = vec![cyber_web::style::ua_sheet()];
    all.extend(sheets.iter().cloned());
    let sty = cyber_web::style::Styler::new(&doc, &all, dev, Default::default());
    println!("index id/class/tag/rest: {:?}", sty.index_stats());
    let t = Instant::now();
    let _ = sty.run();
    println!("doar run: {:?}", t.elapsed());
    let t = Instant::now();
    let st = style_document(&doc, &sheets, dev);
    let t_style = t.elapsed();
    let t = Instant::now();
    let lay = cyber_web::layout::layout(&doc, &st, &cyber_web::layout::MonoFonts, &cyber_web::layout::NoResources, 1024.0, 768.0);
    let lines: usize = lay.boxes.iter().map(|b| b.lines.len()).sum();
    println!("layout (font fix) {:?}: {} cutii, {} randuri, pagina {}x{} px", t.elapsed(), lay.boxes.len(), lines, lay.width, lay.height);
    // The same with the Go fonts.
    let fonts = go_fonts();
    let t = Instant::now();
    let lay = cyber_web::layout::layout(&doc, &st, &fonts, &cyber_web::layout::NoResources, 1024.0, 768.0);
    let lines: usize = lay.boxes.iter().map(|b| b.lines.len()).sum();
    println!("layout (Go) {:?}: {} cutii, {} randuri, pagina {}x{} px", t.elapsed(), lay.boxes.len(), lines, lay.width, lay.height);
    let mut ptrs: Vec<usize> = st.of.iter().flatten().map(|r| std::rc::Rc::as_ptr(r) as usize).collect();
    let elements = ptrs.len();
    ptrs.sort();
    ptrs.dedup();
    println!(
        "{} noduri, {} elemente, {} reguli; html {:?}, css {:?}, cascada {:?}; {} stiluri distincte x {} octeti = {} KiB",
        doc.nodes.len(),
        elements,
        rules,
        t_html,
        t_css,
        t_style,
        ptrs.len(),
        std::mem::size_of::<ComputedStyle>(),
        ptrs.len() * std::mem::size_of::<ComputedStyle>() / 1024
    );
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
