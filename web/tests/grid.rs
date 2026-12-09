//! Grid layout (CSS Grid 1) on small pages, with the fixed-width test font of `layout.rs`:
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

fn xs(d: &Document, l: &Layout, sels: &[&str]) -> Vec<(f32, f32)> {
    sels.iter().map(|s| (bb(d, l, s).x, bb(d, l, s).y)).collect()
}

const SIX: &str = "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=e>e</div><div id=f>f</div><div id=g>g</div>";

#[test]
fn fixed_and_flexible_columns() {
    let (d, l) = lay(&format!(r#"<div id=k style="display:grid; grid-template-columns:100px 1fr 2fr; width:400px">{SIX}</div>"#), 500.0);
    assert_eq!(bb(&d, &l, "#a"), r(0.0, 0.0, 100.0, 20.0));
    assert_eq!(bb(&d, &l, "#b"), r(100.0, 0.0, 100.0, 20.0));
    assert_eq!(bb(&d, &l, "#c"), r(200.0, 0.0, 200.0, 20.0));
    assert_eq!(xs(&d, &l, &["#e", "#f", "#g"]), vec![(0.0, 20.0), (100.0, 20.0), (200.0, 20.0)]);
    assert_eq!(bb(&d, &l, "#k").h, 40.0);
}

#[test]
fn repeat_and_gaps() {
    let (d, l) = lay(&format!(r#"<div style="display:grid; grid-template-columns:repeat(3, 1fr); gap:10px 10px; width:320px">{SIX}</div>"#), 500.0);
    assert_eq!(xs(&d, &l, &["#a", "#b", "#c", "#e"]), vec![(0.0, 0.0), (110.0, 0.0), (220.0, 0.0), (0.0, 30.0)]);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
    // auto-fill: as many 100px columns as fit in 350px.
    let (d, l) = lay(&format!(r#"<div style="display:grid; grid-template-columns:repeat(auto-fill, 100px); width:350px">{SIX}</div>"#), 500.0);
    assert_eq!(xs(&d, &l, &["#c", "#e"]), vec![(200.0, 0.0), (0.0, 20.0)]);
    // auto-fit: the empty repeated columns collapse, the two items share the width.
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:repeat(auto-fit, minmax(100px, 1fr)); width:400px"><div id=a>a</div><div id=b>b</div></div>"#, 500.0);
    assert_eq!((bb(&d, &l, "#a").w, bb(&d, &l, "#b").x, bb(&d, &l, "#b").w), (200.0, 200.0, 200.0));
}

#[test]
fn min_content_limits_a_flexible_column() {
    // 1fr = minmax(auto, 1fr): the long word keeps its column at 80px, the other takes what is left.
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:1fr 1fr; width:100px"><div id=a>abcdefghijklmnop</div><div id=b>b</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#a").w, 80.0);
    assert_eq!((bb(&d, &l, "#b").x, bb(&d, &l, "#b").w), (80.0, 20.0));
}

#[test]
fn template_areas() {
    let (d, l) = lay(r#"<div style="display:grid; grid-template-areas:'h h' 's m'; grid-template-columns:100px 1fr; width:300px">
        <div id=m style="grid-area:m">m</div><div id=s style="grid-area:s">s</div><div id=h style="grid-area:h">h</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#h"), r(0.0, 0.0, 300.0, 20.0));
    assert_eq!(bb(&d, &l, "#s"), r(0.0, 20.0, 100.0, 20.0));
    assert_eq!(bb(&d, &l, "#m"), r(100.0, 20.0, 200.0, 20.0));
    // The grid-template shorthand with areas and row sizes.
    let (d, l) = lay(r#"<div style="display:grid; grid-template:'a b' 30px 'c c' 50px / 60px 1fr; width:200px">
        <div id=c style="grid-area:c">c</div><div id=b style="grid-area:b">b</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#b"), r(60.0, 0.0, 140.0, 30.0));
    assert_eq!(bb(&d, &l, "#c"), r(0.0, 30.0, 200.0, 50.0));
}

#[test]
fn line_numbers_spans_and_names() {
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:[left] 50px 50px [mid] 50px 50px [right]; width:300px">
        <div id=a style="grid-column:2 / 4; grid-row:2">a</div><div id=b style="grid-column:span 2">b</div>
        <div id=c style="grid-column:1 / -1">c</div><div id=e style="grid-column:mid / right; grid-row:1">e</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#a"), r(50.0, 20.0, 100.0, 20.0));
    assert_eq!(bb(&d, &l, "#e"), r(100.0, 0.0, 100.0, 20.0));
    // b is auto-placed in the first free 2-column slot of row 1; c spans every explicit column, in row 3.
    assert_eq!(bb(&d, &l, "#b"), r(0.0, 0.0, 100.0, 20.0));
    assert_eq!(bb(&d, &l, "#c"), r(0.0, 40.0, 200.0, 20.0));
}

#[test]
fn rows_from_content_and_stretch() {
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:100px 100px"><div id=a>a<br>b</div><div id=b>c</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#a").h, 40.0);
    assert_eq!(bb(&d, &l, "#b").h, 40.0, "stretched to the row");
    // A fixed row and grid-auto-rows for the implicit ones.
    let (d, l) = lay(&format!(r#"<div style="display:grid; grid-template-columns:1fr 1fr 1fr; grid-template-rows:50px; grid-auto-rows:30px">{SIX}</div>"#), 300.0);
    assert_eq!(bb(&d, &l, "#a").h, 50.0);
    assert_eq!((bb(&d, &l, "#e").y, bb(&d, &l, "#e").h), (50.0, 30.0));
}

#[test]
fn alignment() {
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:50px 50px; width:300px; justify-content:center"><div id=a>a</div><div id=b>b</div></div>"#, 500.0);
    assert_eq!(xs(&d, &l, &["#a", "#b"]), vec![(100.0, 0.0), (150.0, 0.0)]);
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:100px; grid-template-rows:60px; justify-items:center"><div id=a style="align-self:end">ab</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#a"), r(45.0, 40.0, 10.0, 20.0));
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:100px; grid-template-rows:60px; place-items:center"><div id=a>ab</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#a"), r(45.0, 20.0, 10.0, 20.0));
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:100px"><div id=a style="margin-left:auto; width:20px">a</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#a").x, 80.0);
}

