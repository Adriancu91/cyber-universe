//! `cargo run --release --example viteza -- page.html`: how long parsing a page takes and how many nodes it makes.
fn main() {
    let path = std::env::args().nth(1).expect("viteza <fisier.html>");
    let html = std::fs::read_to_string(&path).unwrap();
    let t = std::time::Instant::now();
    let doc = cyber_web::html::parse(&html, cyber_web::html::Options { scripting: false, xml: false });
    let el = t.elapsed();
    let elements = doc.nodes.iter().filter(|n| matches!(n.data, cyber_web::dom::NodeData::Element(_))).count();
    println!("{} octeti, {} noduri ({} elemente), {:?}", html.len(), doc.nodes.len(), elements, el);
}
