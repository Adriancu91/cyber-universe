//! Every box of a page with its border box: `cargo run --release --example cutii -- page.html [width]`.
use cyber_web::css::media::Device;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::html::{Options, parse};
use cyber_web::style::{style_document, style_elements};
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let doc = parse(&std::fs::read_to_string(&args[0]).unwrap(), Options::default());
    let w: f32 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(800.0);
    let dev = Device { width: w, height: 600.0, print: false };
    let sheets: Vec<Sheet> = style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)).collect();
    let st = style_document(&doc, &sheets, dev);
    let lay = cyber_web::layout::layout(&doc, &st, &cyber_web::layout::MonoFonts, &cyber_web::layout::NoResources, w, 600.0);
    for (i, b) in lay.boxes.iter().enumerate() {
        let name = b.node.and_then(|n| doc.element(n)).map(|e| format!("<{} id={:?} class={:?}>", e.name, e.attr("id").unwrap_or(""), e.attr("class").unwrap_or(""))).unwrap_or_default();
        let r = b.frame.border_box();
        println!("{i:3} {:?} {:?} ({:.1}, {:.1}, {:.1} x {:.1}) {name}", b.kind, b.style.display, r.x, r.y, r.w, r.h);
    }
}
