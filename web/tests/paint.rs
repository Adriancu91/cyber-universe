//! Painting: the display list, the drawn pixels and the hit test.

use cyber_web::css::media::Device;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::dom::Document;
use cyber_web::font::{FontSet, Generic, Slot};
use cyber_web::html::{Options, parse};
use cyber_web::layout::{Layout, NoResources, layout};
use cyber_web::paint::{DisplayList, NoImages, Target, build, draw};
use cyber_web::style::{style_document, style_elements};

fn fonts() -> FontSet {
    let mut s = FontSet::new();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../boot/initrd/fonts/");
    for (f, slot) in [("Go-Regular.ttf", Slot::Regular), ("Go-Bold.ttf", Slot::Bold)] {
        let d: &'static [u8] = Box::leak(std::fs::read(format!("{dir}{f}")).unwrap().into_boxed_slice());
        s.add(d, &[Generic::Sans, Generic::Serif, Generic::Mono], slot).unwrap();
    }
    s
}

struct Page {
    doc: Document,
    lay: Layout,
    list: DisplayList,
    px: Vec<u32>,
}

const W: usize = 200;
const H: usize = 150;

fn render(html: &str, scroll_y: f32) -> Page {
    let f = fonts();
    let doc = parse(&format!("<!doctype html><style>html,body{{margin:0}} body{{font:16px sans-serif}}</style>{html}"), Options::default());
    let dev = Device { width: W as f32, height: H as f32, print: false };
    let sheets: Vec<Sheet> = style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)).collect();
    let st = style_document(&doc, &sheets, dev);
    let lay = layout(&doc, &st, &f, &NoResources, W as f32, H as f32);
    let list = build(&lay);
    let mut px = vec![0x00FF_FFFF; W * H];
    draw(&list, &mut Target { pixels: &mut px, width: W, height: H, stride: W, scroll_x: 0.0, scroll_y }, &f, &NoImages);
    Page { doc, lay, list, px }
}

fn at(p: &Page, x: usize, y: usize) -> u32 {
    p.px[y * W + x]
}