#[test]
fn auto_flow_column_and_dense() {
    let (d, l) = lay(r#"<div style="display:grid; grid-auto-flow:column; grid-template-rows:20px 20px; width:200px"><div id=a>a</div><div id=b>b</div><div id=c>c</div></div>"#, 500.0);
    assert_eq!(xs(&d, &l, &["#a", "#b", "#c"]), vec![(0.0, 0.0), (0.0, 20.0), (100.0, 0.0)]);
    // Sparse leaves the hole before the wide item; dense fills it with the next one.
    let page = |flow: &str| {
        let (d, l) = lay(&format!(r#"<div style="display:grid; grid-template-columns:repeat(3, 50px); grid-auto-flow:{flow}"><div id=a>a</div><div id=b style="grid-column:span 3">b</div><div id=c>c</div></div>"#), 500.0);
        xs(&d, &l, &["#a", "#b", "#c"])
    };
    assert_eq!(page("row"), vec![(0.0, 0.0), (0.0, 20.0), (0.0, 40.0)]);
    assert_eq!(page("row dense"), vec![(0.0, 0.0), (0.0, 20.0), (50.0, 0.0)]);
}

#[test]
fn inline_grid_shrinks_to_its_columns() {
    let (d, l) = lay(r#"<p><span id=k style="display:inline-grid; grid-template-columns:auto auto; column-gap:4px"><span>ab</span><span>cdef</span></span></p>"#, 500.0);
    assert_eq!(bb(&d, &l, "#k").w, 34.0);
}

#[test]
fn percentage_heights_and_gaps() {
    // A percentage height resolves against the grid area.
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:100px; grid-template-rows:80px"><div id=a style="height:50%">a</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#a").h, 40.0);
    // A percentage row gap in an auto height: 0 while sizing, then 10% of the height found (40px).
    let (d, l) = lay(r#"<div id=k style="display:grid; grid-template-rows:20px 20px; row-gap:10%"><div id=a>a</div><div id=b>b</div></div>"#, 500.0);
    assert_eq!(bb(&d, &l, "#k").h, 40.0);
    assert_eq!(bb(&d, &l, "#b").y, 24.0);
}

#[test]
fn absolute_children_use_their_grid_area() {
    let (d, l) = lay(r#"<div style="display:grid; position:relative; grid-template-columns:50px 60px 70px; grid-template-rows:30px 40px; column-gap:5px">
        <div id=x style="position:absolute; grid-column:2 / 4; grid-row:2; left:0; right:0; top:0; bottom:0"></div>
        <div id=y style="position:absolute; grid-column:2; width:10px; height:10px"></div></div>"#, 500.0);
    // Columns at 0, 55, 120; rows at 0, 30.
    assert_eq!(bb(&d, &l, "#x"), r(55.0, 30.0, 135.0, 40.0));
    assert_eq!((bb(&d, &l, "#y").x, bb(&d, &l, "#y").y), (55.0, 0.0), "auto insets: the area's start");
}

#[test]
fn grid_lanes_columns() {
    // Each item goes to the lane where it sits highest; with fit-tolerance 0 the first such lane.
    let (d, l) = lay(r#"<div style="display:grid-lanes; grid-template-columns:100px 100px 100px; fit-tolerance:0">
        <div id=a style="height:50px">a</div><div id=b style="height:20px">b</div><div id=c style="height:30px">c</div>
        <div id=e style="height:10px">e</div><div id=f style="height:10px; grid-column:span 2">f</div></div>"#, 500.0);
    assert_eq!(xs(&d, &l, &["#a", "#b", "#c"]), vec![(0.0, 0.0), (100.0, 0.0), (200.0, 0.0)]);
    assert_eq!((bb(&d, &l, "#e").x, bb(&d, &l, "#e").y), (100.0, 20.0));
    // f spans two lanes: lanes 2-3 are free from 30px, lanes 1-2 only from 50px.
    assert_eq!(bb(&d, &l, "#f"), r(100.0, 30.0, 200.0, 10.0));
    // grid-lanes-direction: row — the lanes are rows and the items flow sideways.
    let (d, l) = lay(r#"<div style="display:grid-lanes; grid-lanes-direction:row; grid-template-rows:20px 20px; fit-tolerance:0">
        <div id=a style="width:50px">a</div><div id=b style="width:20px">b</div><div id=c style="width:10px">c</div></div>"#, 500.0);
    assert_eq!(xs(&d, &l, &["#a", "#b", "#c"]), vec![(0.0, 0.0), (0.0, 20.0), (20.0, 20.0)]);
}

#[test]
fn grid_lanes_intrinsic_auto_repeat_and_direction() {
    // repeat(auto-fill, auto): the hypothetical lane is the widest item (100px), so three lanes fit in 300px.
    let (d, l) = lay(r#"<div style="display:grid-lanes; width:300px; grid-template-columns:repeat(auto-fill, auto); fit-tolerance:0">
        <div id=a style="width:100px; height:10px"></div><div id=b style="width:100px; height:10px"></div>
        <div id=c style="width:100px; height:10px"></div><div id=e style="width:100px; height:10px"></div></div>"#, 500.0);
    assert_eq!(xs(&d, &l, &["#a", "#b", "#c", "#e"]), vec![(0.0, 0.0), (100.0, 0.0), (200.0, 0.0), (0.0, 10.0)]);
    // auto-fit: the empty lane between the fixed one and the placed items collapses.
    let (d, l) = lay(r#"<div style="display:grid-lanes; width:300px; grid-template-columns:100px repeat(auto-fit, auto)">
        <div id=a style="width:100px; height:10px; grid-column:3"></div></div>"#, 500.0);
    assert_eq!(xs(&d, &l, &["#a"]), vec![(100.0, 0.0)]);
    // grid-lanes-direction: normal with only grid-template-rows: row lanes.
    let (d, l) = lay(r#"<div style="display:grid-lanes; grid-template-rows:20px 20px; fit-tolerance:0">
        <div id=a style="width:50px">a</div><div id=b style="width:20px">b</div></div>"#, 500.0);
    assert_eq!(xs(&d, &l, &["#a", "#b"]), vec![(0.0, 0.0), (0.0, 20.0)]);
}

#[test]
fn absolute_children_align_in_their_area() {
    // Auto insets: the grid area (the grid is the containing block) with align-self / justify-self; when it is not,
    // the grid's content box. `safe` keeps an overflowing box at the start.
    let (d, l) = lay(r#"<div style="display:grid; position:relative; width:40px; height:40px; grid:10px 20px 10px / 10px 20px 10px">
        <div id=a style="position:absolute; grid-area:2/2/3/3; width:4px; height:4px; align-self:end; justify-self:center"></div>
        <div id=b style="position:absolute; grid-area:2/2/3/3; width:4px; height:30px; align-self:safe end"></div></div>
        <div style="display:flex; width:40px; height:40px; justify-content:center; align-items:end">
        <div id=c style="position:absolute; width:4px; height:4px"></div></div>"#, 500.0);
    assert_eq!((bb(&d, &l, "#a").x, bb(&d, &l, "#a").y), (18.0, 26.0));
    assert_eq!(bb(&d, &l, "#b").y, 10.0);
    assert_eq!((bb(&d, &l, "#c").x, bb(&d, &l, "#c").y), (18.0, 76.0));
}

#[test]
fn right_to_left_grid_and_flex_and_logical_margins() {
    // direction: rtl — the first column / item starts at the right edge.
    let (d, l) = lay(r#"<div dir=rtl style="display:grid; width:100px; grid-template-columns:30px 30px">
        <div id=a style="height:5px"></div><div id=b style="height:5px"></div></div>
        <div dir=rtl style="display:flex; width:100px"><div id=c style="width:10px; height:5px"></div>
        <div id=e style="width:10px; height:5px; margin-inline-start:5px"></div></div>"#, 500.0);
    assert_eq!((bb(&d, &l, "#a").x, bb(&d, &l, "#b").x), (70.0, 40.0));
    // margin-inline-start is the right margin in a right-to-left element.
    assert_eq!((bb(&d, &l, "#c").x, bb(&d, &l, "#e").x), (90.0, 75.0));
}
