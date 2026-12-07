//! Which boxes stick out to the right: `cargo run --release --example lat -- page.html sheet.css ...`.
use cyber_web::css::media::Device;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::html::{Options, parse};
use cyber_web::style::{style_document, style_elements};
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let doc = parse(&std::fs::read_to_string(&args[0]).unwrap(), Options::default());
    let dev = Device { width: 1024.0, height: 768.0, print: false };
    let mut sheets: Vec<Sheet> = args[1..].iter().map(|p| Sheet::parse(&std::fs::read_to_string(p).unwrap(), Origin::Author)).collect();
    sheets.extend(style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)));
    let st = style_document(&doc, &sheets, dev);
    let lay = cyber_web::layout::layout(&doc, &st, &cyber_web::layout::MonoFonts, &cyber_web::layout::NoResources, 1024.0, 768.0);
    let mut v: Vec<(f32, usize)> = lay.boxes.iter().enumerate().map(|(i, b)| (b.frame.border_box().right(), i)).collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    for (r, i) in v.iter().take(8) {
        let b = &lay.boxes[*i];
        let name = b.node.and_then(|n| doc.element(n)).map(|e| format!("{} id={:?} class={:?}", e.name, e.attr("id"), e.attr("class"))).unwrap_or_default();
        println!("{:.0} {:?} {:?} pos={:?} w={:.0} {}", r, b.kind, b.style.display, b.style.position, b.frame.content.w, name);
    }
}