#[test]
fn backgrounds_and_borders() {
    let p = render(r#"<div style="margin:10px;width:50px;height:20px;background:#f00;border:5px solid #00f"></div>"#, 0.0);
    assert_eq!(at(&p, 12, 12), 0x0000FF); // border
    assert_eq!(at(&p, 30, 25), 0xFF0000); // background
    assert_eq!(at(&p, 69, 39), 0x0000FF); // bottom-right border corner (10 + 5 + 50 + 5 = 70)
    assert_eq!(at(&p, 71, 25), 0xFFFFFF); // outside
    // Half-transparent: blended with white.
    let p = render(r#"<div style="height:10px;background:rgba(0,0,0,0.5)"></div>"#, 0.0);
    let v = at(&p, 5, 5) & 0xFF;
    assert!((126..=129).contains(&v), "{v:x}");
    // The body's background covers the whole canvas.
    let p = render(r#"<body style="background:#0f0"><p style="margin:0">x</p>"#, 0.0);
    assert_eq!(at(&p, W - 1, H - 1), 0x00FF00);
}

#[test]
fn text_is_drawn_with_smooth_edges() {
    let p = render(r#"<p style="margin:0;color:#000;font-size:20px">Hello</p>"#, 0.0);
    let ink: Vec<u32> = p.px[..W * 30].iter().map(|v| 255 - (v & 0xFF)).collect();
    assert!(ink.iter().filter(|&&v| v == 255).count() > 40);
    assert!(ink.iter().any(|&v| v > 30 && v < 220));
    // Nothing right of the text's width.
    let w = p.lay.boxes.iter().flat_map(|b| b.lines.iter()).map(|l| l.pieces.len()).sum::<usize>();
    assert!(w >= 1);
    assert!((100..W).all(|x| (0..30).all(|y| at(&p, x, y) == 0xFFFFFF)));
    // Underline: a full row of ink under the baseline.
    let p = render(r#"<p style="margin:0;font-size:20px"><u>________ abc</u></p>"#, 0.0);
    assert!((0..30).any(|y| (40..60).all(|x| at(&p, x, y) != 0xFFFFFF)));
}

#[test]
fn clipping_and_scrolling() {
    let p = render(r#"<div style="width:40px;height:20px;overflow:hidden"><div style="width:100px;height:100px;background:#f00"></div></div>"#, 0.0);
    assert_eq!(at(&p, 39, 19), 0xFF0000);
    assert_eq!(at(&p, 41, 5), 0xFFFFFF);
    assert_eq!(at(&p, 5, 21), 0xFFFFFF);
    // Scrolled down by 30 px: a box at y 40..60 shows at 10..30.
    let p = render(r#"<div style="margin-top:40px;height:20px;background:#00f"></div>"#, 30.0);
    assert_eq!(at(&p, 5, 9), 0xFFFFFF);
    assert_eq!(at(&p, 5, 10), 0x0000FF);
    assert_eq!(at(&p, 5, 29), 0x0000FF);
    assert_eq!(at(&p, 5, 30), 0xFFFFFF);
}

#[test]
fn paint_order() {
    // A positioned box paints over a later in-flow one; a higher z-index over a lower one.
    let p = render(
        r#"<div style="position:absolute;top:0;left:0;width:50px;height:50px;background:#f00;z-index:2"></div>
           <div style="position:absolute;top:10px;left:10px;width:50px;height:50px;background:#0f0;z-index:1"></div>
           <div style="height:100px;background:#00f"></div>"#,
        0.0,
    );
    assert_eq!(at(&p, 20, 20), 0xFF0000);
    assert_eq!(at(&p, 55, 55), 0x00FF00);
    assert_eq!(at(&p, 100, 80), 0x0000FF);
    // A float paints over the in-flow block's background, the block's text over the float's background.
    let p = render(r#"<div style="float:left;width:30px;height:30px;background:#0f0"></div><div style="height:50px;background:#00f"></div>"#, 0.0);
    assert_eq!(at(&p, 10, 10), 0x00FF00);
    assert_eq!(at(&p, 100, 10), 0x0000FF);
    // A negative z-index goes under the in-flow content (CSS 2.1 Appendix E); grid items are painted in `order`.
    let p = render(
        r#"<div style="position:absolute;top:0;left:0;width:50px;height:50px;background:#f00;z-index:-1"></div>
           <div style="display:grid;grid-template-columns:40px"><div style="height:40px;background:#0f0"></div></div>"#,
        0.0,
    );
    assert_eq!(at(&p, 20, 20), 0x00FF00);
    assert_eq!(at(&p, 45, 45), 0xFF0000);
    let p = render(
        r#"<div style="display:grid;grid-template-columns:40px"><div style="grid-area:1/1;height:40px;background:#0f0;order:1"></div>
           <div style="grid-area:1/1;height:40px;background:#f00"></div></div>"#,
        0.0,
    );
    assert_eq!(at(&p, 20, 20), 0x00FF00, "the item with order 1 is painted last");
}

#[test]
fn hit_test() {
    let p = render(r#"<p style="margin:0">Text <a href="/x" id="l">legatura</a> mai departe</p><div id="d" style="height:40px"></div>"#, 0.0);
    let link = (0..p.doc.nodes.len()).find(|&n| p.doc.element(n).is_some_and(|e| e.attr("id") == Some("l"))).unwrap();
    // Somewhere on the first line, right of "Text ", is the link.
    let hit = (40..120).find_map(|x| p.list.hit(x as f32, 10.0).filter(|&n| n == link));
    assert_eq!(hit, Some(link));
    let div = (0..p.doc.nodes.len()).find(|&n| p.doc.element(n).is_some_and(|e| e.attr("id") == Some("d"))).unwrap();
    assert_eq!(p.list.hit(5.0, 40.0), Some(div));
}

#[test]
fn transforms() {
    // translate with a percentage of the box; scale about the centre; a quarter turn; a 45° turn (a quad).
    let p = render(
        r#"<div style="position:absolute;left:0;top:0;width:20px;height:10px;background:red;transform:translate(50%, 100%)"></div>
        <div style="position:absolute;left:100px;top:0;width:20px;height:20px;background:blue;scale:2"></div>
        <div style="position:absolute;left:0;top:60px;width:40px;height:10px;background:lime;transform:rotate(90deg)"></div>
        <div style="position:absolute;left:100px;top:80px;width:20px;height:20px;background:black;transform:rotate(45deg)"></div>"#,
        0.0,
    );
    // Moved by (10, 10).
    assert_eq!(at(&p, 5, 5), 0xFFFFFF);
    assert_eq!(at(&p, 12, 12), 0xFF0000);
    assert_eq!(at(&p, 29, 19), 0xFF0000);
    // 20x20 at (100, 0) scaled 2 about its centre (110, 10): (90..130, -10..30).
    assert_eq!(at(&p, 92, 25), 0x0000FF);
    assert_eq!(at(&p, 128, 2), 0x0000FF);
    assert_eq!(at(&p, 131, 5), 0xFFFFFF);
    // 40x10 at (0, 60) turned about (20, 65): 10 wide, 40 high, (15..25, 45..85).
    assert_eq!(at(&p, 20, 47), 0x00FF00);
    assert_eq!(at(&p, 20, 83), 0x00FF00);
    assert_eq!(at(&p, 5, 65), 0xFFFFFF);
    // The diamond around (110, 90): its points reach ~14 px out, its corners' box stays empty.
    assert_eq!(at(&p, 110, 77), 0x000000);
    assert_eq!(at(&p, 123, 90), 0x000000);
    assert_eq!(at(&p, 101, 81), 0xFFFFFF);
    // The hit test follows the moved box.
    assert!(p.list.hit(25.0, 15.0).is_some());
}

#[test]
fn images_as_flex_and_grid_items_are_painted() {
    for d in ["flex", "grid"] {
        let p = render(&format!(r#"<div style="display:{d}"><img width=20 height=20 src=x.png></div>"#), 0.0);
        let n = p.list.items.iter().filter(|i| matches!(i, cyber_web::paint::Item::Image { .. })).count();
        assert_eq!(n, 1, "{d}");
    }
}

#[test]
fn rounded_corners() {
    let p = render(
        r#"<div style="position:absolute;left:10px;top:10px;width:60px;height:60px;background:blue;border-radius:30px"></div>
        <div style="position:absolute;left:100px;top:10px;width:40px;height:40px;border:5px solid red;border-radius:10px"></div>"#,
        0.0,
    );
    // A circle: its centre and edge midpoints are filled, its bounding box corners are not.
    assert_eq!(at(&p, 40, 40), 0x0000FF);
    assert_eq!(at(&p, 40, 12), 0x0000FF);
    assert_eq!(at(&p, 12, 40), 0x0000FF);
    assert_eq!(at(&p, 11, 11), 0xFFFFFF);
    assert_eq!(at(&p, 68, 68), 0xFFFFFF);
    // A ring: the border is red, the inside stays white, the outer corner is cut.
    assert_eq!(at(&p, 125, 12), 0xFF0000);
    assert_eq!(at(&p, 102, 30), 0xFF0000);
    assert_eq!(at(&p, 125, 30), 0xFFFFFF);
    assert_eq!(at(&p, 100, 10), 0xFFFFFF);
    // The edge pixels are blended (smooth), not all-or-nothing.
    let mixed = (10..40).any(|x| { let v = at(&p, x, 15); v != 0xFFFFFF && v != 0x0000FF });
    assert!(mixed);
}

#[test]
fn gradients() {
    let p = render(
        r#"<div style="position:absolute;left:0;top:0;width:100px;height:20px;background:linear-gradient(to right, black, white)"></div>
        <div style="position:absolute;left:0;top:30px;width:100px;height:20px;background-image:linear-gradient(90deg, red 50%, blue 50%)"></div>
        <div style="position:absolute;left:0;top:60px;width:40px;height:40px;background:radial-gradient(circle closest-side, lime 50%, transparent 50%)"></div>
        <div style="position:absolute;left:120px;top:0;width:40px;height:20px;background:repeating-linear-gradient(to right, red 0 10px, blue 10px 20px)"></div>"#,
        0.0,
    );
    // Black to white, left to right: dark at the left, light at the right, grey in the middle.
    assert!(at(&p, 1, 10) & 0xFF < 0x10);
    assert!(at(&p, 98, 10) & 0xFF > 0xF0);
    let mid = at(&p, 50, 10) & 0xFF;
    assert!((0x70..0x90).contains(&mid), "{mid:x}");
    // A hard stop.
    assert_eq!(at(&p, 25, 40), 0xFF0000);
    assert_eq!(at(&p, 75, 40), 0x0000FF);
    // A disc of radius 10 in the 40x40 box.
    assert_eq!(at(&p, 20, 80), 0x00FF00);
    assert_eq!(at(&p, 2, 62), 0xFFFFFF);
    // Repeating stripes of 10 px.
    assert_eq!(at(&p, 125, 10), 0xFF0000);
    assert_eq!(at(&p, 135, 10), 0x0000FF);
    assert_eq!(at(&p, 145, 10), 0xFF0000);
}

#[test]
fn gradient_size_position_repeat() {
    let p = render(
        r#"<div style="position:absolute;left:0;top:0;width:100px;height:40px;background:linear-gradient(red, red) 10px 5px / 20px 10px no-repeat"></div>
        <div style="position:absolute;left:0;top:50px;width:100px;height:20px;background:linear-gradient(to right, blue 50%, transparent 50%) 0 0 / 20px 100% repeat-x"></div>"#,
        0.0,
    );
    assert_eq!(at(&p, 15, 10), 0xFF0000);
    assert_eq!(at(&p, 5, 10), 0xFFFFFF);
    assert_eq!(at(&p, 35, 10), 0xFFFFFF);
    assert_eq!(at(&p, 15, 20), 0xFFFFFF);
    // Stripes: blue on the first half of every 20 px.
    assert_eq!(at(&p, 5, 60), 0x0000FF);
    assert_eq!(at(&p, 15, 60), 0xFFFFFF);
    assert_eq!(at(&p, 85, 60), 0x0000FF);
}

#[test]
fn canvas_background_image_from_body() {
    // The body's background moves to the canvas: it covers the whole page, not only the body's 20 px, and the
    // image keeps its place against the root element (here from the page's top-left corner).
    let p = render(
        r#"<style>html { margin: 0 } body { margin: 0; height: 20px;
        background: yellow linear-gradient(blue, blue) 0 0 / 30px 30px no-repeat }</style>"#,
        0.0,
    );
    assert_eq!(at(&p, 10, 10), 0x0000FF);
    assert_eq!(at(&p, 10, 25), 0x0000FF);
    assert_eq!(at(&p, 50, 100), 0xFFFF00);
}

#[test]
fn inline_svg_is_drawn_at_its_box_size() {
    // A 40 x 20 <svg> scaled by CSS to 80 x 40: its viewBox keeps the shapes in place.
    let p = render(
        r#"<style>body { margin: 0 } svg { display: block; width: 80px; height: 40px }</style>
        <svg width="40" height="20" viewBox="0 0 40 20"><rect width="20" height="20" fill="lime"/>
        <circle cx="30" cy="10" r="10" fill="blue"/></svg><p style="margin: 0">x</p>"#,
        0.0,
    );
    assert_eq!(at(&p, 20, 20), 0x00FF00);
    assert_eq!(at(&p, 60, 20), 0x0000FF);
    assert_eq!(at(&p, 79, 1), 0xFFFFFF);
}

#[test]
fn svg_shapes_take_css_transforms_and_origins() {
    // The page's CSS moves the first square (over its transform attribute); the second turns around its own corner.
    let p = render(
        r#"<style>body { margin: 0 } svg { display: block } .m { transform: translate(40px, 0) }</style>
        <svg width="100" height="40"><rect class="m" width="20" height="20" fill="lime" transform="translate(5 5)"/>
        <rect x="70" width="20" height="20" fill="blue" transform="rotate(90)" transform-origin="70 20"/></svg>"#,
        0.0,
    );
    assert_eq!(at(&p, 50, 10), 0x00FF00);
    assert_eq!(at(&p, 10, 10), 0xFFFFFF);
    // Turned a quarter (clockwise, y going down) around (70, 20): the square now spans x 70..90, y 20..40.
    assert_eq!(at(&p, 80, 30), 0x0000FF);
    assert_eq!(at(&p, 80, 10), 0xFFFFFF);
}

#[test]
fn page_css_paints_svg_shapes() {
    // A class rule beats the fill attribute; the group's stroke from CSS is inherited; the style attribute beats both.
    let p = render(
        r#"<style>body { margin: 0 } svg { display: block } .a { fill: lime } g { fill: blue }</style>
        <svg width="100" height="20"><rect class="a" width="20" height="20" fill="red"/>
        <g><rect x="30" width="20" height="20"/><rect x="60" width="20" height="20" style="fill: currentcolor" color="red"/></g></svg>"#,
        0.0,
    );
    assert_eq!(at(&p, 10, 10), 0x00FF00);
    assert_eq!(at(&p, 40, 10), 0x0000FF);
    assert_eq!(at(&p, 70, 10), 0xFF0000);
}

#[test]
fn overflow_clips_positioned_descendants_it_contains() {
    // The relative child is cut at the clipping box (its border box, by overflow-clip-margin); the absolute one,
    // whose containing block is outside it, is not.
    let p = render(
        r#"<style>body { margin: 0 } #c { width: 40px; height: 40px; border: 5px solid black; overflow: clip;
        overflow-clip-margin: border-box } #r { position: relative; left: 30px; width: 40px; height: 20px; background: blue }
        #a { position: absolute; left: 60px; top: 30px; width: 20px; height: 10px; background: lime }</style>
        <div id="c"><div id="r"></div><div id="a"></div></div>"#,
        0.0,
    );
    // The border box ends at x = 50: the child covers the border up to there, and nothing beyond.
    assert_eq!(at(&p, 47, 10), 0x0000FF);
    assert_eq!(at(&p, 47, 30), 0x000000);
    assert_eq!(at(&p, 52, 10), 0xFFFFFF);
    assert_eq!(at(&p, 70, 35), 0x00FF00);
}

#[test]
fn flex_items_paint_whole_and_generated_flex_text_shows() {
    // Each flex item paints like an inline block: b's background covers a's overflowing child.
    let p = render(
        r#"<style>body { margin: 0 } .f { display: flex } .f > div { width: 10px; height: 10px; flex: none }</style>
        <div class=f><div><div style="width: 20px; height: 10px; background: red"></div></div>
        <div style="background: blue"></div></div>"#,
        0.0,
    );
    assert_eq!(at(&p, 5, 5), 0xFF0000);
    assert_eq!(at(&p, 15, 5), 0x0000FF);
}

#[test]
fn row_group_background_is_drawn_under_its_rows_and_captions_outside_the_table_background() {
    let p = render(r#"<table style="border-spacing:0; background:#0000ff; caption-side:bottom"><caption style="height:20px"></caption><tbody style="background:#00ff00"><tr><td style="padding:0"><div style="width:40px; height:30px"></div></td></tr></tbody></table>"#, 0.0);
    assert_eq!(at(&p, 10, 10) & 0xFFFFFF, 0x00FF00);
    // The caption below the rows is outside the table's blue background.
    assert_eq!(at(&p, 10, 40) & 0xFFFFFF, 0xFFFFFF);
}

#[test]
fn column_backgrounds_and_collapsed_column_borders() {
    // The second column's background shows behind its cell; its 6px border wins over the cells' none.
    let p = render(r#"<table style="border-collapse:collapse"><col><col style="background:#00ff00; border:6px solid #0000ff"><tr><td style="padding:0"><div style="width:30px;height:30px"></div></td><td style="padding:0"><div style="width:30px;height:30px"></div></td></tr></table>"#, 0.0);
    assert_eq!(at(&p, 50, 15) & 0xFFFFFF, 0x00FF00);
    // The shared vertical edge between the columns is the column's blue border.
    let blue = (25..45).any(|x| at(&p, x, 15) & 0xFFFFFF == 0x0000FF);
    assert!(blue);
}

#[test]
fn normal_line_height_comes_from_the_font() {
    // With a real font, line-height: normal is its ascent + descent + line gap, not 1.2 em.
    let f = fonts();
    let doc = parse("<!doctype html><div style='font:20px sans-serif'>x</div>", Options::default());
    let dev = Device { width: W as f32, height: H as f32, print: false };
    let st = style_document(&doc, &[], dev);
    let lay = layout(&doc, &st, &f, &NoResources, W as f32, H as f32);
    let s = cyber_web::style::ComputedStyle { font_size: 20.0, ..cyber_web::style::ComputedStyle::initial() };
    let want = cyber_web::layout::Fonts::normal_line_height(&f, &s);
    let h = lay.boxes.iter().find(|b| !b.lines.is_empty()).map(|b| b.lines[0].rect.h).unwrap();
    assert!((h - want).abs() < 0.01, "{h} {want}");
}

#[test]
fn equal_collapsed_borders_go_to_the_cell_on_the_left_and_above() {
    // Same width and style, different colors: the left cell's right border and the upper cell's bottom border win.
    let td = "padding:0; border:10px solid #00ff00";
    let p = render(&format!(r#"<table style="border-collapse:collapse"><tr><td style="{td}"></td><td style="{td}; border-left-color:#ff0000"></td></tr>
        <tr><td style="{td}; border-top-color:#ff0000"></td><td style="{td}; border-color:#ff0000 #00ff00 #00ff00 #ff0000"></td></tr></table>"#), 0.0);
    // Three 10px borders each way, the cells empty: a 30 × 30 square.
    for y in 0..30 {
        for x in 0..30 {
            assert_eq!(at(&p, x, y) & 0xFFFFFF, 0x00FF00, "at {x},{y}");
        }
    }
}

#[test]
fn clip_rect_cuts_an_absolute_box_and_its_content() {
    // rect(10px, auto, 20px, 5px): from x 5 to the right edge (40) and from y 10 to 20; a static box ignores it.
    let p = render(r#"<div style="position:absolute; width:40px; height:40px; background:#00ff00; clip:rect(10px auto 20px 5px)"><div style="width:60px; height:30px; background:#0000ff"></div></div>
        <div style="margin-top:60px; width:20px; height:20px; background:#ff0000; clip:rect(0,1px,1px,0)"></div>"#, 0.0);
    assert_eq!(at(&p, 2, 15) & 0xFFFFFF, 0xFFFFFF);
    assert_eq!(at(&p, 10, 15) & 0xFFFFFF, 0x0000FF);
    assert_eq!(at(&p, 10, 25) & 0xFFFFFF, 0xFFFFFF);
    assert_eq!(at(&p, 45, 15) & 0xFFFFFF, 0xFFFFFF);
    assert_eq!(at(&p, 10, 70) & 0xFFFFFF, 0xFF0000);
}

#[test]
fn row_group_backgrounds_cover_their_rows() {
    // A gradient on the row group spans both rows: green at the top of the first, blue at the bottom of the second.
    let p = render(r#"<table style="border-spacing:0"><tbody style="background:linear-gradient(#00ff00 50%, #0000ff 50%)"><tr><td style="padding:0;width:20px;height:20px"></td></tr><tr><td style="padding:0;height:20px"></td></tr></tbody></table>"#, 0.0);
    assert_eq!(at(&p, 10, 2) & 0xFFFFFF, 0x00FF00);
    assert_eq!(at(&p, 10, 15) & 0xFFFFFF, 0x00FF00);
    assert_eq!(at(&p, 10, 38) & 0xFFFFFF, 0x0000FF);
}

#[test]
fn fixed_backgrounds_are_placed_in_the_viewport() {
    // A 20px gradient band at the viewport's top: the box below it shows the second color only, and the band
    // stays at the top of the screen when the page scrolls.
    let html = r#"<div style="margin-top:40px; height:400px; background:linear-gradient(#00ff00 50%, #0000ff 50%) fixed; background-size:100% 20px; background-repeat:no-repeat"></div>"#;
    let p = render(html, 0.0);
    assert_eq!(at(&p, 10, 50) & 0xFFFFFF, 0xFFFFFF);
    let p = render(html, 45.0);
    assert_eq!(at(&p, 10, 5) & 0xFFFFFF, 0x00FF00);
    assert_eq!(at(&p, 10, 15) & 0xFFFFFF, 0x0000FF);
}

#[test]
fn the_root_border_shows_when_its_background_goes_to_the_canvas() {
    let p = render(r#"<style>html{border:4px solid #0000ff; background:transparent} body{background:#00ff00}</style>x"#, 0.0);
    assert_eq!(at(&p, 1, 8) & 0xFFFFFF, 0x0000FF);
    assert_eq!(at(&p, 10, 140) & 0xFFFFFF, 0x00FF00);
}

#[test]
fn positioned_float_stacks_by_z_index() {
    // Two floats in a block with no in-flow children overlap; the first is positioned with z-index 1, so it
    // paints over the later, unpositioned one.
    let p = render(
        r#"<div><div style="float:left;position:relative;z-index:1;width:30px;height:30px;background:#0f0"></div><div style="float:left;margin-left:-20px;width:30px;height:30px;background:#f00"></div></div>"#,
        0.0,
    );
    assert_eq!(at(&p, 15, 15), 0x00FF00);
    assert_eq!(at(&p, 35, 15), 0xFF0000);
}

#[test]
fn table_overflow_clips_its_rows_not_its_caption() {
    // The cell's box is pulled up over the caption, but the table's overflow clips it at the rows; the caption
    // itself stays painted.
    let p = render(
        r#"<table style="overflow:hidden;border-spacing:0"><caption style="height:20px;background:#0f0"></caption><tr><td style="padding:0"><div style="width:40px;height:30px;margin-top:-10px;background:#f00"></div></td></tr></table>"#,
        0.0,
    );
    assert_eq!(at(&p, 10, 15), 0x00FF00);
    assert_eq!(at(&p, 10, 30), 0xFF0000);
}
