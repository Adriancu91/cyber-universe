//! Layout on small pages with a fixed-width test font: every character is 0.5 em wide, ascent 0.8 em,
//! descent 0.2 em. With `font: 10px/20px` a character is 5 px, a line 20 px, the baseline 13 px below its top.

use cyber_web::css::media::Device;
use cyber_web::css::selectors::{parse_list_str, select_all};
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::dom::{Document, NodeId};
use cyber_web::html::{Options, parse};
use cyber_web::layout::{Layout, MonoFonts, NoResources, Piece, Rect, layout};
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

/// The border box of the element's first box.
fn bb(d: &Document, l: &Layout, sel: &str) -> Rect {
    let b = l.of_node[node(d, sel)][0];
    l.boxes[b].frame.border_box()
}

/// The lines of the element's first box: (x, y, text) of every text piece.
fn texts(d: &Document, l: &Layout, sel: &str) -> Vec<(f32, f32, String)> {
    let b = l.of_node[node(d, sel)][0];
    l.boxes[b].lines.iter().flat_map(|ln| ln.pieces.iter()).filter_map(|p| if let Piece::Text { x, y, text, .. } = p { Some((*x, *y, text.clone())) } else { None }).collect()
}

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn block_widths_and_auto_margins() {
    let (d, l) = lay(r#"<div id=a style="width:100px; margin:0 auto; padding:5px; border:1px solid">x</div>
        <div id=b style="margin: 0 10px 0 20px; padding: 0 5%">y</div>
        <div id=c style="width: 50%; box-sizing: border-box; padding: 0 10px; margin-left: auto">z</div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#a"), r(94.0, 0.0, 112.0, 32.0));
    let b = l.boxes[l.of_node[node(&d, "#b")][0]].frame;
    assert_eq!((b.content.x, b.content.w), (35.0, 240.0));
    assert_eq!(bb(&d, &l, "#c"), r(150.0, 52.0, 150.0, 20.0));
}

#[test]
fn margins_collapse() {
    let (d, l) = lay(r#"<div id=o style="margin:10px 0"><p id=p style="margin:20px 0">a</p></div>
        <div id=e style="margin: 30px 0"></div><div id=n style="margin-top:5px">b</div>
        <div id=q style="padding-top:1px; margin-top: 7px"><p style="margin-top:8px" id=r>c</p></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#o"), r(0.0, 20.0, 300.0, 20.0), "the child's margin goes through the parent's top");
    assert_eq!(bb(&d, &l, "#p").y, 20.0);
    // After #o: margins 20 (p) / 10 (div) / 30 + 30 (empty div) / 5 → the largest, 30.
    assert_eq!(bb(&d, &l, "#n").y, 40.0 + 30.0);
    assert_eq!(bb(&d, &l, "#e").h, 0.0);
    // Padding stops the collapse: the child's margin stays inside.
    let q = bb(&d, &l, "#q");
    assert_eq!(q.y, 90.0 + 7.0);
    assert_eq!(bb(&d, &l, "#r").y, q.y + 1.0 + 8.0);
}

#[test]
fn lines_wrap_and_align() {
    let (d, l) = lay(r#"<p id=a style="width:50px">aaa bbb ccc</p>
        <p id=b style="width:50px; text-align:right">aa bb</p>
        <p id=c style="width:50px; text-align:center">aa</p>
        <p id=j style="width:50px; text-align:justify">a b c d e f g</p>
        <p id=i style="width:100px; text-indent: 10px">xx</p>"#, 300.0);
    assert_eq!(texts(&d, &l, "#a"), vec![(0.0, 13.0, "aaa bbb".into()), (0.0, 33.0, "ccc".into())]);
    assert_eq!(bb(&d, &l, "#a").h, 40.0);
    assert_eq!(texts(&d, &l, "#b")[0].0, 25.0);
    assert_eq!(texts(&d, &l, "#c")[0].0, 20.0);
    // Justify: "a b c d e" (45 px) fills 50 px on the first line: 4 gaps of 1.25 px more, each word drawn where they
    // put it; the last line stays left.
    let j = texts(&d, &l, "#j");
    let first: String = j.iter().take_while(|t| t.1 == j[0].1).map(|t| t.2.as_str()).collect();
    assert_eq!(first, "a b c d e");
    assert_eq!(j.last().unwrap().0, 0.0);
    let jb = l.boxes[l.of_node[node(&d, "#j")][0]].lines[0].pieces.clone();
    if let Some(Piece::Text { x, w, .. }) = jb.last() {
        assert!((*x + *w - 50.0).abs() < 0.01, "{} {}", x, w);
    }
    assert_eq!(texts(&d, &l, "#i")[0].0, 10.0);
}

#[test]
fn white_space() {
    let (d, l) = lay("<p id=a>  a   b \n c  </p><pre id=b style='font: 10px/20px x'>x  y\nz</pre><p id=c>a<br><br>b</p><p id=d style='width:20px;white-space:nowrap'>aa bb cc</p>", 300.0);
    assert_eq!(texts(&d, &l, "#a"), vec![(0.0, 13.0, "a b c".into())]);
    let pre = texts(&d, &l, "#b");
    assert_eq!(pre[0].2, "x  y");
    assert_eq!(pre[1].2, "z");
    assert_eq!(pre[1].1 - pre[0].1, 20.0);
    assert_eq!(bb(&d, &l, "#c").h, 60.0, "a, an empty line, b");
    assert_eq!(texts(&d, &l, "#d").len(), 1);
}

#[test]
fn inline_boxes_and_line_height() {
    let (d, l) = lay(r#"<p id=a>x <span id=s style="font-size:20px; line-height: 40px">BIG</span> y</p>
        <p id=b>a <b id=bb style="padding: 0 3px; border-left: 2px solid">bold</b> c</p>"#, 300.0);
    // The span's leading box: ascent 16 + (40 - 20) / 2 = 26 above its baseline, 4 + 10 = 14 below.
    let a = bb(&d, &l, "#a");
    assert_eq!(a.h, 26.0 + 14.0);
    let t = texts(&d, &l, "#a");
    assert_eq!(t[0].1, 26.0, "the baseline is 26 px below the line top");
    let b = texts(&d, &l, "#b");
    assert_eq!(b[1].0, 10.0 + 5.0, "a + space, then 2 px border + 3 px padding");
    assert_eq!(b[1].2, "bold");
    assert_eq!(b[2].0, 15.0 + 20.0 + 3.0);
}

#[test]
fn floats_and_clear() {
    let (d, l) = lay(r#"<div id=w style="width:100px"><div id=f style="float:left; width:30px; height:30px"></div>
        <p id=t>aa bb cc dd eee</p><p id=c style="clear:both">z</p>
        <div id=g style="float:right; width:20px; height:10px"></div><div id=h style="float:right; width:20px; height:10px"></div></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#f"), r(0.0, 0.0, 30.0, 30.0));
    let t = texts(&d, &l, "#t");
    assert_eq!(t[0], (30.0, 13.0, "aa bb cc dd".into()));
    assert_eq!(t[1], (30.0, 33.0, "eee".into()), "still beside the float (it ends at 30)");
    assert_eq!(bb(&d, &l, "#t").x, 0.0, "the block itself ignores the float");
    assert_eq!(bb(&d, &l, "#c").y, 40.0);
    assert_eq!(bb(&d, &l, "#g").x, 80.0);
    assert_eq!(bb(&d, &l, "#h").x, 60.0);
}

#[test]
fn float_shrinks_to_fit_and_bfc_avoids_floats() {
    let (d, l) = lay(r#"<div style="width:200px"><div id=f style="float:left">abc def</div>
        <div id=o style="overflow:hidden">x</div></div><div id=ib style="display:inline-block">hello</div> z"#, 300.0);
    assert_eq!(bb(&d, &l, "#f").w, 35.0);
    let o = bb(&d, &l, "#o");
    assert_eq!((o.x, o.w), (35.0, 165.0));
    assert_eq!(bb(&d, &l, "#ib").w, 25.0);
    // Spaces at the end of a line do not count in the max-content width; a word fits with the negative end margin
    // of the inline that closes after it.
    let (d, l) = lay(r#"<div id=f style="float:left">abc <span>def </span> </div>
        <div id=g style="float:left; width:34px">abc <span style="margin-right:-1px">def</span></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#f").w, 35.0);
    assert_eq!(bb(&d, &l, "#g").h, bb(&d, &l, "#f").h);
}

#[test]
fn tables() {
    let (d, l) = lay(r#"<table id=t style="border-spacing:2px"><tr><td id=a>aa</td><td id=b>bbbb</td></tr>
        <tr><td colspan=2 id=c>c</td></tr></table>
        <table id=u style="width:200px; border-spacing:0"><tr><td id=x>x</td><td id=y>yyy</td></tr></table>"#, 300.0);
    // Cells have 1 px padding (UA sheet): aa = 10 + 2, bbbb = 20 + 2.
    assert_eq!(bb(&d, &l, "#a"), r(2.0, 2.0, 12.0, 22.0));
    assert_eq!(bb(&d, &l, "#b"), r(16.0, 2.0, 22.0, 22.0));
    assert_eq!(bb(&d, &l, "#c"), r(2.0, 26.0, 36.0, 22.0));
    assert_eq!(bb(&d, &l, "#t"), r(0.0, 0.0, 40.0, 50.0));
    // A wider table spreads the room in proportion to the max-content widths (7 and 17).
    let x = bb(&d, &l, "#x");
    let y = bb(&d, &l, "#y");
    assert!((x.w - 200.0 * 7.0 / 24.0).abs() < 0.01, "{}", x.w);
    assert!((y.w - 200.0 * 17.0 / 24.0).abs() < 0.01);
}

#[test]
fn positioning() {
    let (d, l) = lay(r#"<div id=p style="position:relative; margin-left: 50px; width:100px; height:100px; padding:5px">
        <div id=a style="position:absolute; right:0; top:10px; width:20px; height:20px"></div>
        <div id=r style="position:relative; left:7px; top:3px">rel</div>
        <span id=s style="position:absolute">static</span></div>
        <div id=f style="position:fixed; bottom:0; left:0; width:10px; height:10px"></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#a"), r(50.0 + 110.0 - 20.0, 10.0, 20.0, 20.0));
    assert_eq!(bb(&d, &l, "#r"), r(55.0 + 7.0, 5.0 + 3.0, 100.0, 20.0));
    assert_eq!(texts(&d, &l, "#r")[0].0, 62.0);
    assert_eq!(bb(&d, &l, "#f"), r(0.0, 590.0, 10.0, 10.0));
    assert_eq!(bb(&d, &l, "#s").x, 55.0);
}

#[test]
fn list_markers() {
    let (d, l) = lay(r#"<ol id=o style="padding-left: 40px; margin:0"><li id=a>one</li><li id=b value=7>two</li><li>x</li></ol>
        <ul style="list-style: square inside; margin:0; padding:0"><li id=c>in</li></ul>"#, 300.0);
    let a = l.boxes[l.of_node[node(&d, "#a")][0]].clone();
    let (text, _) = a.marker.clone().unwrap();
    assert_eq!(text, "1. ");
    assert_eq!(a.marker_at, Some((40.0 - 15.0, 13.0)));
    let b = l.boxes[l.of_node[node(&d, "#b")][0]].marker.clone().unwrap();
    assert_eq!(b.0, "7. ");
    let lis = select_all(&d, Document::ROOT, &parse_list_str("li").unwrap());
    assert_eq!(l.boxes[l.of_node[lis[2]][0]].marker.clone().unwrap().0, "8. ");
    // Inside markers are not placed outside.
    assert!(l.boxes[l.of_node[node(&d, "#c")][0]].marker_at.is_none());
}

#[test]
fn anonymous_blocks_and_split_inlines() {
    let (d, l) = lay(r#"<div id=a>text<p id=p>block</p>more</div><div id=b><span id=s>in<div id=q>out</div>after</span></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#a").h, 60.0);
    assert_eq!(bb(&d, &l, "#p").y, 20.0);
    assert_eq!(bb(&d, &l, "#q").y, 80.0);
    assert_eq!(bb(&d, &l, "#b").h, 60.0);
}

#[test]
fn images_keep_their_ratio() {
    let (d, l) = lay(r#"<p><img id=i src=x width=40 height=20 style="width:80px"><img id=j src=y style="width:10px;height:10px;vertical-align:middle"></p>"#, 300.0);
    // Only the width is given by CSS: the height attribute (a hint) still applies.
    let i = bb(&d, &l, "#i");
    assert_eq!((i.w, i.h), (80.0, 20.0));
    let j = bb(&d, &l, "#j");
    assert_eq!((j.w, j.h), (10.0, 10.0));
}

#[test]
#[ignore]
fn debug_dump() {
    let (d, l) = lay(r#"<div id=w style="width:100px"><div id=f style="float:left; width:30px; height:30px"></div><p id=t>aa</p></div>"#, 300.0);
    for (i, b) in l.boxes.iter().enumerate() {
        eprintln!("{} {:?} node={:?} root={} frame={:?} kids={:?} inl={:?}", i, b.kind, b.node.map(|n| d.element(n).map(|e| e.name.clone())), b.root, b.frame, b.children, b.inlines);
    }
}

#[test]
fn atomic_inlines_wrap() {
    let (d, l) = lay(r#"<div id=w style="width:50px"><span style="display:inline-block;width:20px;height:10px"></span><span style="display:inline-block;width:20px;height:10px"></span><span id=t style="display:inline-block;width:20px;height:10px"></span></div>"#, 300.0);
    let t = bb(&d, &l, "#t");
    assert_eq!(t.x, 0.0, "the third one goes on the next line");
    assert!(t.y > 0.0);
}

#[test]
fn aspect_ratio() {
    let (d, l) = lay(
        r#"<style>body{margin:0} div{background:red}</style>
        <div id=a style="width:200px;aspect-ratio:2/1"></div>
        <div id=b style="width:100px;aspect-ratio:1;padding:10px;box-sizing:border-box"></div>
        <div id=c style="float:left;height:50px;aspect-ratio:3"></div>
        <div style="position:relative;width:400px;height:300px"><div id=e style="position:absolute;top:0;bottom:100px;aspect-ratio:1/2"></div></div>
        <div style="display:flex"><div id=f style="height:40px;aspect-ratio:2"></div></div>
        <div style="display:flex;width:300px"><div id=g style="flex:1;aspect-ratio:3/1"></div></div>
        <div id=h style="width:100px;aspect-ratio:auto"></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a"), r(0.0, 0.0, 200.0, 100.0));
    assert_eq!(bb(&d, &l, "#b").h, 100.0);
    assert_eq!(bb(&d, &l, "#c"), r(0.0, 200.0, 150.0, 50.0));
    assert_eq!(bb(&d, &l, "#e").w, 100.0);
    assert_eq!(bb(&d, &l, "#e").h, 200.0);
    assert_eq!(bb(&d, &l, "#f").w, 80.0);
    assert_eq!(bb(&d, &l, "#g").h, 100.0);
    assert_eq!(bb(&d, &l, "#h").h, 0.0);
}

#[test]
fn aspect_ratio_grows_with_content() {
    let (d, l) = lay(
        r#"<style>body{margin:0}</style>
        <div id=a style="width:100px;aspect-ratio:2"><div style="height:80px"></div></div>
        <div id=b style="width:100px;aspect-ratio:2;overflow:hidden"><div style="height:80px"></div></div>
        <div id=c style="width:100px;aspect-ratio:2;display:flex"><div style="height:80px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 80.0);
    assert_eq!(bb(&d, &l, "#b").h, 50.0);
    assert_eq!(bb(&d, &l, "#c").h, 80.0);
}

#[test]
fn root_margins_do_not_collapse_with_children() {
    // The root element starts a block formatting context: the paragraph's margin stays inside it (CSS 2.1 §8.3.1).
    let (d, l) = lay(r#"<style>html{margin:0} body{margin:8px} p{margin:16px 0}</style><p id=p>x</p>"#, 800.0);
    assert_eq!(bb(&d, &l, "html").y, 0.0);
    assert_eq!(bb(&d, &l, "#p").y, 16.0);
}

#[test]
fn first_letter() {
    // The first letter with the punctuation around it gets its own box (here bigger); a float makes a drop cap.
    let (d, l) = lay(
        r#"<style>body{margin:0;font:16px sans-serif} #a::first-letter{font-size:40px} #b::first-letter{float:left;font-size:48px}
        #c::first-letter{font-size:40px}</style>
        <p id=a>"(T)" urma</p><div id=b>Drop cap</div><div id=c><p>  <span>Xy</span></p></div>"#,
        800.0,
    );
    let a = texts(&d, &l, "#a");
    assert_eq!(a[0].2, "\"(T)\"");
    assert!(a[0].1 > 0.0);
    // The float takes the D out of the line: the rest starts to its right.
    let b = texts(&d, &l, "#b");
    assert!(b[0].2.starts_with("rop") && b[0].0 > 20.0);
    // In a block inside: the first letter of the first line, past the white space and into the span.
    assert_eq!(texts(&d, &l, "#c p")[0].2, "X");
}

#[test]
fn line_clamp() {
    // Three lines kept (the box ends after the third), the third ends with "…", the next paragraph is not shown.
    let (d, l) = lay(
        r#"<style>body{margin:0;font:16px/20px sans-serif} #a{line-clamp:3} #w{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2}
        #n{-webkit-line-clamp:1}</style>
        <div id=a><p style="margin:0">unu<br>doi<br>trei<br>patru</p><p id=hid style="margin:0">cinci</p></div>
        <div id=w>a<br>b<br>c</div><div id=n>x<br>y</div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 60.0);
    assert_eq!(texts(&d, &l, "#a p").last().unwrap().2, "\u{2026}");
    assert!(l.boxes[l.of_node[node(&d, "#hid")][0]].clamped);
    assert_eq!(bb(&d, &l, "#w").h, 40.0);
    // -webkit-line-clamp alone (no legacy box) does nothing.
    assert_eq!(bb(&d, &l, "#n").h, 40.0);
}

#[test]
fn css_counters() {
    // Numbered headings and nested sections, the way documentation sites number them.
    let (d, l) = lay(
        r#"<style>body{margin:0;font:16px sans-serif;counter-reset:cap} h2{counter-increment:cap;counter-reset:sec}
        h2::before{content:counter(cap) ". "} h3::before{counter-increment:sec;content:counter(cap) "." counter(sec, lower-roman) " "}
        ol{counter-reset:item;list-style:none} li::before{counter-increment:item;content:counters(item, ".") " "}</style>
        <h2 id=a>A</h2><h3 id=b>x</h3><h3 id=c>y</h3><h2 id=e>B</h2><h3 id=f>z</h3>
        <ol><li id=g>p<ol><li id=h>q</li><li id=i>r</li></ol></li></ol>"#,
        800.0,
    );
    let first = |sel: &str| String::from(texts(&d, &l, sel)[0].2.trim());
    assert_eq!(first("#a"), "1.");
    assert_eq!(first("#c"), "1.ii");
    assert_eq!(first("#e"), "2.");
    assert_eq!(first("#f"), "2.i");
    assert_eq!(first("#i"), "1.2");
}

#[test]
fn byte_order_mark_is_not_text() {
    // Not text, and the doctype after it still counts (no quirks mode).
    let d = parse("\u{FEFF}<!DOCTYPE html><p>x</p>", Options::default());
    assert!(!d.text_content(cyber_web::dom::Document::ROOT).contains('\u{FEFF}'));
    assert_eq!(d.quirks, cyber_web::dom::Quirks::No);
}

#[test]
fn generated_flex_container_keeps_its_text() {
    // ::after with display: flex: its text becomes an anonymous flex item.
    let (d, l) = lay(r#"<style>#g::after { content: "abc"; display: flex; width: 100px }</style><div id=g></div>"#, 300.0);
    assert!(bb(&d, &l, "#g").h > 0.0);
}

#[test]
fn pre_wrap_trailing_spaces_hang_only_when_they_overflow() {
    // They fit: they count for text-align. They overflow: they hang and the text aligns without them.
    let (d, l) = lay(r#"<div style="white-space:pre-wrap; width:50px; text-align:right"><span id=a style="display:inline-block">A</span>  </div>
        <div style="white-space:pre-wrap; width:10px; text-align:right"><span id=b style="display:inline-block">A</span>    </div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#a").x, 35.0);
    assert_eq!(bb(&d, &l, "#b").x, 5.0);
}

#[test]
fn lh_unit_and_line_clamp_auto() {
    // max-height: 2lh with 20px lines: line-clamp: auto keeps the two lines that fit.
    let (d, l) = lay(r#"<div id=c style="line-clamp:auto; max-height:2lh; line-height:20px; white-space:pre">a
b
c
d</div><div id=h style="line-height:15px; height:2lh"></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#c").h, 40.0);
    assert_eq!(bb(&d, &l, "#h").h, 30.0);
}

#[test]
fn width_min_max_and_fit_content_keywords() {
    // "aaa bbb" in 10px Ahem-like glyphs: min-content is one word, max-content both; fit-content(L) clamps.
    let (d, l) = lay(r#"<div style="font-size:10px"><div id=mn style="width:min-content">aaaa bb</div><div id=mx style="width:max-content">aaaa bb</div><div id=f style="width:fit-content(30px)">aaaa bb</div><div id=m style="max-width:min-content">aaaa bb</div></div>"#, 300.0);
    let (mn, mx) = (bb(&d, &l, "#mn").w, bb(&d, &l, "#mx").w);
    assert!(mn > 0.0 && mn < mx, "{mn} {mx}");
    assert!(mx < 300.0);
    assert_eq!(bb(&d, &l, "#f").w, mn.max(30.0).min(mx));
    assert_eq!(bb(&d, &l, "#m").w, mn);
}

#[test]
fn aspect_ratio_in_grid_items_and_intrinsic_widths() {
    // A grid item's ratio gives its height (normal alignment acts as start); a fixed height plus ratio gives a
    // min-content contribution; a max-height transfers to the width.
    let (d, l) = lay(r#"<div style="display:grid"><div id=g style="width:100px; aspect-ratio:1/1"></div></div><div id=m style="width:min-content"><div style="height:60px; aspect-ratio:2/1"></div></div><div id=t style="max-height:50px; aspect-ratio:1/1; width:max-content"><div style="width:200px"></div></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#g").h, 100.0);
    assert_eq!(bb(&d, &l, "#m").w, 120.0);
    assert_eq!(bb(&d, &l, "#t").w, 50.0);
}

#[test]
fn aspect_ratio_flex_items_from_stretched_or_fitted_cross_size() {
    // A stretched item in a single-line row with a definite height takes its width from the ratio; in a column the
    // resolved width gives the height.
    let (d, l) = lay(r#"<div style="display:flex; height:100px"><div id=r style="aspect-ratio:1/1; min-width:0"></div></div><div style="display:flex; flex-direction:column; align-items:start"><div id=c style="aspect-ratio:2/1; flex:0 0 auto; min-height:0; min-width:100px"></div></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#r").w, 100.0);
    assert_eq!(bb(&d, &l, "#c").h, 50.0);
}

#[test]
fn table_cells_align_on_the_row_baseline_and_inline_tables_on_the_line() {
    // Two baseline cells: the second has 10px more padding on top, so the first's text moves down to match; an empty
    // tall cell does not take part. An inline table sits on its first row's baseline.
    let (d, l) = lay(r#"<table style="border-spacing:0"><tr style="vertical-align:baseline"><td id=a style="padding:0">x</td><td id=b style="padding:10px 0 0">y</td><td style="padding:0; height:80px"></td></tr></table><div id=p>a<span style="display:inline-table"><span id=c style="display:table-cell">b</span></span></div>"#, 300.0);
    let (ya, yb) = (texts(&d, &l, "#a")[0].1, texts(&d, &l, "#b")[0].1);
    assert_eq!(ya, yb);
    assert_eq!(texts(&d, &l, "#p")[0].1, texts(&d, &l, "#c")[0].1);
}

#[test]
fn fixed_table_layout_uses_col_and_first_row_widths() {
    // 400px, no spacing: a 100px <col>, a 50px first-row cell; the third column gets what is left. A later row's
    // wide content does not change the columns.
    let (d, l) = lay(r#"<table style="table-layout:fixed; width:400px; border-spacing:0"><col style="width:100px"><tr><td id=a style="padding:0">a</td><td id=b style="padding:0; width:50px">b</td><td id=c style="padding:0">c</td></tr><tr><td style="padding:0">xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx</td></tr></table>"#, 600.0);
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 50.0);
    assert_eq!(bb(&d, &l, "#c").w, 250.0);
}

#[test]
fn captions_sit_outside_the_table_border_and_stray_parts_get_a_table() {
    // A bottom caption starts below the table's 5px border; a row group inside a row goes in an anonymous table.
    let (d, l) = lay(r#"<table id=t style="border:5px solid; border-spacing:0; caption-side:bottom"><caption id=c>c</caption><tr><td style="padding:0">x</td></tr></table><div style="display:table"><div style="display:table-row"><div id=g style="display:table-row-group; height:30px; border:5px solid"></div></div></div>"#, 300.0);
    let (t, c) = (bb(&d, &l, "#t"), bb(&d, &l, "#c"));
    assert_eq!(c.y, t.y + 5.0 + 20.0 + 5.0);
    assert_eq!(c.x, t.x);
    // (An empty row group draws nothing: it has no box, not a bordered block.)
    assert!(l.of_node[node(&d, "#g")].is_empty());
}

#[test]
fn line_clamp_ellipsis_fits_and_clamped_descendants_keep_their_bottom_edge() {
    // Width 60px (12 characters): "aaaa bbbb cc" fills line 1; the ellipsis would overflow, so "cc" goes.
    let (d, l) = lay(r#"<div id=c style="line-clamp:1; width:60px">aaaa bbbb cc dddd</div><div id=o style="line-clamp:auto; max-height:80px"><div id=i style="padding:10px 0; white-space:pre">1
2
3
4</div></div>"#, 300.0);
    let t = texts(&d, &l, "#c");
    assert_eq!(t.first().map(|x| x.2.as_str()), Some("aaaa bbbb"));
    assert_eq!(t.last().map(|x| x.2.as_str()), Some("\u{2026}"));
    // 10 + 3 lines of 20 + 10 = 80: three lines, and the inner box keeps its bottom padding.
    assert_eq!(bb(&d, &l, "#i").h, 80.0);
    assert_eq!(bb(&d, &l, "#o").h, 80.0);
}

#[test]
fn absolute_auto_margins_center_and_rtl_static_position() {
    // top + bottom + height with auto margins: centred; left + right + width likewise. In right-to-left text a
    // block-level absolute box with auto insets starts at the right edge.
    let (d, l) = lay(r#"<div style="position:relative; width:200px; height:200px"><div id=c style="position:absolute; top:10px; bottom:10px; height:80px; left:0; right:0; width:100px; margin:auto"></div></div><div style="direction:rtl; position:relative; width:200px; height:50px"><div id=r style="position:absolute; width:30px; height:10px"></div></div>"#, 300.0);
    let c = bb(&d, &l, "#c");
    assert_eq!((c.x, c.y), (50.0, 60.0));
    assert_eq!(bb(&d, &l, "#r").x, 170.0);
}

#[test]
fn collapsed_table_borders_are_shared_and_resolved() {
    // Two cells, 4px and 10px borders: the shared edge is the wider one (10px), each cell keeps half of each of its
    // edges; the table keeps half of the outer edges.
    let (d, l) = lay(r#"<table id=t style="border-collapse:collapse"><tr><td id=a style="padding:0; border:4px solid; width:20px; height:20px"></td><td id=b style="padding:0; border:10px solid; width:20px; height:20px"></td></tr></table>"#, 300.0);
    let (a, b) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"));
    // a: left 2 (half of 4) + 20 + right 5 (half of the shared 10).
    assert_eq!(a.w, 27.0);
    assert_eq!(b.x, a.x + a.w);
    let cell = l.of_node[node(&d, "#a")][0];
    let c = l.boxes[cell].collapsed.clone().unwrap();
    assert_eq!((c[1].width, c[3].width), (10.0, 4.0));
    // The top edge of the row: the widest cell border on it, 10px, half of it in the table.
    let t = l.of_node[node(&d, "#t")][0];
    assert_eq!(l.boxes[t].frame.border.top, 5.0);
}

#[test]
fn table_height_grows_its_rows() {
    // 100px table, two rows of 20px content: each row grows by the same share (to 50px), up to max-height.
    let (d, l) = lay(r#"<table style="height:100px; border-spacing:0"><tr><td id=a style="padding:0">a</td></tr><tr><td id=b style="padding:0">b</td></tr></table><table style="height:300px; max-height:60px; border-spacing:0"><tr><td id=c style="padding:0">c</td></tr></table>"#, 300.0);
    assert_eq!(bb(&d, &l, "#a").h, 50.0);
    assert_eq!(bb(&d, &l, "#b").y, bb(&d, &l, "#a").y + 50.0);
    assert_eq!(bb(&d, &l, "#c").h, 60.0);
}

#[test]
fn run_in_joins_the_following_block() {
    // A run-in before a block: its text starts the block's first line, inside the block's border. Before inline
    // content, or when it holds a block, it is a block of its own.
    let (d, l) = lay(r#"<div id=h style="display:run-in">Head</div> <div id=t style="border:2px solid">Body</div><div id=h2 style="display:run-in">Two</div><span>x</span><div id=h3 style="display:run-in">Three<div>in</div></div><div>end</div>"#, 400.0);
    let t = bb(&d, &l, "#t");
    let head = texts(&d, &l, "#t");
    assert!(head.iter().any(|(_, _, s)| s.contains("Head")), "{head:?}");
    let h = texts(&d, &l, "#t").into_iter().find(|(_, _, s)| s.contains("Head")).unwrap();
    assert!(h.0 >= t.x + 2.0 && h.1 >= t.y + 2.0);
    assert_eq!(bb(&d, &l, "#h2").x, 0.0);
    assert_eq!(bb(&d, &l, "#h2").w, 400.0);
    assert_eq!(bb(&d, &l, "#h3").w, 400.0);
}

#[test]
fn pre_wrap_spaces_hang_at_soft_wraps_and_break_all_fills_lines() {
    // Right-aligned pre-wrap text: the space where the line wraps hangs, so the word ends at the right edge.
    let (d, l) = lay(r#"<div id=a style="white-space:pre-wrap; text-align:right; width:60px; font-size:10px">aaaa bbbb</div><div id=b style="word-break:break-all; width:60px; font-size:10px">a bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb</div>"#, 300.0);
    let a = texts(&d, &l, "#a");
    let first = a.iter().find(|(_, _, s)| s.contains("aaaa")).unwrap();
    let w = l.boxes[l.of_node[node(&d, "#a")][0]].lines[0].pieces.iter().filter_map(|p| if let Piece::Text { x, w, text, .. } = p { (!text.trim().is_empty()).then_some(x + w) } else { None }).fold(0.0f32, f32::max);
    assert!((w - 60.0).abs() < 0.5, "{a:?} {first:?} {w}");
    // break-all: the long word starts on the first line, after "a ".
    let b = texts(&d, &l, "#b");
    assert!(b[0].2.starts_with("a b"), "{b:?}");
}

#[test]
fn break_spaces_and_line_break_anywhere() {
    // Ten letters of 5px in 20px boxes. break-spaces + break-all: "X XX X" breaks inside "XX" so that the space
    // after it stays with the last letter. line-break: anywhere also breaks before a space that does not fit. A word
    // split twice keeps all of its letters.
    let lines = |html: &str| {
        let (d, l) = lay(html, 300.0);
        let b = l.of_node[node(&d, "#a")][0];
        l.boxes[b].lines.iter().map(|ln| ln.pieces.iter().filter_map(|p| if let Piece::Text { text, .. } = p { Some(text.clone()) } else { None }).collect::<String>()).collect::<Vec<_>>()
    };
    let st = "width:20px; font-size:10px; font-family:monospace";
    assert_eq!(lines(&format!(r#"<div id=a style="white-space:break-spaces; word-break:break-all; {st}">X XX X</div>"#)), ["X X", "X X"]);
    assert_eq!(lines(&format!(r#"<div id=a style="white-space:break-spaces; line-break:anywhere; {st}">X XX X</div>"#)), ["X XX", " X"]);
    assert_eq!(lines(&format!(r#"<div id=a style="word-break:break-all; {st}">XXXXXXXXXX</div>"#)), ["XXXX", "XXXX", "XX"]);
}

#[test]
fn an_empty_list_item_has_the_line_of_its_marker() {
    // An empty item with an outside marker is one line tall, and an inline-block holding it takes its baseline.
    let (d, l) = lay(r#"<div id=d style="display:inline-block; font-size:10px; line-height:20px"><span id=li style="display:list-item"></span></div>"#, 300.0);
    assert_eq!(bb(&d, &l, "#li").h, 20.0);
    assert_eq!(bb(&d, &l, "#d").h, 20.0);
}

#[test]
fn block_width_from_height_and_aspect_ratio() {
    // An auto width with a fixed height takes the ratio; `auto <ratio>` is of the content box even in border-box
    // sizing; a percentage max-height caps the width through the ratio.
    let (d, l) = lay(r#"<div id=a style="height:100px; aspect-ratio:1/1"></div><div id=b style="height:50px; aspect-ratio:auto 4/1; box-sizing:border-box; padding-top:25px"></div><div style="height:100px"><div id=c style="aspect-ratio:1/1; max-height:100%"></div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
    assert_eq!(bb(&d, &l, "#c").w, 100.0);
}

#[test]
fn canvas_size_and_block_level_static_position() {
    // A canvas is its bitmap's size (width / height attributes), scaled through its ratio. A block-level absolute
    // box after text starts at the line's start, below the line.
    let (d, l) = lay(r#"<div style="height:100px"><canvas id=c width=10 height=20 style="height:100%"></canvas></div><div style="position:relative">text <div id=a style="position:absolute; width:5px; height:5px"></div></div>"#, 300.0);
    let c = bb(&d, &l, "#c");
    assert_eq!((c.w, c.h), (50.0, 100.0));
    let a = bb(&d, &l, "#a");
    let line = texts(&d, &l, "body > div:nth-child(2)");
    assert_eq!(a.x, 0.0, "{line:?}");
    assert!(a.y >= 100.0 + 10.0, "{a:?}");
}

#[test]
fn relative_percentages_and_the_static_position_inside() {
    // bottom: -50% of a 120px high block moves down 60px; an absolute inside keeps its place in the moved box.
    let (d, l) = lay(r#"<style>body{margin:0}div{position:relative}#c{height:120px}#d1{height:50px;bottom:-50%}#d2{height:10px;margin-top:5px;position:absolute;width:10px}#e{top:50%}</style><div id="c"><div id="d1"><div id="d2"></div></div></div><div id="e">x</div>"#, 400.0);
    let y = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content.y;
    assert_eq!(y("#d1"), 60.0);
    assert_eq!(y("#d2"), 65.0);
    // A percentage against a height that depends on the content counts as auto.
    assert_eq!(y("#e"), 120.0);
}

#[test]
fn a_right_to_left_block_sits_at_the_right_edge() {
    // In a right-to-left containing block the left margin gives way (the box's own direction does not matter).
    let (d, l) = lay(r#"<style>body{margin:0}</style><div dir=rtl><div id=a style="width:100px;height:5px"></div>
        <div id=b dir=ltr style="width:100px;height:5px;margin:0 10px"></div></div><div id=c style="width:100px;height:5px"></div>"#, 400.0);
    let x = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content.x;
    assert_eq!((x("#a"), x("#b"), x("#c")), (300.0, 290.0, 0.0));
}

#[test]
fn min_and_max_height_keep_the_last_margin_inside_only_when_they_change_the_height() {
    let (d, l) = lay(r#"<style>body{margin:0}.c{height:30px;margin-bottom:50px}.f{height:10px}</style>
        <div style="min-height:5px"><div class=c></div></div><div id=f1 class=f></div>
        <div style="min-height:100px"><div class=c></div></div><div id=f2 class=f></div>
        <div style="max-height:20px"><div class=c></div></div><div id=f3 class=f></div>"#, 400.0);
    let y = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content.y;
    // 30 + the margin collapsed through; 100 (the margin dropped); 20 (the margin dropped).
    assert_eq!((y("#f1"), y("#f2"), y("#f3")), (80.0, 190.0, 220.0));
}

#[test]
fn a_new_formatting_context_moves_below_floats_it_does_not_fit_beside() {
    // Floats 50 then 100 wide, 75px high each; a 200 × 50 overflow:hidden box at y = 50 overlaps both, so it goes
    // beside the wider one, not the one at its top.
    let (d, l) = lay(r#"<style>body{margin:0;width:400px}.f{float:left;clear:left;height:75px}
        .n{overflow:hidden;width:200px;height:50px}</style><div class=f style="width:50px"></div>
        <div class=f style="width:100px"></div><div class=n></div><div id=b class=n></div>
        <div class=f style="width:250px;height:20px"></div><div id=c class=n style="width:350px"></div>"#, 400.0);
    let r = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content;
    assert_eq!((r("#b").x, r("#b").y), (100.0, 50.0));
    // 350 fits neither beside the 100 wide float nor beside the 250 wide one below it: it goes below both.
    assert_eq!((r("#c").x, r("#c").y), (0.0, 170.0));
}

#[test]
fn margins_after_clearance_stay_inside_the_parent() {
    // The empty box with clearance sits at the float's bottom (1px); the next sibling's top margin joins a margin
    // with clearance, so it does not collapse through the parent's bottom: the parent is 1 + 99 high.
    let (d, l) = lay(r#"<style>body{margin:0}</style><div id=p><div style="float:left;height:1px"></div>
        <div style="clear:left;margin-bottom:20px"></div><div style="margin-top:99px"></div></div><div id=n></div>"#, 400.0);
    let r = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content;
    assert_eq!(r("#p").h, 100.0);
    assert_eq!(r("#n").y, 100.0);
}

#[test]
fn an_inline_table_takes_its_specified_height() {
    let (d, l) = lay(r#"<div style="display:inline-table; width:50px; height:50px; border:25px solid" id=t></div>"#, 400.0);
    let f = l.boxes[l.of_node[node(&d, "#t")][0]].frame;
    assert_eq!((f.border_box().w, f.border_box().h), (100.0, 100.0));
}

#[test]
fn a_right_to_left_table_puts_its_first_column_at_the_right() {
    let (d, l) = lay(r#"<table dir=rtl style="border-spacing:0"><tr><td id=a style="padding:0;width:100px"></td><td id=b style="padding:0;width:50px"></td></tr></table>"#, 400.0);
    let x = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content.x;
    assert_eq!(x("#b") + 50.0, x("#a"));
}

#[test]
fn min_and_max_sizes_reach_tables_columns_and_percentages() {
    // A percentage min-height of a definite parent, a table's max-width, a column's min-width.
    let (d, l) = lay(
        r#"<div style="height:40px"><div id=a style="min-height:100%"></div></div>
<div id=t style="display:table; width:300px; max-width:100px"><div style="display:table-cell">x</div></div>
<div style="display:table"><div id=c style="display:table-column; min-width:70px"></div><div style="display:table-cell" id=d></div></div>"#,
        400.0,
    );
    let f = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame;
    assert_eq!(f("#a").content.h, 40.0);
    assert_eq!(f("#t").content.w, 100.0);
    assert!(f("#d").border_box().w >= 70.0);
}

#[test]
fn content_too_wide_beside_a_float_moves_below_it() {
    let (d, l) = lay(
        r#"<div style="width:200px"><span style="float:left;width:100px;height:40px"></span><span id=b style="display:inline-block;width:150px;height:20px"></span></div>"#,
        400.0,
    );
    let f = l.boxes[l.of_node[node(&d, "#b")][0]].frame;
    assert_eq!((f.content.x, f.content.y >= 40.0), (0.0, true));
}

#[test]
fn an_iframe_keeps_its_default_width_with_a_given_height() {
    let (d, l) = lay(r#"<iframe id=f style="height:50px; border:0"></iframe>"#, 400.0);
    let f = l.boxes[l.of_node[node(&d, "#f")][0]].frame;
    assert_eq!((f.content.w, f.content.h), (300.0, 50.0));
}

#[test]
fn start_alignment_follows_the_direction() {
    let (d, l) = lay(r#"<div dir=rtl style="width:200px"><span id=s style="display:inline-block;width:50px;height:10px"></span></div>"#, 400.0);
    let f = l.boxes[l.of_node[node(&d, "#s")][0]].frame;
    assert_eq!(f.content.x + 50.0, 200.0 + l.boxes[l.of_node[node(&d, "div")][0]].frame.content.x);
}

struct OneImage;
impl cyber_web::layout::Resources for OneImage {
    fn image_size(&self, _: NodeId) -> Option<(f32, f32)> {
        None
    }
    fn url_size(&self, url: &str) -> Option<(f32, f32)> {
        (url == "a.png").then_some((30.0, 40.0))
    }
}

#[test]
fn generated_content_holds_images() {
    // "ab" then a 30 × 40 image, then "c"; an image that does not load is left out.
    let html = r#"<style>div::before{content:"ab" url(a.png) url(missing.png) "c"}</style><div id=d></div>"#;
    let doc = parse(&(String::from(BASE) + html), Options::default());
    let dev = Device { width: 400.0, height: 600.0, print: false };
    let sheets: Vec<Sheet> = style_elements(&doc, &dev).iter().map(|s| Sheet::parse(s, Origin::Author)).collect();
    let st = style_document(&doc, &sheets, dev);
    let l = layout(&doc, &st, &MonoFonts, &OneImage, 400.0, 600.0);
    let img: Vec<_> = l.boxes.iter().filter(|b| b.url.is_some()).collect();
    assert_eq!(img.len(), 1);
    let f = img[0].frame.content;
    assert_eq!((f.x, f.w, f.h), (10.0, 30.0, 40.0));
}

#[test]
fn right_to_left_words_are_reordered() {
    // An override makes "abc" right to left: its letters are drawn reversed, after "x" on the left.
    let (d, l) = lay("<p id=p>x <bdo dir=rtl>abc</bdo></p>", 400.0);
    let p = l.of_node[node(&d, "#p")][0];
    let text: String = l.boxes[p]
        .lines
        .iter()
        .flat_map(|ln| ln.pieces.iter())
        .filter_map(|pc| if let cyber_web::layout::Piece::Text { text, .. } = pc { Some(text.clone()) } else { None })
        .collect();
    assert!(text.contains("cba"), "{text}");
}

#[test]
fn subgrids_share_their_parents_tracks() {
    // The subgrid spans columns 2-3 of the parent: its items get those tracks (shrunk by its padding at the edges),
    // and the wide item in the subgrid widens the parent's third column. Line names come from the parent.
    let (d, l) = lay(
        r#"<div style="display:grid; grid-template-columns:[a] 50px [b] 50px auto; width:400px"><div id=s style="display:grid; grid-column:2/span 2; grid-template-columns:subgrid; padding-left:10px"><div id=p style="height:10px"></div><div id=q style="width:120px; height:10px"></div></div><div id=n style="display:grid; grid-template-columns:subgrid [x] [y]; grid-column:1/span 2"><div id=y style="grid-column:b/y; height:5px"></div></div></div>"#,
        400.0,
    );
    let (s, p, q) = (bb(&d, &l, "#s"), bb(&d, &l, "#p"), bb(&d, &l, "#q"));
    assert_eq!((s.x, s.w), (50.0, 350.0));
    assert_eq!((p.x, p.w), (60.0, 40.0));
    assert_eq!(q.x, 100.0);
    assert_eq!(bb(&d, &l, "#y").x, 50.0);
}

#[test]
fn trailing_ideographic_spaces_hang() {
    // U+3000 is kept (not collapsed) but hangs at the end of a line: the max-content width leaves it out.
    let (d, l) = lay("<div id=a style=\"width:max-content\">xx\u{3000}\u{3000}<br>xx</div><div id=b style=\"width:max-content\">xx\u{3000}x</div>", 400.0);
    let (a, b) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"));
    assert!(a.w < b.w, "{} {}", a.w, b.w);
}

#[test]
fn cjk_punctuation_stays_with_its_ideograph() {
    // An opening bracket never ends a line and a closing mark never starts one: the bracket moves down with
    // the ideograph after it.
    let (d, l) = lay("<div id=a style=\"width:1.5em; font-size:20px\">中中\u{FF08}文</div><div id=b style=\"width:1.5em; font-size:20px\">中中中\u{3002}</div>", 400.0);
    let (a, b) = (texts(&d, &l, "#a"), texts(&d, &l, "#b"));
    assert!(a.iter().any(|t| t.0 == 0.0 && t.2.starts_with('\u{FF08}')), "{a:?}");
    assert!(b.iter().any(|t| t.0 == 0.0 && t.2 == "中\u{3002}"), "{b:?}");
}

#[test]
fn grid_items_share_their_rows_baseline() {
    // The small text moves down so that its baseline meets the big text's; the row grows by that shift.
    let (d, l) = lay(r#"<div style="display:grid; grid-template-columns:100px 100px; align-items:baseline"><div id=a style="font-size:40px; line-height:1">A</div><div id=b style="font-size:10px; line-height:1">b</div></div>"#, 400.0);
    let (a, b) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"));
    assert!(b.y > a.y + 1.0, "{a:?} {b:?}");
    let base = |r: Rect, size: f32| r.y + size * 0.8;
    assert!((base(a, 40.0) - base(b, 10.0)).abs() < 3.0, "{a:?} {b:?}");
}

#[test]
fn lines_avoid_floats_beside_their_whole_height() {
    // The second line is as tall as its inline block: it must clear the second float too, not only the first.
    let (d, l) = lay(r#"<div style="width:400px"><div style="float:left; clear:left; width:50px; height:75px"></div><div style="float:left; clear:left; width:100px; height:75px"></div><span id=a style="display:inline-block; vertical-align:top; width:200px; height:50px"></span> <span id=b style="display:inline-block; vertical-align:top; width:200px; height:50px"></span></div>"#, 800.0);
    let (a, b) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"));
    assert_eq!((a.x, b.x), (50.0, 100.0), "{a:?} {b:?}");
}

#[test]
fn a_float_beside_an_outside_float_moves_down() {
    // CSS 2.1 §9.5.1 rule 7: a left float with another one to its left may not stick out on the right.
    let (d, l) = lay(r#"<div style="float:left; width:500px"><div style="float:left; width:50px; height:300px"></div><div style="margin-left:100px"><div id=f style="float:left; width:425px; height:10px"></div></div></div>"#, 800.0);
    assert_eq!(bb(&d, &l, "#f").y, 300.0);
}

#[test]
fn a_table_moves_down_past_floats_it_does_not_fit_beside() {
    let (d, l) = lay(r#"<div style="width:300px"><div style="float:left; width:100px; height:20px"></div><div style="float:left; width:100px; height:6px"></div><table id=t style="border-spacing:0"><tr><td style="padding:0"><div style="width:150px; height:10px"></div></td></tr></table></div>"#, 800.0);
    let t = bb(&d, &l, "#t");
    assert_eq!((t.x, t.y), (100.0, 6.0), "{t:?}");
}

#[test]
fn the_first_line_indent_counts_in_the_narrowest_width() {
    let (d, l) = lay(r#"<div id=a style="float:left; text-indent:30px; font-size:10px"><span style="display:inline-block; width:10px; height:10px"></span></div>"#, 1.0);
    assert!(bb(&d, &l, "#a").w >= 40.0 - 0.01, "{:?}", bb(&d, &l, "#a"));
}

#[test]
fn relatively_positioned_inline_boxes_move_their_text() {
    // A relative span inside another inline box moves with its text; the space it left stays on the line.
    let (d, l) = lay(r#"<div>aaa<span>x<span id=r style="position:relative; top:25px; left:5px">bbb</span>y</span>ccc</div><div>aaa<span>x<span id=s>bbb</span>y</span>ccc</div>"#, 400.0);
    let _ = d;
    let pieces = |want: &str| -> Vec<(f32, f32)> {
        l.boxes.iter().flat_map(|b| b.lines.iter()).flat_map(|ln| ln.pieces.iter()).filter_map(|p| if let Piece::Text { x, y, text, .. } = p && text == want { Some((*x, *y)) } else { None }).collect()
    };
    let (b, a) = (pieces("bbb"), pieces("aaa"));
    assert_eq!(b.len(), 2, "{b:?}");
    assert_eq!(b[0].0, b[1].0 + 5.0, "{b:?}");
    assert_eq!(b[0].1, a[0].1 + 25.0, "{b:?} {a:?}");
}

#[test]
fn an_overflowing_right_to_left_line_overflows_on_the_left() {
    let (d, l) = lay(r#"<div style="direction:rtl; width:100px"><span id=a style="display:inline-block; width:150px; height:10px"></span></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").x, -50.0);
}

#[test]
fn a_block_cuts_the_edges_of_the_inline_around_it() {
    // The part after the block starts without the inline's left padding and border.
    let (d, l) = lay(r#"<div><span style="padding:0 10px; border:2px solid">aa<div>bb</div>cc</span></div>"#, 400.0);
    let _ = d;
    let at = |want: &str| l.boxes.iter().flat_map(|b| b.lines.iter()).flat_map(|ln| ln.pieces.iter()).find_map(|p| if let Piece::Text { x, text, .. } = p && text == want { Some(*x) } else { None }).unwrap();
    assert_eq!(at("aa"), 12.0);
    assert_eq!(at("cc"), 0.0);
}

#[test]
fn armenian_and_georgian_numbers_add_their_letters() {
    let marker_text = |k: &str, n: i32| String::from(cyber_web::layout::build::marker_text(k, n).trim_end_matches(". "));
    assert_eq!(marker_text("upper-armenian", 1), "\u{531}");
    assert_eq!(marker_text("armenian", 1999), "\u{54C}\u{54B}\u{542}\u{539}");
    assert_eq!(marker_text("lower-armenian", 12), "\u{56A}\u{562}");
    assert_eq!(marker_text("georgian", 10001), "\u{10F5}\u{10D0}");
}

#[test]
fn generated_list_items_and_cells() {
    // An ::after list item gets a marker; a row's ::before cell comes first in the row.
    let (d, l) = lay(r#"<style>#a::after { content: "x"; display: list-item } #r::before { content: "P"; display: table-cell }</style><div id=a>t</div><div style="display:table"><div id=r style="display:table-row"><div style="display:table-cell">A</div></div></div>"#, 400.0);
    assert!(l.boxes.iter().any(|b| b.node.is_none() && b.marker.is_some()));
    let row = l.of_node[node(&d, "#r")][0];
    assert_eq!(l.boxes[row].children.len(), 2);
    assert!(l.boxes[l.boxes[row].children[0]].node.is_none());
}

#[test]
fn justified_lines_spread_their_words() {
    // Each word of a justified line is drawn where its stretched spaces put it; text-justify: none turns it off.
    let (d, l) = lay(r#"<div id=a style="width:60px; text-align:justify; white-space:pre-line">XXX XXX XXX XXX XXX</div><div id=b style="width:60px; text-align:justify; text-justify:none">XXX XXX XXX XXX XXX</div>"#, 400.0);
    let (a, b) = (texts(&d, &l, "#a"), texts(&d, &l, "#b"));
    assert!(a.iter().any(|t| t.2 == "XXX" && t.0 > 41.0), "{a:?}");
    assert_eq!(b[0].2, "XXX XXX XXX", "{b:?}");
}

#[test]
fn inside_markers_sit_on_the_first_line() {
    // An inside marker is the first text of the item's first line, before the content.
    let (d, l) = lay(r#"<ol><li id=a style="list-style-position:inside">X</li></ol>"#, 400.0);
    let t = texts(&d, &l, "#a");
    assert_eq!(t.len(), 2, "{t:?}");
    assert!(t[0].2.starts_with('1') && t[1].2 == "X" && t[0].0 < t[1].0, "{t:?}");
}

#[test]
fn whitespace_between_rows_makes_no_cell() {
    // Whitespace beside the cells of a row is dropped, not wrapped in an anonymous cell.
    let (d, l) = lay(r#"<div style="display:table"><div id=r style="display:table-row"> <div style="display:table-cell">A</div> </div></div>"#, 400.0);
    let row = l.of_node[node(&d, "#r")][0];
    assert_eq!(l.boxes[row].children.len(), 1);
}


#[test]
fn inside_markers_do_not_take_the_item_margins() {
    // The marker inherits from its item but has none of the item's own margins.
    let (d, l) = lay(r#"<div id=o style="display:inline-block"><div style="display:list-item;list-style-position:inside;margin-left:96px"></div></div>"#, 400.0);
    assert!(bb(&d, &l, "#o").w < 120.0);
}

#[test]
fn first_line_styles_reach_the_first_line_of_the_first_child() {
    // div::first-line goes to the first line of its first block child; text keeping its own color is left alone.
    let (d, l) = lay(r#"<style>#a::first-line { color: green } #a b { color: blue }</style><div id=a><p id=p>X <b>Y</b></p></div>"#, 400.0);
    let p = l.of_node[node(&d, "#p")][0];
    assert!(l.boxes[p].first_line.is_some());
    assert!(l.boxes[l.of_node[node(&d, "#a")][0]].first_line.is_none());
}

#[test]
fn an_absolute_table_between_insets_keeps_its_width() {
    // left and right do not stretch a table with an auto width.
    let (d, l) = lay(r#"<div style="position:relative; width:300px; height:50px"><table id=t style="position:absolute; left:0; right:0; border-spacing:0"><tr><td style="padding:0">XX</td></tr></table></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#t").w, 10.0);
}

#[test]
fn a_new_formatting_context_moves_down_when_its_margin_does_not_fit() {
    // 50px beside the float, but a 51px start margin: it goes below the float. A 50% width that does not fit too.
    let (d, l) = lay(r#"<div style="width:100px"><div style="float:right; width:50px; height:40px"></div><div id=a style="display:flow-root; height:10px; margin-left:51px"></div></div><div style="width:100px"><div style="float:left; width:60px; height:40px"></div><div id=b style="overflow:hidden; width:50%; height:10px"></div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").y, 40.0);
    assert_eq!(bb(&d, &l, "#b").y, 90.0);
}

#[test]
fn an_empty_cleared_box_keeps_the_margin_past_its_top() {
    // Clearance puts the box at 100; its 40px top and 140px bottom margins give 100px more inside the parent.
    let (d, l) = lay(r#"<div id=p style="border-top:1px solid"><div style="float:left; width:10px; height:100px"></div><div style="clear:left; margin:40px 0 140px"></div></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#p").h, 201.0);
}


#[test]
fn preserved_tabs_reach_the_next_tab_stop() {
    // Tab stops every 8 spaces (40px here): "abc" then a tab puts the next word at 40, four spaces and a tab too.
    let (d, l) = lay(r#"<div id=a style="white-space:pre">abc	d
    	e</div>"#, 400.0);
    let t = texts(&d, &l, "#a");
    let x_of = |s: &str| t.iter().find(|p| p.2.ends_with(s)).map(|p| p.0);
    assert_eq!((x_of("d"), x_of("e")), (Some(40.0), Some(40.0)), "{t:?}");
}

#[test]
fn tab_size_sets_the_tab_stops() {
    // tab-size: 2 puts stops every 2 spaces (10px), tab-size: 25px every 25px.
    let (d, l) = lay(r#"<div id=a style="white-space:pre; tab-size:2">abc	d</div><div id=b style="white-space:pre; tab-size:25px">abc	d</div>"#, 400.0);
    let x_of = |sel: &str| texts(&d, &l, sel).iter().find(|p| p.2 == "d").map(|p| p.0);
    assert_eq!((x_of("#a"), x_of("#b")), (Some(20.0), Some(25.0)));
}

#[test]
fn generated_content_in_a_column_is_not_shown() {
    let (d, l) = lay(r#"<style>#a::after { content: "X"; display: table-column }</style><div id=a>t</div>"#, 400.0);
    assert_eq!(texts(&d, &l, "#a").len(), 1);
}

#[test]
fn inline_boxes_align_to_the_line_top_and_bottom() {
    // A tall span aligned to the bottom grows the line upward: the small text sits at the line's bottom.
    let (d, l) = lay(r#"<div id=a style="font:10px/1 x">x<span id=s style="font-size:20px; vertical-align:bottom">X</span></div><div id=b style="font:10px/1 x">x<span style="font-size:20px; vertical-align:top">X</span></div>"#, 400.0);
    let (a, b) = (texts(&d, &l, "#a"), texts(&d, &l, "#b"));
    // The small x: lower in the first line than in the second.
    assert!(a[0].1 > b[0].1 - 20.0 + 5.0, "{a:?} {b:?}");
    assert_eq!(bb(&d, &l, "#a").h, 20.0);
}

#[test]
fn an_object_that_cannot_be_shown_shows_its_content() {
    let (d, l) = lay(r#"<div><object data="missing.png">Fallback</object></div>"#, 400.0);
    assert_eq!(texts(&d, &l, "object")[0].2, "Fallback");
}

#[test]
fn a_run_in_brings_its_clearance_and_its_table_parts_stay_inline() {
    // The block it runs into clears the float; a cell inside the run-in makes an inline table there.
    let (d, l) = lay(r#"<div style="float:left; width:10px; height:50px"></div><div style="display:run-in; clear:both">A</div><div id=t>B</div><div style="display:run-in">C<span><span style="display:table-cell">D</span></span></div><div id=u>E</div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#t").y, 50.0);
    let u = l.of_node[node(&d, "#u")][0];
    assert!(l.boxes[u].children.is_empty() && !l.boxes[u].inlines.is_empty());
}

#[test]
fn margin_trim_drops_the_margins_at_the_edges() {
    // The first child's top margin and the last one's bottom margin go; the margins between stay.
    let (d, l) = lay(r#"<div id=a style="margin-trim:block; border:1px solid"><p style="margin:20px 0; height:10px"></p><p style="margin:20px 0; height:10px"></p></div>"#, 400.0);
    assert_eq!(bb(&d, &l, "#a").h, 2.0 + 10.0 + 20.0 + 10.0);
}

#[test]
fn word_break_keeps_punctuation_and_cjk_words() {
    // 5px letters at 10px. The text of each line of #a.
    let lines = |html: &str| {
        let (d, l) = lay(html, 300.0);
        let b = l.of_node[node(&d, "#a")][0];
        l.boxes[b].lines.iter().map(|ln| ln.pieces.iter().filter_map(|p| if let Piece::Text { text, .. } = p { Some(text.clone()) } else { None }).collect::<String>()).collect::<Vec<_>>()
    };
    // break-all never starts a line with a full stop: "XX XXX..." in 5 letters is "XX XX" and "X...".
    let a = lines(r#"<div id=a style="word-break:break-all; width:25px; font-size:10px">XX XXX...</div>"#);
    assert_eq!(a.len(), 2, "{a:?}");
    assert!(a[1].starts_with("X."), "{a:?}");
    // keep-all: no break between ideographs, but one after an ideographic comma.
    let a = lines(r#"<div id=a style="word-break:keep-all; width:20px; font-size:10px">字字、字字</div>"#);
    assert_eq!(a.len(), 2, "{a:?}");
    // keep-all on a line where nothing fits: the ideographs break after all.
    let a = lines(r#"<div id=a style="word-break:keep-all; width:0; font-size:10px">字字字</div>"#);
    assert_eq!(a.len(), 3, "{a:?}");
    // <wbr> is a break opportunity.
    let a = lines(r#"<div id=a style="width:20px; font-size:10px">abcd<wbr>efgh</div>"#);
    assert_eq!(a.len(), 2, "{a:?}");
}

#[test]
fn text_wrap_balance_and_nowrap() {
    // The text of each line of #a; 5px letters at 10px.
    let lines = |html: &str| {
        let (d, l) = lay(html, 300.0);
        let b = l.of_node[node(&d, "#a")][0];
        l.boxes[b].lines.iter().map(|ln| ln.pieces.iter().filter_map(|p| if let Piece::Text { text, .. } = p { Some(text.clone()) } else { None }).collect::<String>().trim().to_string()).collect::<Vec<_>>()
    };
    // Greedy: "aaa bbb ccc" and "ddd"; balanced: two lines of two words.
    let a = lines(r#"<div id=a style="width:55px; font-size:10px">aaa bbb ccc ddd</div>"#);
    assert_eq!(a.len(), 2, "{a:?}");
    assert_eq!(a[0], "aaa bbb ccc", "{a:?}");
    let a = lines(r#"<div id=a style="width:55px; font-size:10px; text-wrap:balance">aaa bbb ccc ddd</div>"#);
    assert_eq!(a, ["aaa bbb", "ccc ddd"], "{a:?}");
    // text-wrap: nowrap keeps one line; the white-space shorthand sets wrapping again.
    let a = lines(r#"<div id=a style="width:20px; font-size:10px; text-wrap:nowrap">aaa bbb</div>"#);
    assert_eq!(a.len(), 1, "{a:?}");
    let a = lines(r#"<div style="text-wrap:nowrap"><div id=a style="width:20px; font-size:10px; white-space:normal">aaa bbb</div></div>"#);
    assert_eq!(a.len(), 2, "{a:?}");
}

#[test]
fn textarea_shows_its_text_in_its_cols_and_rows() {
    // 20 columns × 2 rows by default; the text keeps its spaces (white-space: normal included).
    let (d, l) = lay(r#"<textarea id=a style="white-space:normal; font-size:10px; line-height:10px">a    b</textarea>"#, 300.0);
    let b = l.of_node[node(&d, "#a")][0];
    let c = l.boxes[b].frame.content;
    assert!((c.w - 110.0).abs() < 0.5 && (c.h - 20.0).abs() < 0.5, "{c:?}");
    let t: String = texts(&d, &l, "#a").into_iter().map(|t| t.2).collect();
    assert!(t.contains("a    b"), "{t:?}");
}

#[test]
fn white_space_trim_discards_spaces_at_box_edges() {
    let line = |html: &str| texts_line(html);
    // discard-before / -after take the collapsible space outside the box; discard-inner the spaces inside it.
    assert_eq!(line(r#"<div id=a>a <span style="white-space-trim:discard-before">b</span></div>"#), "ab");
    assert_eq!(line(r#"<div id=a><span style="white-space-trim:discard-after">a</span> b</div>"#), "ab");
    assert_eq!(line(r#"<div id=a>a <span style="white-space-trim:discard-before discard-inner"> b </span> c</div>"#), "ab c");
    // Preserved spaces outside a box stay; inside, discard-inner takes them too.
    assert_eq!(line(r#"<div id=a style="white-space:pre">a <span style="white-space-trim:discard-before">b</span></div>"#), "a b");
    assert_eq!(line(r#"<div id=a style="white-space:pre">[<span style="white-space-trim:discard-inner">  b  </span>]</div>"#), "[b]");
}

/// The text of #a's first line, as one string.
fn texts_line(html: &str) -> String {
    let (d, l) = lay(html, 300.0);
    let b = l.of_node[node(&d, "#a")][0];
    l.boxes[b].lines[0].pieces.iter().filter_map(|p| if let Piece::Text { text, .. } = p { Some(text.clone()) } else { None }).collect()
}

#[test]
fn break_spaces_keeps_other_spaces_with_the_letter_before() {
    // 20px lines of 5px letters: "aa" + an em quad (10px at 10px) does not fit in 15px, but the em quad allows no
    // break before it, so it stays with "aa"; the next line starts with "bb".
    let (d, l) = lay("<div id=a style=\"white-space:break-spaces; width:15px; font-size:10px\">aa\u{2001}bb</div>", 300.0);
    let b = l.of_node[node(&d, "#a")][0];
    let lines: Vec<String> = l.boxes[b].lines.iter().map(|ln| ln.pieces.iter().filter_map(|p| if let Piece::Text { text, .. } = p { Some(text.clone()) } else { None }).collect()).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("aa\u{2001}") && lines[1] == "bb", "{lines:?}");
}

#[test]
fn grid_lanes_align_in_the_stacking_axis() {
    // Two 50px lanes, 100px tall: #a (20px) has #c below it in lane 1 from y = 60; #b is alone in lane 2.
    let (d, l) = lay(r#"<div style="display:grid-lanes; grid-template-columns:50px 50px; height:100px; align-items:stretch">
        <div id=a style="height:auto"><div style="height:20px"></div></div><div id=b style="height:60px; align-self:center"></div>
        <div id=c style="height:10px"></div></div>"#, 300.0);
    let f = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content;
    // #c goes under #a (lane 1 is shorter), at 20; #a has no room to grow; #b is centred in its lane's 100px.
    assert!((f("#c").y - 20.0).abs() < 0.5, "{:?}", f("#c"));
    assert!((f("#b").y - 20.0).abs() < 0.5, "{:?}", f("#b"));
    // #c has a height of its own, so it does not stretch.
    assert!((f("#c").h - 10.0).abs() < 0.5, "{:?}", f("#c"));
}

#[test]
fn grid_lanes_row_item_percent_height_and_minmax_count() {
    // Row lanes of 50px (minmax(50px, 25px) counts as 50px: two lanes in 100px); height: 100% is the lane's.
    let (d, l) = lay(r#"<div style="display:grid-lanes; height:100px; grid-template-rows:repeat(auto-fill, minmax(50px, 25px))">
        <div id=a style="width:50px; height:100%"></div><div id=b style="width:50px; height:100%"></div></div>"#, 300.0);
    let f = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content;
    assert!((f("#a").h - 50.0).abs() < 0.5, "{:?}", f("#a"));
    assert!((f("#b").y - f("#a").y - 50.0).abs() < 0.5, "{:?} {:?}", f("#a"), f("#b"));
}

#[test]
fn grid_lanes_dense_packing_fills_openings() {
    // Lanes of 50px: #a 20px, #b 60px, then #c spans both from y = 60; #d (40px) fits in the hole under #a.
    let (d, l) = lay(r#"<div style="display:grid-lanes; grid-template-columns:50px 50px; grid-lanes-pack:dense; fit-tolerance:0">
        <div id=a style="height:20px"></div><div id=b style="height:60px"></div>
        <div id=c style="height:10px; grid-column:span 2"></div><div id=d style="height:40px"></div></div>"#, 300.0);
    let f = |s: &str| l.boxes[l.of_node[node(&d, s)][0]].frame.content;
    assert!((f("#c").y - 60.0).abs() < 0.5, "{:?}", f("#c"));
    assert!((f("#d").y - 20.0).abs() < 0.5 && f("#d").x < 1.0, "{:?}", f("#d"));
}

#[test]
fn flex_wrap_balance_evens_lines() {
    // Four 25px items in a 100px row with 10px gaps wrap 3 + 1 greedily; balance gives 2 + 2. flex-line-count
    // asks for more lines, and a balanced column of auto height shrinks to fit them; -webkit-box never wraps.
    let (d, l) = lay(
        r#"<div style="display:flex;flex-wrap:balance;width:100px;gap:10px"><i style="width:25px;height:5px"></i><i style="width:25px;height:5px"></i><i id=a style="width:25px;height:5px"></i><i style="width:25px;height:5px"></i></div>
        <div style="display:flex;flex-flow:row wrap balance;flex-line-count:3;width:100px"><i id=b0 style="width:10px;height:5px"></i><i id=b style="width:10px;height:5px"></i><i id=c style="width:10px;height:5px"></i></div>
        <div id=col style="display:flex;flex-flow:column balance;flex-line-count:2;gap:20px"><i style="height:40px"></i><i style="height:40px"></i><i style="height:40px"></i></div>
        <div style="display:-webkit-box;flex-wrap:balance;width:90px"><i id=w0 style="width:50px;height:5px"></i><i id=w style="width:50px;height:5px"></i></div>"#,
        800.0,
    );
    let (a, b, c) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"), bb(&d, &l, "#c"));
    assert_eq!((a.x, a.y), (0.0, 15.0));
    assert!(bb(&d, &l, "#b0").y < b.y && b.y < c.y);
    assert_eq!(bb(&d, &l, "#col").h, 100.0);
    assert_eq!(bb(&d, &l, "#w").y, bb(&d, &l, "#w0").y);
}


#[test]
fn line_clamp_auto_counts_margins_and_keeps_outside_abspos() {
    // Max 100px: with the 15px bottom margin, the fifth line (ending at 100) no longer fits, so four stay and the
    // box ends after the margin. An absolutely positioned box whose containing block is outside stays shown;
    // one inside a hidden positioned block is hidden with it.
    let (d, l) = lay(
        r#"<div id=c style="line-clamp:auto;max-height:100px"><div style="margin:0 0 15px">1<br>2<br>3<br>4<br>5</div><div id=a style="position:absolute"></div><div style="position:relative">6<div id=h style="position:absolute"></div></div></div>"#,
        300.0,
    );
    assert_eq!(bb(&d, &l, "#c").h, 95.0);
    let shown = |sel: &str| !l.boxes[l.of_node[node(&d, sel)][0]].clamped;
    assert!(shown("#a"));
    assert!(!shown("#h"));
}

#[test]
fn quirks_percent_height_sees_through_auto_blocks() {
    // Without a doctype (as here) a percentage height resolves against the nearest block with a height, past auto
    // ones. An absolutely positioned box between top and bottom lends that height to its content's intrinsic width
    // (a square canvas at height 100% is as wide as the box is tall).
    let html = r#"<div style="height:80px"><div><div id=p style="height:50%"></div></div></div>
        <div style="position:relative;height:60px"><div id=a style="position:absolute;top:0;bottom:0"><canvas style="height:100%" width=10 height=10></canvas></div></div>"#;
    let (d, l) = lay(html, 300.0);
    assert_eq!(bb(&d, &l, "#p").h, 40.0);
    assert_eq!(bb(&d, &l, "#a").w, 60.0);
}


#[test]
fn reversed_list_counts_down_to_values_and_custom_steps() {
    // A value on the second item puts the first one above it; a custom step counts down by it, and the list ends
    // on the last item's step; an element inside an item that counts in the list counts in the start too.
    let (d, l) = lay(
        r#"<ol reversed><li id=a>x<li value=6>y<li id=b>z</ol>
        <ol reversed><li id=c>x<li style="counter-increment: list-item -2">y<li id=e>z</ol>
        <ol reversed><li id=f>x<div style="counter-increment: list-item -1"></div><li id=g>y</ol>"#,
        300.0,
    );
    let m = |q: &str| l.boxes[l.of_node[node(&d, q)][0]].marker.clone().map(|m| m.0).unwrap_or_default();
    assert_eq!((m("#a"), m("#b")), ("7. ".into(), "5. ".into()));
    assert_eq!((m("#c"), m("#e")), ("4. ".into(), "1. ".into()));
    assert_eq!((m("#f"), m("#g")), ("3. ".into(), "1. ".into()));
}

#[test]
fn balance_under_line_clamp_evens_the_kept_lines() {
    // 2 lines kept in 60px (12 letters a line): clamped, the first line holds four words and the second "ee" (the
    // long word goes to a third); balanced, those five words and the ellipsis are evened out: three, then two.
    // A lone word too wide for the ellipsis goes, and the ellipsis stands alone.
    let (d, l) = lay(
        r#"<div id=a style="width:60px;line-clamp:2;text-wrap:balance">aa bb cc dd ee ffffffffffffff gg</div>
        <div id=b style="width:40px;line-clamp:2">abc<br>abcdefgh<br>x</div>"#,
        300.0,
    );
    let t = texts(&d, &l, "#a");
    assert_eq!((t[0].2.as_str(), t[1].2.as_str()), ("aa bb cc", "dd ee"), "{t:?}");
    let b = texts(&d, &l, "#b");
    assert_eq!(b.last().unwrap().2, "\u{2026}");
    assert_eq!(b.last().unwrap().0, 0.0);
}

#[test]
fn grid_lanes_ties_go_after_the_last_item() {
    // Three 20px lanes, tolerance 1em (10px): after items of 30, 10 and 25px the lanes end at 30, 10, 25 (no gap).
    // The fourth goes to lane 2, the lowest, which then ends at 20; for the fifth all three lanes are within 10px of
    // it, and the first at or after the cursor (lane 3, after the fourth item) wins, not lane 1.
    let (d, l) = lay(
        r#"<div style="display:grid-lanes;grid-template-columns:repeat(3,20px)"><i style="display:block;height:30px"></i><i style="display:block;height:10px"></i><i style="display:block;height:25px"></i><i id=d style="display:block;height:10px"></i><i id=e style="display:block;height:5px"></i></div>"#,
        300.0,
    );
    assert_eq!(bb(&d, &l, "#d").x, 20.0);
    assert_eq!(bb(&d, &l, "#e").x, 40.0);
}

#[test]
fn size_containment_uses_contain_intrinsic_size() {
    // contain: size ignores the content: an empty-looking box of contain-intrinsic-size, as a float (shrink-to-fit)
    // and in the flow; contain: inline-size keeps the content's height.
    let (d, l) = lay(
        r#"<div id=a style="float:left;contain:size;contain-intrinsic-size:30px 40px">long long text</div>
        <div id=b style="contain:size;contain-intrinsic-size:auto 25px">x<br>y<br>z</div>
        <div id=c style="float:left;contain:inline-size;contain-intrinsic-width:15px">x</div>"#,
        300.0,
    );
    assert_eq!((bb(&d, &l, "#a").w, bb(&d, &l, "#a").h), (30.0, 40.0));
    assert_eq!(bb(&d, &l, "#b").h, 25.0);
    assert_eq!((bb(&d, &l, "#c").w, bb(&d, &l, "#c").h), (15.0, 20.0));
}

#[test]
fn grid_replaced_item_stretched_on_one_axis_keeps_its_ratio() {
    // align-self: stretch fills the row and the width follows the ratio; justify-self: stretch fills the column and
    // the height follows; with both, the area is filled.
    let (d, l) = lay(
        r#"<div style="display:grid;grid-template:100px/200px"><canvas id=a width=10 height=20 style="align-self:stretch"></canvas></div>
        <div style="display:grid;grid-template:200px/100px"><canvas id=b width=10 height=20 style="justify-self:stretch"></canvas></div>
        <div style="display:grid;grid-template:100px/100px"><canvas id=c width=10 height=20 style="place-self:stretch"></canvas></div>"#,
        300.0,
    );
    let (a, b, c) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"), bb(&d, &l, "#c"));
    assert_eq!((a.w, a.h), (50.0, 100.0));
    assert_eq!((b.w, b.h), (100.0, 200.0));
    assert_eq!((c.w, c.h), (100.0, 100.0));
}

#[test]
fn grid_percentage_gaps_margins_and_safe_space_evenly() {
    // A percentage row gap of an auto height resolves against the height within min-height; the percentage of a
    // calc() gap counts as 0 for the grid's own width. An item's percentage margin is of its area's width. With no
    // free space, space-evenly falls back to safe center (the tracks stay at the start).
    let (d, l) = lay(
        r#"<div style="display:grid;grid-template:40px 40px/40px;gap:20%;min-height:140px"><i id=r1></i><i id=r2></i></div>
        <div style="display:inline-grid;grid-template-columns:90px 90px;column-gap:calc(20px + 5%)"><i id=c1></i><i id=c2></i></div>
        <div style="display:grid;grid-template-columns:200px"><i id=m style="display:block;margin-left:calc(10px + 30%);height:5px"></i></div>
        <div style="display:grid;width:50px;justify-content:space-evenly"><i id=e style="display:block;width:100px;height:5px"></i></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#r2").y - bb(&d, &l, "#r1").y, 40.0 + 28.0);
    assert_eq!(bb(&d, &l, "#c2").x - bb(&d, &l, "#c1").x, 90.0 + 30.0);
    assert_eq!(bb(&d, &l, "#m").x, 70.0);
    assert_eq!(bb(&d, &l, "#e").x, 0.0);
}

#[test]
fn grid_item_with_a_ratio_fills_its_column_or_follows_a_stretched_row() {
    // With neither size, an item with aspect-ratio fills its column and its height follows; with align-self:
    // stretch the row gives the height and the width follows; stretched on both axes it fills the area.
    let (d, l) = lay(
        r#"<div style="display:grid;grid-template:50px/100px"><i id=a style="display:block;aspect-ratio:1"></i></div>
        <div style="display:grid;grid-template:100px/50px"><i id=b style="display:block;aspect-ratio:1;align-self:stretch"></i></div>
        <div style="display:grid;grid-template:100px/100px"><i id=c style="display:block;aspect-ratio:2;place-self:stretch"></i></div>"#,
        300.0,
    );
    let (a, b, c) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"), bb(&d, &l, "#c"));
    assert_eq!((a.w, a.h), (100.0, 100.0));
    assert_eq!((b.w, b.h), (100.0, 100.0));
    assert_eq!((c.w, c.h), (100.0, 100.0));
}

#[test]
fn percentage_heights_with_ratios_in_standards_mode_and_grid_contributions() {
    // With a doctype, height:100% in an auto-height block behaves as auto, so the ratio gives the height. A grid
    // item's percentage height in a fixed row resolves while the grid measures its column: a canvas of height 100%
    // inside is then as wide as its ratio says.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="width:100px"><div id=a style="height:100%;aspect-ratio:1"></div></div>
        <div style="display:grid;width:min-content;grid-template-rows:50px"><div id=g style="height:100%"><canvas width=20 height=10 style="height:100%"></canvas></div></div>"#,
        300.0,
    );
    let a = bb(&d, &l, "#a");
    assert_eq!((a.w, a.h), (100.0, 100.0));
    assert_eq!(bb(&d, &l, "#g").w, 100.0);
}

#[test]
fn flex_basis_content_and_a_wrapping_column_sized_by_its_ratio() {
    // flex-basis: content ignores the width: the ratio through the height gives the base size. A wrapping column
    // container whose height comes from its ratio wraps its items in that height.
    let (d, l) = lay(
        r#"<div style="display:flex"><div id=a style="flex-basis:content;height:100px;aspect-ratio:1;width:20px;min-width:0"></div></div>
        <div style="display:flex;flex-direction:column;flex-wrap:wrap;width:100px;aspect-ratio:1"><i id=b style="display:block;width:50px;height:100px"></i><i id=c style="display:block;width:50px;height:100px"></i></div>"#,
        300.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    let (b, c) = (bb(&d, &l, "#b"), bb(&d, &l, "#c"));
    assert_eq!((c.x - b.x, c.y - b.y), (50.0, 0.0));
}

#[test]
fn absolute_boxes_with_a_ratio() {
    // A height of its own wins over left + right: the width follows the ratio. A shrink-to-fit width keeps within
    // the max-height carried over by the ratio.
    let (d, l) = lay(
        r#"<div style="position:relative;width:500px;height:100px"><div id=a style="position:absolute;left:0;right:0;top:0;height:100px;aspect-ratio:1"></div></div>
        <div style="position:relative;height:100px"><div id=b style="position:absolute;aspect-ratio:1;max-height:100%"><i style="display:inline-block;width:200px;height:10px"></i></div></div>"#,
        800.0,
    );
    let (a, b) = (bb(&d, &l, "#a"), bb(&d, &l, "#b"));
    assert_eq!((a.w, a.h), (100.0, 100.0));
    assert_eq!((b.w, b.h), (100.0, 100.0));
}

#[test]
fn width_stretch_fills_the_containing_block() {
    // A float or a replaced float with width: stretch is as wide as its containing block (margins out), whatever
    // floats are beside it; -webkit-fill-available is the same.
    let (d, l) = lay(
        r#"<div style="width:200px"><div id=a style="float:left;width:stretch;height:20px;margin-left:10px"></div><div id=b style="float:left;width:-webkit-fill-available;height:20px"></div>
        <canvas id=c width=1 height=1 style="float:left;width:stretch;height:20px"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 190.0);
    assert_eq!(bb(&d, &l, "#b").w, 200.0);
    assert_eq!(bb(&d, &l, "#c").w, 200.0);
}

#[test]
fn an_anonymous_block_lets_the_height_around_it_through() {
    // The canvas sits in an anonymous block (a <p> follows it): its 100% height is of the inline-block, so it is
    // 100px tall and wide (its ratio), and so is the inline-block.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=t style="display:inline-block;height:100px"><canvas id=c width=10 height=10 style="height:100%"></canvas><p></p></div>"#,
        800.0,
    );
    let c = bb(&d, &l, "#c");
    assert_eq!((c.w, c.h), (100.0, 100.0));
    assert_eq!(bb(&d, &l, "#t").w, 100.0);
}

#[test]
fn an_empty_last_child_sits_before_its_parents_bottom_margin() {
    // The empty relative box at the end of the body collapses through, but the body's bottom margin (collapsing
    // after it) does not move it: its absolute child starts right under the first block.
    let (d, l) = lay(r#"<body style="margin:8px"><div id=a style="height:96px"></div><div id=b style="position:relative"><div id=c style="position:absolute;top:0;height:10px;width:10px"></div></div></body>"#, 800.0);
    assert_eq!(bb(&d, &l, "#b").y, 104.0);
    assert_eq!(bb(&d, &l, "#c").y, 104.0);
}

#[test]
fn clearance_counts_and_absorbs_the_first_childs_top_margin() {
    // The cleared box's top margin collapses with its child's 50px: the hypothetical position counts it. Clearance
    // is still needed here, and the child's margin is then inside it: the child starts right at the float's bottom.
    let (d, l) = lay(
        r#"<div style="float:left;width:70px;height:50px"></div><div style="clear:left"><div id=c style="margin-top:30px;height:10px"></div></div>
        <div style="float:left;width:70px;height:50px"></div><div style="clear:left"><div id=e style="margin-top:80px;height:10px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#c").y, 50.0);
    // No clearance: 80px of margin already passes the float (it ends at 60 + 50 = 110 < 140).
    assert_eq!(bb(&d, &l, "#e").y, 60.0 + 80.0);
}

#[test]
fn a_min_content_height_is_not_stretched() {
    // height: min-content is the content height, but not auto: a grid or flex item with it is not stretched.
    let (d, l) = lay(
        r#"<div style="display:grid;grid-template-rows:100px"><div id=g style="height:min-content"><i style="display:block;height:20px"></i></div></div>
        <div style="display:flex;height:100px"><div id=f style="height:max-content"><i style="display:block;height:30px"></i></div></div>"#,
        300.0,
    );
    assert_eq!(bb(&d, &l, "#g").h, 20.0);
    assert_eq!(bb(&d, &l, "#f").h, 30.0);
}

#[test]
fn grid_items_with_percentage_heights_size_their_column_through_a_ratio() {
    // In a fixed 100px row, an item of height 100% with aspect-ratio 1, or a square canvas of height 100%, makes
    // the inline grid's column 100px wide.
    let (d, l) = lay(
        r#"<div id=a style="display:inline-grid;grid-template-rows:100px"><div style="aspect-ratio:1;height:100%"></div></div>
        <div id=b style="display:inline-grid;grid-template-rows:50px 50px"><canvas width=10 height=10 style="height:100%;grid-row:1/3"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
}

#[test]
fn grid_columns_are_sized_again_once_the_rows_are_known() {
    // The auto row is 100px tall (the second item); the first item's height of 100% then resolves, and its square
    // canvas makes the first column 100px wide (CSS Grid 2 §12.1 step 3).
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:grid;width:0;grid-template:auto/auto auto"><div id=a style="height:100%"><canvas width=10 height=10 style="height:100%"></canvas></div><div><div style="height:100px"></div></div></div>"#,
        800.0,
    );
    let a = bb(&d, &l, "#a");
    assert_eq!((a.w, a.h), (100.0, 100.0));
}

#[test]
fn stretched_grid_items_give_their_children_a_definite_height() {
    // A grid item stretched to its 100px row is definite for its child's 50% height; an image's max-height of 50%
    // of its 200px row makes it 100px tall and, through its ratio, 100px wide.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:grid;grid-template-columns:100px 100px"><div style="min-height:10px"><div id=c style="height:50%"></div></div><div style="height:100px"></div></div>
        <div id=g style="display:inline-grid;grid-template-rows:200px"><canvas width=200 height=200 style="max-height:50%"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#c").h, 50.0);
    assert_eq!(bb(&d, &l, "#g").w, 100.0);
}

#[test]
fn flex_items_measure_with_their_stretched_cross_size() {
    // In a 100px-tall inline-flex row, a 100%-tall square image takes 100px of width.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=f style="display:inline-flex;height:100px"><canvas width=200 height=200 style="height:100%"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#f").w, 100.0);
}

#[test]
fn stretched_flex_items_measure_through_their_ratio() {
    // A stretched aspect-ratio box and a stretched square image each take 100px of width in a 100px-tall row.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=a style="display:inline-flex;height:100px"><div style="aspect-ratio:1/1"></div></div>
        <div id=b style="display:inline-flex;height:100px"><canvas width=20 height=20></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
}

#[test]
fn body_overflow_goes_to_the_viewport() {
    // With the root's overflow visible, the body's `overflow: hidden` belongs to the viewport: the body is no new
    // formatting context and its child's top margin still collapses through it.
    let (d, l) = lay(r#"<!DOCTYPE html><body style="overflow:hidden;margin:0"><p style="margin:20px 0">x</p>"#, 800.0);
    assert_eq!(bb(&d, &l, "body").y, 20.0);
}

#[test]
fn stretched_grid_images_measure_through_their_ratio() {
    // A square image stretched to a 100px row gives its column 100px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=g style="display:inline-grid;grid-template-rows:100px"><canvas width=20 height=20 style="align-self:stretch"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#g").w, 100.0);
}

#[test]
fn grid_columns_resize_for_children_of_stretched_items() {
    // The row is 100px only once sized; the stretched first item's 100%-tall square image then makes its column
    // 100px (Grid §12.1 step 3).
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:grid;width:0;grid-template:auto / auto auto"><div id=a><canvas width=10 height=10 style="height:100%;display:block"></canvas></div><div><div style="height:100px"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
}

#[test]
fn grid_images_with_unresolvable_percentage_heights_follow_their_ratio() {
    // height: 100% of an auto row is auto: the 100px-wide square image is 100px tall, and so is its row.
    let (d, l) = lay(r#"<!DOCTYPE html><div id=g style="display:grid;width:50px"><canvas width=200 height=200 style="height:100%;width:200%"></canvas></div>"#, 800.0);
    assert_eq!(bb(&d, &l, "#g").h, 100.0);
}

#[test]
fn stretched_grid_items_relayout_their_percentage_children() {
    // The first item reaches its 100px row by stretching (its own height stays 100px): its child's 100% is 100px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:grid;grid-template-columns:100px 100px"><div style="min-height:100px"><div id=c style="height:100%"></div></div><div style="height:100px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#c").h, 100.0);
}

#[test]
fn stretched_flex_images_take_their_width_from_the_line() {
    // A 60px square image stretched to a 25px-tall row is 25px wide; a stretched range input keeps its width.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;height:25px"><canvas id=c width=60 height=60></canvas></div>
        <div style="display:flex;height:200px"><input id=r type=range style="margin:0"></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#c").w, 25.0);
    assert!(bb(&d, &l, "#r").w < 150.0);
}

#[test]
fn flex_column_items_with_min_height_min_content_keep_their_content() {
    // min-height: min-content keeps an overflowing item at its content height (and beats max-height).
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;flex-direction:column;height:40px"><div id=a style="overflow:auto;min-height:min-content"><div style="height:80px"></div></div></div>
        <div style="display:flex;flex-direction:column"><div id=b style="max-height:10px;min-height:min-content"><div style="height:20px"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 80.0);
    assert_eq!(bb(&d, &l, "#b").h, 20.0);
}

#[test]
fn grid_replaced_items_without_a_ratio_stretch() {
    // An svg with no ratio stretched in a 350×250 grid fills it once the auto row is sized.
    let (d, l) = lay(r#"<!DOCTYPE html><div style="display:inline-grid;height:250px;width:350px"><svg id=a style="align-self:stretch;justify-self:stretch"></svg></div>"#, 800.0);
    assert_eq!(bb(&d, &l, "#a").h, 250.0);
}

#[test]
fn collapsed_auto_fit_tracks_take_no_gap_from_stretching() {
    // Six 25px auto-fit columns fit in 200px with 10px gaps; three stay (columns 1, 3, 4) and share 200px less two
    // gaps: 60px each.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:grid;width:200px;grid-template-columns:repeat(auto-fit,minmax(25px,auto));column-gap:10px"><div id=a style="grid-column:3"></div><div style="grid-column:4"></div><div style="grid-column:1"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 60.0);
    assert_eq!(bb(&d, &l, "#a").x, 70.0);
}

#[test]
fn grid_rows_resolve_against_the_height_they_make_up() {
    // Two 0.4fr rows around a 100px item make an 80px grid, then take 32px each; a 60% row of a 25px-tall item makes
    // a 25px grid and is then 15px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=g style="display:grid;width:100px;grid-template-rows:repeat(2,minmax(0,0.4fr))"><span id=a style="grid-row:2;height:100px;display:block"></span></div>
        <div id=h style="display:grid;width:50px;grid-template-rows:60%"><div id=b><div style="height:25px"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#g").h, 80.0);
    assert_eq!(bb(&d, &l, "#a").y, 32.0);
    assert_eq!(bb(&d, &l, "#h").h, 25.0);
    assert_eq!(bb(&d, &l, "#b").h, 15.0);
}

#[test]
fn safe_flex_alignment_keeps_overflow_at_the_start() {
    // A 100px item in a 90px wrap-reverse container with `safe flex-start` lines starts at the top; `safe center`
    // items overflow at the bottom only; -webkit-box-align: end aligns the legacy box's items to the bottom.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:90px;height:90px;flex-wrap:wrap-reverse;align-content:safe flex-start"><div id=a style="flex:0 0 100px;height:100px"></div></div>
        <div style="display:flex;height:50px;align-items:safe center"><div id=b style="height:80px;width:10px"></div></div>
        <div style="display:-webkit-box;-webkit-box-align:end;height:50px"><div id=c style="height:10px;width:10px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").y, 0.0);
    assert_eq!(bb(&d, &l, "#b").y, 90.0);
    assert_eq!(bb(&d, &l, "#c").y, 180.0);
}

#[test]
fn tables_as_flex_items_size_with_their_captions() {
    // A table stretched in a 100px row fits its captions and rows in 100px; a 90px-tall table with a 10px caption
    // makes a 100px column (the height leaves the captions out).
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:100px;height:100px"><table id=a style="border-spacing:0;flex-grow:1"><caption style="height:10px"></caption><caption style="height:20px;caption-side:bottom"></caption><td></td></table></div>
        <div id=b style="display:flex;flex-direction:column;width:100px"><table style="border-spacing:0;height:90px"><caption style="height:10px"></caption><td></td></table></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 100.0);
    assert_eq!(bb(&d, &l, "#b").h, 100.0);
}

#[test]
fn flex_tables_keep_their_min_content_width() {
    // A table with 100px-wide content stays 100px wide in a 50px row (min-width: 0) and a 50px column.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:50px"><div id=a style="min-width:0;flex:1 1;display:table"><div style="width:100px;height:10px"></div></div></div>
        <div style="display:flex;flex-direction:column;width:50px"><div id=b style="display:table"><div style="display:table-cell"><div style="width:100px;height:10px"></div></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
}

#[test]
fn wrapping_flex_columns_of_fixed_height_are_as_wide_as_their_lines() {
    // Two 100px items in a 100px-tall wrapping column make two lines of 50px: the max-content width is 100px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=f style="display:flex;flex-flow:column wrap;height:100px;width:max-content"><div style="min-height:0;width:50px;flex:0 0 100px"></div><div style="min-height:0;width:50px;flex:0 0 100px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#f").w, 100.0);
}

#[test]
fn balanced_flex_columns_measure_against_a_percentage_height() {
    // A balanced column 100% of a 120px parent (100px inside its padding) puts four 25px items on two lines.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=p style="height:120px;width:max-content"><div style="display:flex;flex-wrap:balance;flex-direction:column;padding:10px;gap:10px;height:100%;box-sizing:border-box"><div style="width:25px;height:25px"></div><div style="width:25px;height:25px"></div><div style="width:25px;height:25px"></div><div style="width:25px;height:25px"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#p").w, 80.0);
}

#[test]
fn wrapping_flex_columns_break_at_max_height_in_order() {
    // An indefinite height breaks at max-height; items go in `order`: 90 + 10 fill one 100px line, 100 the next.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=a style="display:flex;flex-flow:column wrap;max-height:100px;width:max-content"><div style="min-height:0;width:50px;flex:0 0 100px"></div><div style="min-height:0;width:50px;flex:0 0 100px"></div></div>
        <div id=b style="display:flex;flex-flow:column wrap;height:100px;width:max-content"><div style="width:50px;height:90px;flex:none"></div><div style="width:50px;height:100px;flex:none;order:2"></div><div style="width:50px;height:10px;flex:none;order:1"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
}

#[test]
fn deep_nesting_builds_on_a_small_stack() {
    // Programs on the OS have a 64 KiB stack: building the boxes of 100 nested blocks must stay well within it
    // (each level once cost about 6 KiB there). A 512 KiB thread leaves room for unoptimized builds.
    let html = "<div>".repeat(100) + "x" + &"</div>".repeat(100);
    let t = std::thread::Builder::new().stack_size(512 << 10).spawn(move || lay(&html, 800.0).1.boxes.len()).unwrap();
    assert!(t.join().unwrap() > 100);
}

#[test]
fn buttons_size_their_border_box() {
    // A button's width is its border box, as in browsers' UA sheets.
    let (d, l) = lay(r#"<!DOCTYPE html><button id=b style="width:200px;margin:0">x</button>"#, 800.0);
    assert_eq!(bb(&d, &l, "#b").w, 200.0);
}

#[test]
fn checkboxes_are_13px_border_boxes() {
    // A checkbox is 13 × 13 px; given a size, that is its border box.
    let (d, l) = lay(r#"<!DOCTYPE html><input id=a type=checkbox><input id=b type=radio style="width:50px;height:50px">"#, 800.0);
    assert_eq!(bb(&d, &l, "#a").w, 13.0);
    assert_eq!(bb(&d, &l, "#b").h, 50.0);
}

#[test]
fn auto_fit_max_content_grid_drops_collapsed_columns() {
    // max-width 400px gives six 50px auto-fit columns; only columns 1 and 3 hold items, so the max-content
    // width is 50 + 10 + 50.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=g style="display:grid;width:max-content;max-width:400px;column-gap:10px;grid-template-columns:repeat(auto-fit,50px);grid-auto-columns:50px"><div style="grid-column:1"></div><div style="grid-column:3"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#g").w, 110.0);
}

#[test]
fn stretched_grid_item_sizes_fr_rows_to_the_line() {
    // A grid flex item stretched to a 200px row splits it between its two 1fr rows.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:100px;height:200px"><div style="display:grid;grid:1fr 1fr / auto;flex:1"><div id=a></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 100.0);
}

#[test]
fn ratio_item_with_percentage_width_sizes_a_min_content_grid() {
    // A 50% width has nothing to resolve against while the grid is measured: the item counts as auto, so its
    // 100px height and 1:1 ratio give a 100px column.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=g style="display:grid;width:min-content;height:100px"><div style="height:100px;width:50%;aspect-ratio:1/1"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#g").w, 100.0);
}

#[test]
fn ratio_child_with_percentage_height_widens_its_grid_item() {
    // The item's 100% height is the grid's 100px; its child's 100% height is that too, so its 1:1 ratio makes the
    // centred item 100px wide.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="width:0;height:100px;display:grid;justify-items:center"><div id=a style="height:100%"><div style="height:100%;aspect-ratio:1"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
}

#[test]
fn nested_abspos_takes_its_grid_area() {
    // The abspos box's containing block is the positioned grid, two levels up: its grid-column picks the area
    // between lines 2 and 3 (60px to 110px with a 10px gap).
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:grid;position:relative;width:300px;column-gap:10px;grid-template-columns:repeat(3,50px)"><div style="grid-column:1;height:50px"><div id=x style="position:absolute;inset:0;grid-column:2/3"></div></div></div>"#,
        800.0,
    );
    let x = bb(&d, &l, "#x");
    assert_eq!((x.x - bb(&d, &l, "div").x, x.w), (60.0, 50.0));
}

#[test]
fn collapsed_flex_item_leaves_a_strut() {
    // A collapsed item takes no width but keeps its line as tall as it would have made it: the short item
    // stretches to the collapsed one's 40px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=f style="display:flex;float:left"><div style="width:20px;height:40px;visibility:collapse"></div><div id=a style="width:20px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#f").w, 20.0);
    assert_eq!(bb(&d, &l, "#a").h, 40.0);
}

#[test]
fn single_flex_line_takes_the_min_height() {
    // The row's one line is as tall as the container's min-height, so the stretched item is 100px tall and its
    // child's min-height: 100% resolves against that.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;min-height:100px"><div id=a style="display:flex;width:100px;align-items:center"><span id=s style="display:block;min-height:100%;width:100%"></span></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 100.0);
    assert_eq!(bb(&d, &l, "#s").h, 100.0);
}

#[test]
fn percentage_height_in_auto_column_item_stays_auto() {
    // The inner column's height is just its content's: its 50% item has nothing definite to resolve against.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;flex-direction:column"><div style="display:flex;flex-direction:column"><div style="height:100px"></div><div id=p style="height:50%"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#p").h, 0.0);
}

#[test]
fn content_basis_column_item_keeps_percentage_kids_auto() {
    // flex-basis: content makes the item as tall as its content (200px) in a column of indefinite height, whatever
    // its height: 100px, so its child's 100% height stays auto.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;flex-direction:column"><div style="flex:1 1 content;height:100px;min-height:0"><div style="height:100px"></div><div id=p style="height:100%"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#p").h, 0.0);
}

#[test]
fn auto_height_column_shrinks_items_to_its_max_height() {
    // 250px of content in a column whose max-height is 200px: the item shrinks to 200px (and clips), while its
    // child's 50% height stays auto.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;flex-direction:column;max-height:200px"><div id=i style="min-height:0;overflow:hidden"><div id=c style="height:50%"><div style="height:250px"></div></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#i").h, 200.0);
    assert_eq!(bb(&d, &l, "#c").h, 250.0);
}

#[test]
fn infinite_grow_takes_all_the_free_space() {
    // calc(infinity) is clamped to the largest number: that item takes the whole 100px, the other none.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:100px;height:10px"><div id=a style="flex:calc(infinity) 0 0px"></div><div id=b style="flex:1 0 0px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert!(bb(&d, &l, "#b").w < 0.01);
}

#[test]
fn inflexible_basis_and_gaps_size_a_max_content_row() {
    // Two inflexible 10px items and an 80px gap make a 100px max-content row.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=f style="display:flex;flex-wrap:wrap;column-gap:80px;width:max-content"><div style="flex:0 0 10px"></div><div style="flex:0 0 10px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#f").w, 100.0);
}

#[test]
fn column_replaced_item_min_height_comes_from_its_width() {
    // A 30px-wide square picture with height: 100px in a 1px column shrinks to its automatic minimum: its width
    // through its ratio, 30px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;flex-direction:column;height:1px"><canvas id=c width=10 height=10 style="width:30px;height:100px"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#c").h, 30.0);
}

#[test]
fn row_replaced_item_min_width_comes_from_its_height() {
    // A square picture 30px tall with width: 100px in a 0px row shrinks to its automatic minimum: its height
    // through its ratio; with only min-height: 30px, its 10px natural width raised to that.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:0"><canvas id=a width=10 height=10 style="width:100px;height:30px"></canvas></div><div style="display:flex;width:0"><canvas id=b width=10 height=10 style="width:100px;min-height:30px"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 30.0);
    assert_eq!(bb(&d, &l, "#b").w, 30.0);
}

#[test]
fn flex_basis_fit_content_and_stretch_functions() {
    // stretch(150px) with a 50px margin leaves 100px; fit-content(110px) with a 10px margin is 100px, between the
    // content's 60px minimum and 120px maximum.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:300px"><div id=a style="flex:0 0 stretch(150px);margin-right:50px"></div></div><div style="display:flex;width:300px;font-size:0"><div id=b style="flex:0 0 fit-content(110px);margin-right:10px"><div style="display:inline-block;width:60px"></div><div style="display:inline-block;width:60px"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
}

#[test]
fn stretched_block_item_gives_percentage_kids_its_height() {
    // The block item is stretched to the row's 200px min-height line; its child's 100% height is that.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;min-height:200px"><div><div id=n style="display:flex;height:100%"><div style="width:200px"></div></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#n").h, 200.0);
}

#[test]
fn svg_with_only_a_viewbox_fills_the_width() {
    // No width or height attributes, only a 1:1 viewBox: the picture fills its 100px row and is square.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:100px"><svg id=s viewBox="0 0 200 200"></svg></div><div style="width:80px"><svg id=t viewBox="0 0 2 1" style="display:block"></svg></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#s").w, 100.0);
    assert_eq!(bb(&d, &l, "#s").h, 100.0);
    assert_eq!((bb(&d, &l, "#t").w, bb(&d, &l, "#t").h), (80.0, 40.0));
}

#[test]
fn grid_rows_fill_the_min_height() {
    // The one auto row is stretched to the grid's 100px min-height, and its item with it.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="width:50px;height:50px"><div style="display:grid;min-width:100px;min-height:100px"><div id=i></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#i").h, 100.0);
}

#[test]
fn overflowing_space_around_line_starts_at_main_start() {
    // A 35px item in a 30px flex line: space-around and space-evenly fall back to safe center, so the
    // overflowing item starts at the content edge; with room to spare a single item is centred.
    let (d, l) = lay(
        r#"<!DOCTYPE html><body style="margin:0"><div style="display:flex;width:30px;justify-content:space-around"><div id=a style="flex:0 0 35px;height:5px"></div></div><div style="display:flex;width:30px;justify-content:space-evenly"><div id=b style="flex:0 0 35px;height:5px"></div></div><div style="display:flex;width:30px;justify-content:space-around"><div id=c style="flex:0 0 10px;height:5px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").x, 0.0);
    assert_eq!(bb(&d, &l, "#b").x, 0.0);
    assert_eq!(bb(&d, &l, "#c").x, 10.0);
}

#[test]
fn right_on_a_column_main_axis_means_start() {
    // justify-content: right names the horizontal axis, so a column flex container packs from the top.
    let (d, l) = lay(
        r#"<!DOCTYPE html><body style="margin:0"><div style="display:flex;flex-direction:column;height:50px;justify-content:right"><div id=a style="height:10px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").y, 0.0);
}

#[test]
fn float_takes_a_percentage_of_a_definite_height() {
    // A float's percentage height resolves against its containing block's definite height.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="height:60px"><div id=a style="float:left;width:30px;height:100%"></div></div><div style="height:40px"><span><div id=b style="float:left;width:30px;height:50%"></div></span></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 60.0);
    assert_eq!(bb(&d, &l, "#b").h, 20.0);
}

#[test]
fn justify_self_left_is_physical_in_an_rtl_grid() {
    // In an rtl grid, justify-self: left puts the abspos item at the left of its area, start at the right.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:grid;direction:rtl;position:relative;width:100px;grid:20px/100px"><div id=a style="position:absolute;width:10px;height:10px;justify-self:left"></div><div id=b style="position:absolute;width:10px;height:10px;justify-self:start"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").x, 0.0);
    assert_eq!(bb(&d, &l, "#b").x, 90.0);
}

#[test]
fn content_basis_replaced_item_ignores_its_width() {
    // flex-basis: content sizes a 20x150 canvas stretched to a 60px row through its ratio (8px), not its 30px width.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flex;width:200px;height:60px"><canvas id=c width=20 height=150 style="flex:0 0 content;min-width:0;width:30px"></canvas></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#c").w, 8.0);
}

#[test]
fn wrapped_auto_column_is_as_long_as_its_longest_line() {
    // Four 30px items wrap at the 70px max-height, two per line: the column is 60px tall, not 70px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=f style="display:flex;flex-flow:column wrap;width:20px;max-height:70px"><div style="height:30px"></div><div style="height:30px"></div><div style="height:30px"></div><div style="height:30px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#f").h, 60.0);
}

#[test]
fn empty_block_keeps_its_place_before_its_parents_bottom_margin() {
    // An empty block in an empty parent sits right after the text, not past the parent's bottom margin that
    // collapses through it (CSS 2.1 §8.3.1).
    let (d, l) = lay(
        r#"<!DOCTYPE html><div>Text</div><div id=p style="margin-bottom:8px"><div id=c><div style="position:absolute"></div></div></div>x"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#p").y, 20.0);
    assert_eq!(bb(&d, &l, "#c").y, 20.0);
}

#[test]
fn abspos_max_height_sizes_percentage_children() {
    // height: 80px clamped to max-height: 40px; the child's 50% is of the used 40px.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="position:absolute;width:40px;height:80px;max-height:40px"><div id=c style="height:50%"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#c").h, 20.0);
}

#[test]
fn floating_root_shrinks_to_the_right() {
    // html { float: right } shrinks to its 100px child and sits at the right of the 800px viewport.
    let (d, l) = lay(r#"<!DOCTYPE html><style>html { float: right }</style><div id=c style="width:100px;height:10px"></div>"#, 800.0);
    assert_eq!(bb(&d, &l, "html").x, 700.0);
    assert_eq!(bb(&d, &l, "#c").x, 700.0);
}

#[test]
fn fit_content_length_contributes_to_a_min_content_parent() {
    // Two 60px inline blocks under width: fit-content(100px): min-content 60, max-content 120, so the item
    // contributes 100px to the min-content parent.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div id=o style="width:min-content"><div style="width:fit-content(100px)"><div style="display:inline-block;width:60px"></div> <div style="display:inline-block;width:60px"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#o").w, 100.0);
}

#[test]
fn fit_content_length_leaves_out_margins_and_padding() {
    // fit-content(150px) with a 50px right margin: 100px of room for two 60px inline blocks (min-content 60).
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="width:400px"><div id=a style="width:fit-content(150px);margin-right:50px;font-size:0"><div style="display:inline-block;width:60px"></div><div style="display:inline-block;width:60px"></div></div><div id=b style="width:fit-content(100px);padding-right:20px;box-sizing:border-box;font-size:0"><div style="display:inline-block;width:60px"></div><div style="display:inline-block;width:60px"></div></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
}

#[test]
fn height_stretch_fills_the_parent_and_drops_collapsing_margins() {
    // The parent has no border or padding: the child's margins would collapse through it, so they count as 0 and
    // the child fills all 200px; inside a bordered parent its 10px margins are left out.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="height:200px"><div id=a style="height:stretch;margin:75px 0 25px"></div></div><div style="height:200px;border:2px solid"><div id=b style="height:stretch;margin:10px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").h, 200.0);
    assert_eq!(bb(&d, &l, "#b").h, 180.0);
}

#[test]
fn abspos_stretch_fills_its_containing_block() {
    // width / height: stretch on an absolute box with auto insets fill the 100x80 containing block, margins out.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="position:relative;width:100px;height:80px"><div id=a style="position:absolute;width:stretch;height:stretch;margin:5px"></div></div>"#,
        800.0,
    );
    let a = bb(&d, &l, "#a");
    assert_eq!((a.w, a.h), (90.0, 70.0));
}

#[test]
fn stretch_limits_and_bfc_margins_over_floats() {
    // Beside a 100px float in a 200px block: min-width: stretch widens a 0px root to the 100px band, max-width:
    // stretch narrows a 1000px one to it; a root's 10px left margin reaches over the float, its border box does not.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="width:200px"><div style="float:left;width:100px;height:100px"></div><div id=a style="display:flow-root;height:10px;width:0;min-width:stretch"></div><div id=b style="display:flow-root;height:10px;width:1000px;max-width:stretch"></div><div id=c style="display:flow-root;height:10px;margin-left:10px"></div></div>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 100.0);
    assert_eq!(bb(&d, &l, "#b").w, 100.0);
    let c = bb(&d, &l, "#c");
    assert_eq!((c.x, c.w), (100.0, 100.0));
}

#[test]
fn stretched_replaced_block_fills_the_band_beside_a_float() {
    // A block canvas with width: stretch beside a 100px float in a 200px block takes the 100px band.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="width:200px"><div style="float:left;width:100px;height:100px"></div><canvas id=c width=1 height=1 style="display:block;width:stretch;height:10px"></canvas></div>"#,
        800.0,
    );
    let c = bb(&d, &l, "#c");
    assert_eq!((c.x, c.w), (100.0, 100.0));
}

#[test]
fn abspos_stretch_starts_at_the_static_position() {
    // Both insets auto: the stretched box runs from its static position (50, 50) to the 150px containing block's
    // far edges; a replaced box (canvas) too, whatever its ratio.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:flow-root;position:relative;width:150px;height:150px"><div style="margin:50px 0 0 50px"><div id=a style="position:absolute;width:stretch;height:stretch"></div><canvas id=c width=50 height=25 style="position:absolute;width:stretch;height:stretch"></canvas></div></div>"#,
        800.0,
    );
    let a = bb(&d, &l, "#a");
    assert_eq!((a.x, a.y, a.w, a.h), (50.0, 50.0, 100.0, 100.0));
    let c = bb(&d, &l, "#c");
    assert_eq!((c.w, c.h), (100.0, 100.0));
}

#[test]
fn max_height_does_not_cut_a_tables_rows() {
    let (d, l) = lay(r#"<!DOCTYPE html><table id=t style="max-height:0;border-spacing:0"><tr><td style="padding:0"><div style="height:30px"></div></td></tr></table>"#, 800.0);
    assert_eq!(bb(&d, &l, "#t").h, 30.0);
}

#[test]
fn white_space_between_inline_children_of_a_table_stays() {
    // The anonymous cell around the two inline blocks keeps the space between them.
    let (d, l) = lay(
        r#"<!DOCTYPE html><div style="display:table"><span id=a style="display:inline-block;width:10px;height:5px"></span> <span id=b style="display:inline-block;width:10px;height:5px"></span></div>"#,
        800.0,
    );
    assert!(bb(&d, &l, "#b").x > bb(&d, &l, "#a").x + 10.5);
}

#[test]
fn columns_past_the_cells_need_a_length_width() {
    // Two cells, four <col>s: 0 and percentage widths past the cells add no columns (nor their spacing); 100px
    // ones do.
    let (d, l) = lay(
        r#"<!DOCTYPE html><table id=a style="border-spacing:10px"><col><col><col style="width:0"><col style="width:50%"><tr><td style="padding:0;width:20px"></td><td style="padding:0;width:20px"></td></tr></table><table id=b style="border-spacing:10px"><col><col><col style="width:100px"><tr><td style="padding:0;width:20px"></td><td style="padding:0;width:20px"></td></tr></table>"#,
        800.0,
    );
    assert_eq!(bb(&d, &l, "#a").w, 70.0);
    assert_eq!(bb(&d, &l, "#b").w, 180.0);
}
