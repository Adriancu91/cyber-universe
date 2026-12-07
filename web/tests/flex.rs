//! Flex layout (CSS Flexbox 1) on small pages, with the fixed-width test font of `layout.rs`:
//! with `font: 10px/20px` a character is 5 px wide and a line 20 px high, the baseline 13 px below its top.
//! The cases follow the examples of the standard; the numbers are worked out by hand.

use cyber_web::css::media::Device;
use cyber_web::css::selectors::{parse_list_str, select_all};
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::dom::{Document, NodeId};
use cyber_web::html::{Options, parse};
use cyber_web::layout::{Layout, MonoFonts, NoResources, Rect, layout};
use cyber_web::style::{style_document, style_elements};

const BASE: &str = "<style>html, body { margin: 0; font: 10px/20px x } p { margin: 0 }</style>";

fn lay(html: &str, w: f32) -> (Document, Layout) {
    let doc = parse(&(String::from(BASE) + html), Options::default());
    let dev = Device { width: w, height: 600.0, print: false };
    let sheets: Vec<Sheet> = style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)).collect();
    let st = style_document(&doc, &sheets, dev);
    let l = layout(&doc, &st, &MonoFonts, &NoResources, w, 600.0);
    (doc, l)
}

fn node(d: &Document, sel: &str) -> NodeId {
    select_all(d, Document::ROOT, &parse_list_str(sel).unwrap())[0]
}

