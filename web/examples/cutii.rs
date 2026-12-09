//! Every box of a page with its border box: `cargo run --release --example cutii -- page.html [width]`.
use cyber_web::css::media::Device;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::html::{Options, parse};
use cyber_web::style::{style_document, style_elements};

/// PNG pictures' sizes (read from their header), by `<img>` element.
struct Sizes(std::collections::HashMap<cyber_web::dom::NodeId, (f32, f32)>);
impl cyber_web::layout::Resources for Sizes {
    fn image_size(&self, node: cyber_web::dom::NodeId) -> Option<(f32, f32)> {
        self.0.get(&node).copied()
    }
}

fn sizes(doc: &cyber_web::dom::Document, page: &std::path::Path) -> Sizes {
    let mut out = std::collections::HashMap::new();
    let mut stack = vec![cyber_web::dom::Document::ROOT];
    while let Some(n) = stack.pop() {
        stack.extend(doc.children(n).iter());
        let Some(e) = doc.element(n) else { continue };
        if e.name != "img" {
            continue;
        }
        let Some(src) = e.attr("src") else { continue };
        let Ok(d) = std::fs::read(page.parent().unwrap().join(src)) else { continue };
        if d.len() > 24 && d.starts_with(b"\x89PNG") {
            let be = |i: usize| u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as f32;
            out.insert(n, (be(16), be(20)));
        }
    }
    Sizes(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let doc = parse(&std::fs::read_to_string(&args[0]).unwrap(), Options::default());
    let w: f32 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(800.0);
    let dev = Device { width: w, height: 600.0, print: false };
    let sheets: Vec<Sheet> = style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)).collect();
    let st = style_document(&doc, &sheets, dev);
    let res = sizes(&doc, std::path::Path::new(&args[0]));
    let lay = cyber_web::layout::layout(&doc, &st, &cyber_web::layout::MonoFonts, &res, w, 600.0);
    for (i, b) in lay.boxes.iter().enumerate() {
        let name = b.node.and_then(|n| doc.element(n)).map(|e| format!("<{} id={:?} class={:?}>", e.name, e.attr("id").unwrap_or(""), e.attr("class").unwrap_or(""))).unwrap_or_default();
        let r = b.frame.border_box();
        println!("{i:3} {:?} {:?} ({:.1}, {:.1}, {:.1} x {:.1}) {name}", b.kind, b.style.display, r.x, r.y, r.w, r.h);
    }
}