fn bb(d: &Document, l: &Layout, sel: &str) -> Rect {
    let b = l.of_node[node(d, sel)][0];
    l.boxes[b].frame.border_box()
}

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn row_grows_into_free_space() {
    let (d, l) = lay(r#"<div id=c style="display:flex; width:300px"><div id=a style="width:50px">a</div><div id=b style="flex:1">b</div><div id=e style="width:100px">c</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a"), r(0.0, 0.0, 50.0, 20.0));
    assert_eq!(bb(&d, &l, "#b"), r(50.0, 0.0, 150.0, 20.0));
    assert_eq!(bb(&d, &l, "#e"), r(200.0, 0.0, 100.0, 20.0));
    assert_eq!(bb(&d, &l, "#c"), r(0.0, 0.0, 300.0, 20.0));
}

#[test]
fn grow_factors_share_the_space() {
    let (d, l) = lay(r#"<div style="display:flex; width:300px"><div id=a style="flex:1 1 0">a</div><div id=b style="flex:2 1 0">b</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!((bb(&d, &l, "#b").x, bb(&d, &l, "#b").w), (100.0, 200.0));
}

#[test]
fn shrink_with_a_min_limit() {
    let (d, l) = lay(r#"<div style="display:flex; width:300px"><div id=a style="width:200px">a</div><div id=b style="width:200px">b</div><div id=e style="width:200px">c</div></div>"#, 400.0);
    assert_eq!([bb(&d, &l, "#a").w, bb(&d, &l, "#b").w, bb(&d, &l, "#e").w], [100.0, 100.0, 100.0]);
    // The min-width violation freezes the first item; the other gives the rest (§9.7).
    let (d, l) = lay(r#"<div style="display:flex; width:250px"><div id=a style="width:200px; min-width:150px">a</div><div id=b style="width:200px">b</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").w, 150.0);
    assert_eq!(bb(&d, &l, "#b"), r(150.0, 0.0, 100.0, 20.0));
    // The automatic minimum: an item does not shrink below its longest word.
    let (d, l) = lay(r#"<div style="display:flex; width:100px"><div id=a style="width:100px">abcdefghijklmn</div><div id=b style="width:100px">b</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").w, 70.0);
    assert_eq!(bb(&d, &l, "#b").w, 30.0);
}

#[test]
fn justify_content_and_gap() {
    let two = |jc: &str| {
        let (d, l) = lay(&format!(r#"<div style="display:flex; width:300px; {jc}"><div id=a style="width:50px">a</div><div id=b style="width:50px">b</div></div>"#), 400.0);
        (bb(&d, &l, "#a").x, bb(&d, &l, "#b").x)
    };
    assert_eq!(two("justify-content:center"), (100.0, 150.0));
    assert_eq!(two("justify-content:flex-end"), (200.0, 250.0));
    assert_eq!(two("justify-content:space-between"), (0.0, 250.0));
    assert_eq!(two("justify-content:space-around"), (50.0, 200.0));
    assert_eq!(two("justify-content:space-evenly"), (66.666664, 183.33333));
    assert_eq!(two("gap:10px"), (0.0, 60.0));
    assert_eq!(two("flex-direction:row-reverse"), (250.0, 200.0));
    assert_eq!(two("flex-direction:row-reverse; justify-content:flex-start"), (250.0, 200.0));
}

#[test]
fn auto_margins_take_the_free_space() {
    let (d, l) = lay(r#"<div style="display:flex; width:300px; height:100px"><div id=a style="width:50px">a</div><div id=b style="width:50px; margin:auto">b</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").x, 0.0);
    assert_eq!(bb(&d, &l, "#b"), r(150.0, 40.0, 50.0, 20.0), "centred both ways");
}

#[test]
fn cross_axis_alignment() {
    let one = |ai: &str| {
        let (d, l) = lay(&format!(r#"<div style="display:flex; height:100px; {ai}"><div id=a style="width:50px">a</div></div>"#), 400.0);
        bb(&d, &l, "#a")
    };
    assert_eq!(one(""), r(0.0, 0.0, 50.0, 100.0), "stretch by default");
    assert_eq!(one("align-items:center"), r(0.0, 40.0, 50.0, 20.0));
    assert_eq!(one("align-items:flex-end"), r(0.0, 80.0, 50.0, 20.0));
    assert_eq!(one("align-items:start"), r(0.0, 0.0, 50.0, 20.0));
    // align-self wins over align-items.
    let (d, l) = lay(r#"<div style="display:flex; height:100px; align-items:center"><div id=a style="align-self:flex-end">a</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").y, 80.0);
}

#[test]
fn baseline_alignment() {
    let (d, l) = lay(r#"<div style="display:flex; align-items:baseline"><div id=a>a</div><div id=b style="font-size:20px; line-height:40px">b</div></div>"#, 400.0);
    // Baselines: 13 px into a, 10 + 16 = 26 px into b.
    assert_eq!(bb(&d, &l, "#a").y, 13.0);
    assert_eq!(bb(&d, &l, "#b").y, 0.0);
}

#[test]
fn column_direction() {
    let (d, l) = lay(r#"<div id=c style="display:flex; flex-direction:column; height:200px; width:100px"><div id=a>a</div><div id=b style="flex:1">b</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a"), r(0.0, 0.0, 100.0, 20.0));
    assert_eq!(bb(&d, &l, "#b"), r(0.0, 20.0, 100.0, 180.0));
    // Without a height, the column is as tall as its items; align-items:center shrinks them to fit.
    let (d, l) = lay(r#"<div id=c style="display:flex; flex-direction:column; width:100px; align-items:center"><div id=a>ab</div><div id=b>abcd</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#c").h, 40.0);
    assert_eq!(bb(&d, &l, "#a"), r(45.0, 0.0, 10.0, 20.0));
    assert_eq!(bb(&d, &l, "#b"), r(40.0, 20.0, 20.0, 20.0));
    let (d, l) = lay(r#"<div style="display:flex; flex-direction:column-reverse; width:100px"><div id=a>a</div><div id=b>b</div></div>"#, 400.0);
    assert_eq!((bb(&d, &l, "#a").y, bb(&d, &l, "#b").y), (20.0, 0.0));
}

#[test]
fn wrapping_into_lines() {
    let (d, l) = lay(r#"<div id=c style="display:flex; flex-wrap:wrap; width:130px; row-gap:5px"><div id=a style="width:60px">a</div><div id=b style="width:60px">b</div><div id=e style="width:60px">c</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a"), r(0.0, 0.0, 60.0, 20.0));
    assert_eq!(bb(&d, &l, "#b"), r(60.0, 0.0, 60.0, 20.0));
    assert_eq!(bb(&d, &l, "#e"), r(0.0, 25.0, 60.0, 20.0));
    assert_eq!(bb(&d, &l, "#c").h, 45.0);
    // align-content: lines packed at the end of a taller container.
    let (d, l) = lay(r#"<div style="display:flex; flex-flow:row wrap; width:100px; height:100px; align-content:flex-end"><div id=a style="width:60px">a</div><div id=b style="width:60px">b</div></div>"#, 400.0);
    assert_eq!((bb(&d, &l, "#a").y, bb(&d, &l, "#b").y), (60.0, 80.0));
    // wrap-reverse: the first line at the bottom.
    let (d, l) = lay(r#"<div style="display:flex; flex-wrap:wrap-reverse; width:100px"><div id=a style="width:60px">a</div><div id=b style="width:60px">b</div></div>"#, 400.0);
    assert_eq!((bb(&d, &l, "#a").y, bb(&d, &l, "#b").y), (20.0, 0.0));
}

#[test]
fn order_and_text_items() {
    let (d, l) = lay(r#"<div style="display:flex"><div id=a style="width:50px">a</div><div id=b style="width:50px; order:-1">b</div></div>"#, 400.0);
    assert_eq!((bb(&d, &l, "#a").x, bb(&d, &l, "#b").x), (50.0, 0.0));
    // Text becomes an anonymous item; an inline element becomes a block item beside it.
    let (d, l) = lay(r#"<div style="display:flex">hello<span id=s>world</span></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#s"), r(25.0, 0.0, 25.0, 20.0));
}

#[test]
fn inline_flex_and_absolute_children() {
    let (d, l) = lay(r#"<p><span id=c style="display:inline-flex; column-gap:10px"><span>ab</span><span>cd</span></span></p>"#, 400.0);
    assert_eq!(bb(&d, &l, "#c").w, 30.0);
    let (d, l) = lay(r#"<div style="display:flex; position:relative"><div id=x style="position:absolute; right:0; width:10px">x</div><div id=a style="width:50px">a</div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").x, 0.0, "an absolute child takes no place");
    assert_eq!(bb(&d, &l, "#x").x, 390.0);
}

#[test]
fn nested_flex_stretches_its_items() {
    // A column inside a stretched row item: the inner flex:1 item fills the row's height.
    let (d, l) = lay(r#"<div style="display:flex; height:100px"><div id=o style="display:flex; flex-direction:column; width:50px"><div id=a>a</div><div id=b style="flex:1">b</div></div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#o").h, 100.0);
    assert_eq!(bb(&d, &l, "#b"), r(0.0, 20.0, 50.0, 80.0));
}
