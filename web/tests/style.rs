//! The cascade and computed values on small pages, written by us after the examples of CSS 2.1 and CSS Cascade.

use cyber_web::css::color::{Color, Rgba};
use cyber_web::css::media::Device;
use cyber_web::css::selectors::parse_list_str;
use cyber_web::css::sheet::{Origin, Sheet};
use cyber_web::dom::{Document, NodeId};
use cyber_web::html::{Options, parse};
use cyber_web::style::*;

const DESKTOP: Device = Device { width: 1024.0, height: 768.0, print: false };

fn styled(html: &str, device: Device) -> (Document, Styles) {
    let doc = parse(html, Options::default());
    let sheets: Vec<Sheet> = style_elements(&doc, &device).iter().map(|s| Sheet::parse(s, Origin::Author)).collect();
    let st = style_document(&doc, &sheets, device);
    (doc, st)
}

fn find(doc: &Document, sel: &str) -> NodeId {
    let l = parse_list_str(sel).unwrap();
    cyber_web::css::selectors::select_all(doc, Document::ROOT, &l)[0]
}

fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba::rgb(r, g, b)
}

#[test]
fn defaults_of_the_browser() {
    let (d, st) = styled("<h1>T</h1><p>a <a href=x>b</a> <b>c</b><ul><li>x</ul><pre>p</pre>", DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    assert_eq!(s("head").display, Display::None);
    assert_eq!(s("html").display, Display::Block);
    assert_eq!(s("body").margin[0], Some(Lp::Px(8.0)));
    assert_eq!(s("h1").font_size, 32.0);
    assert_eq!(s("h1").font_weight, 700);
    assert_eq!(s("h1").margin[0], Some(Lp::Px(32.0 * 0.67)));
    assert_eq!(s("p").margin[2], Some(Lp::Px(16.0)));
    assert_eq!(s("a").color, rgb(0, 0, 238));
    assert_eq!(s("a").decorations_in_effect, 1);
    assert_eq!(s("b").font_weight, 700);
    assert_eq!(s("li").display, Display::ListItem);
    assert_eq!(s("li").list_style_type, "disc");
    assert_eq!(s("ul").padding[3], Lp::Px(40.0));
    assert_eq!(s("pre").white_space, WhiteSpace::Pre);
    assert_eq!(&*s("pre").font_family, &["monospace".to_string()]);
    assert_eq!(&*s("p").font_family, &["serif".to_string()]);
}

#[test]
fn cascade_order() {
    let html = r#"<style>
        p { color: red }
        #x { color: green }
        p.c { color: blue }
        p { color: yellow !important }
        .imp { color: purple }
        div p { margin-top: 3px } p { margin-top: 4px }
        span { color: red !important }
    </style>
    <p id=x class=c>1</p><p class=imp>2</p><div><p id=m>3</p></div>
    <span style="color: blue !important">4</span><i style="color: blue" class=c id=x>5</i>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    assert_eq!(s("p#x").color, rgb(255, 255, 0), "!important beats specificity");
    assert_eq!(s("p.imp").color, rgb(255, 255, 0));
    assert_eq!(s("#m").margin[0], Some(Lp::Px(3.0)), "higher specificity beats later order");
    assert_eq!(s("span").color, rgb(0, 0, 255), "style attribute !important beats author !important");
    assert_eq!(s("i").color, rgb(0, 0, 255), "style attribute beats #id");
}

#[test]
fn inheritance_and_units() {
    let html = r#"<style>
        html { font-size: 20px }
        div { color: rgb(1,2,3); border: 1px solid; font-size: 150%; line-height: 1.5; padding: 2em }
        p { font-size: 2rem; border: inherit; width: 50% }
        span { font-size: 0.5em; margin: 1ex; letter-spacing: .1em }
        em { color: initial; font-size: larger }
        b { all-unknown: 1px; line-height: 10px; color: currentcolor; border-color: unset; font-weight: bolder }
        q { border-style: solid; border-color: currentcolor; color: lime; }
    </style>
    <div><p><span>a<em>b</em></span><b>c</b><q>d</q></p></div>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    let div = s("div");
    assert_eq!(div.font_size, 30.0);
    assert_eq!(div.padding[0], Lp::Px(60.0), "em refers to the element's own font size");
    assert_eq!(div.border_width, [1.0; 4]);
    assert_eq!(div.border_color[0], Color::Current);
    let p = s("p");
    assert_eq!(p.font_size, 40.0, "rem refers to the root");
    assert_eq!(p.color, rgb(1, 2, 3), "color inherits");
    assert_eq!(p.border_width, [1.0; 4], "border: inherit");
    assert_eq!(p.width, Some(Lp::Pct(50.0)));
    assert_eq!(p.line_height, LineHeight::Number(1.5), "a number line-height inherits as a number");
    assert_eq!(p.line_height_px(), 60.0);
    let span = s("span");
    assert_eq!(span.font_size, 20.0);
    assert_eq!(span.margin[0], Some(Lp::Px(10.0)));
    assert!((span.letter_spacing - 2.0).abs() < 1e-4);
    let em = s("em");
    assert_eq!(em.color, Rgba::BLACK);
    assert_eq!(em.font_size, 24.0);
    let b = s("b");
    assert_eq!(b.line_height, LineHeight::Px(10.0));
    assert_eq!(b.font_weight, 700);
    let q = s("q");
    assert_eq!(q.resolve(q.border_color[2]), rgb(0, 255, 0), "currentcolor is the element's own color");
}

#[test]
fn shorthands() {
    let html = r#"<style>
        #a { margin: 1px 2px; padding: 1px 2px 3px; border: 2px dashed #f00; border-left: thick double }
        #b { font: italic bold 12px/1.5 "Liberation Sans", Arial, sans-serif }
        #c { background: #fff url("x.png") no-repeat right top; list-style: square inside }
        #d { margin: 0 auto; border-width: 1px 0; border-style: solid none; overflow: hidden; text-decoration: underline red }
        #e { margin-block: 5px 6px; padding-inline: 7px; inset: 0 auto auto 0; position: absolute }
    </style><div id=a></div><div id=b></div><div id=c></div><div id=d></div><div id=e></div>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    let a = s("#a");
    assert_eq!(a.margin, [Some(Lp::Px(1.0)), Some(Lp::Px(2.0)), Some(Lp::Px(1.0)), Some(Lp::Px(2.0))]);
    assert_eq!(a.padding, [Lp::Px(1.0), Lp::Px(2.0), Lp::Px(3.0), Lp::Px(2.0)]);
    assert_eq!(a.border_width, [2.0, 2.0, 2.0, 5.0]);
    assert_eq!(a.border_style[0], BorderStyle::Dashed);
    assert_eq!(a.border_style[3], BorderStyle::Double);
    assert_eq!(a.border_color[0], Color::Rgba(rgb(255, 0, 0)));
    assert_eq!(a.border_color[3], Color::Current);
    let b = s("#b");
    assert!(b.italic);
    assert_eq!(b.font_weight, 700);
    assert_eq!(b.font_size, 12.0);
    assert_eq!(b.line_height, LineHeight::Number(1.5));
    assert_eq!(&*b.font_family, &["Liberation Sans".to_string(), "Arial".into(), "sans-serif".into()]);
    let c = s("#c");
    assert_eq!(c.background_color, rgb(255, 255, 255));
    assert_eq!(c.background_image.as_deref(), Some("x.png"));
    assert_eq!(c.background_repeat, (Repeat::NoRepeat, Repeat::NoRepeat));
    assert_eq!(c.background_position, (Lp::Pct(100.0), Lp::Pct(0.0)));
    assert_eq!(c.list_style_type, "square");
    assert!(c.list_style_inside);
    let dd = s("#d");
    assert_eq!(dd.margin[1], None);
    assert_eq!(dd.border_width, [1.0, 0.0, 1.0, 0.0]);
    assert_eq!(dd.overflow_x, Overflow::Hidden);
    assert_eq!(dd.decorations_in_effect, 1);
    assert_eq!(dd.decorations_color, rgb(255, 0, 0));
    let e = s("#e");
    assert_eq!(e.margin[0], Some(Lp::Px(5.0)));
    assert_eq!(e.margin[2], Some(Lp::Px(6.0)));
    assert_eq!(e.padding[1], Lp::Px(7.0));
    assert_eq!(e.inset, [Some(Lp::ZERO), None, None, Some(Lp::ZERO)]);
    assert_eq!(e.position, Position::Absolute);
}

#[test]
fn invalid_values_are_dropped() {
    let html = r#"<style>
        p { color: green; color: nonsense; margin-top: 5px; margin-top: 5; width: -3px; display: inline-block; display: weird }
        p { padding: 1px 2px 3px 4px 5px; font-size: 20px; font-size: var(--x); }
        @media (min-width: 2000px) { p { color: red } }
        @media screen and (max-width: 1100px) { p { text-align: center } }
        @media print { p { color: red } }
        @supports (display: grid) { p { visibility: hidden } }
        @supports (display: weird) { p { color: red } }
        @font-face { font-family: X; src: url(x.woff) }
        p:unknown-pseudo, p { color: red }
    </style><p>x</p>"#;
    let (d, st) = styled(html, DESKTOP);
    let p = st.get(find(&d, "p")).unwrap().clone();
    assert_eq!(p.color, rgb(0, 128, 0));
    assert_eq!(p.margin[0], Some(Lp::Px(5.0)));
    assert_eq!(p.width, None);
    assert_eq!(p.display, Display::InlineBlock);
    assert_eq!(p.padding[0], Lp::ZERO);
    // var(--x) with no --x: invalid at computed-value time, so font-size is unset (inherited), not the earlier 20px.
    assert_eq!(p.font_size, 16.0);
    assert_eq!(p.text_align, TextAlign::Center);
    assert!(!p.visible);
}

#[test]
fn media_queries() {
    let html = r#"<style>
        p { color: black }
        @media (max-width: 600px) { p { color: red } }
        @media (600px < width <= 900px) { p { color: green } }
        @media not all and (orientation: portrait) { p { margin-top: 1px } }
        @media screen, print and (min-width: 1px) { p { margin-left: 2px } }
    </style><p>x</p>"#;
    for (w, h, col, top) in [(500.0, 900.0, rgb(255, 0, 0), 16.0), (800.0, 600.0, rgb(0, 128, 0), 1.0), (1200.0, 800.0, Rgba::BLACK, 1.0)] {
        let (d, st) = styled(html, Device { width: w, height: h, print: false });
        let p = st.get(find(&d, "p")).unwrap().clone();
        assert_eq!(p.color, col, "width {}", w);
        assert_eq!(p.margin[0], Some(Lp::Px(top)), "width {}", w);
        assert_eq!(p.margin[3], Some(Lp::Px(2.0)));
    }
}

#[test]
fn blockification_and_pseudo_elements() {
    let html = r#"<style>
        .f { float: left } .a { position: absolute; float: right } td.x { float: left }
        p::before { content: "[" attr(title) "]"; color: red } p::after { content: none }
        li::marker { color: blue }
    </style><span class=f>1</span><span class=a>2</span><table><tr><td class=x>3</td></tr></table>
    <p title=t>x</p><ul><li>y</li></ul>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    assert_eq!(s(".f").display, Display::Block);
    assert_eq!(s(".a").display, Display::Block);
    assert_eq!(s(".a").float, Float::None);
    assert_eq!(s("td.x").display, Display::Block);
    let p = find(&d, "p");
    let before = st.before(p).expect("::before");
    assert_eq!(before.color, rgb(255, 0, 0));
    assert_eq!(before.content.as_ref().unwrap().len(), 3);
    assert!(st.after(p).is_none(), "content: none generates no box");
    assert_eq!(st.marker(find(&d, "li")).unwrap().color, rgb(0, 0, 255));
}

#[test]
fn presentational_hints() {
    let html = r##"<body bgcolor="#ffcc00" text=navy><table border=1 cellpadding=4 cellspacing=0 width=80% align=center>
        <tr><td bgcolor=red align=right valign=top nowrap width=30>a</td></tr></table>
        <font color=green size=5 face="Arial">f</font><center>c</center><img src=x width=10 height="20" align=left>
        <hr size=1 noshade><p align=center>p</p></body>"##;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    assert_eq!(s("body").background_color, rgb(255, 204, 0));
    assert_eq!(s("body").color, rgb(0, 0, 128));
    let t = s("table");
    assert_eq!(t.width, Some(Lp::Pct(80.0)));
    assert_eq!(t.margin[1], None);
    assert_eq!(t.border_width[0], 1.0);
    assert_eq!(t.border_spacing, (0.0, 0.0));
    let td = s("td");
    assert_eq!(td.background_color, rgb(255, 0, 0));
    assert_eq!(td.text_align, TextAlign::Right);
    assert_eq!(td.vertical_align, VerticalAlign::Top);
    assert_eq!(td.white_space, WhiteSpace::NoWrap);
    assert_eq!(td.padding[0], Lp::Px(4.0));
    assert_eq!(td.border_width[0], 1.0);
    assert_eq!(td.width, Some(Lp::Px(30.0)));
    let f = s("font");
    assert_eq!(f.color, rgb(0, 128, 0));
    assert_eq!(f.font_size, 24.0);
    assert_eq!(&*f.font_family, &["Arial".to_string()]);
    assert_eq!(s("center").text_align, TextAlign::Center);
    let img = s("img");
    assert_eq!((img.width, img.height), (Some(Lp::Px(10.0)), Some(Lp::Px(20.0))));
    assert_eq!(img.float, Float::Left);
    assert_eq!(s("hr").border_style[0], BorderStyle::Solid);
    assert_eq!(s("p").text_align, TextAlign::Center);
}

#[test]
fn style_sharing_keeps_results() {
    let mut html = String::from("<style>li:nth-child(odd){color:red} li.x{color:blue}</style><ul>");
    for i in 0..200 {
        html.push_str(if i % 7 == 0 { "<li class=x>a</li>" } else { "<li>a</li>" });
    }
    let (d, st) = styled(&html, DESKTOP);
    let lis = cyber_web::css::selectors::select_all(&d, Document::ROOT, &parse_list_str("li").unwrap());
    for (i, &li) in lis.iter().enumerate() {
        let want = if i % 7 == 0 { rgb(0, 0, 255) } else if i % 2 == 0 { rgb(255, 0, 0) } else { Rgba::BLACK };
        assert_eq!(st.get(li).unwrap().color, want, "li {}", i);
    }
}

#[test]
fn ancestor_filter_changes_nothing() {
    // Each selector colours what it matches; the cascade (with the filter) must agree with select_all (without).
    let sels = ["div.a p + p span", "#m > ul li.k", "section div:not(.a) em", ".a ~ div i", "body > div.a > p", "ul ul li", "div p ~ p b"];
    let page = r#"<div class=a id=m><p>1 <span>s</span></p><p>2 <span>t</span><b>b</b></p>
        <ul><li class=k>k<ul><li>i</li></ul></li></ul></div><div><i>x</i><em>e</em></div>
        <section><div class="a b"><em>f</em></div><div><em>g</em></div></section>"#;
    for (i, sel) in sels.iter().enumerate() {
        let css = format!("<style>{} {{ z-index: {} }}</style>", sel, i + 1);
        let (d, st) = styled(&(css + page), DESKTOP);
        let want = cyber_web::css::selectors::select_all(&d, Document::ROOT, &parse_list_str(sel).unwrap());
        assert!(!want.is_empty(), "{}", sel);
        for n in 0..d.nodes.len() {
            if let Some(s) = st.get(n) {
                assert_eq!(s.z_index == Some(i as i32 + 1), want.contains(&n), "{} node {}", sel, n);
            }
        }
    }
}

#[test]
fn custom_properties_and_var() {
    let html = r#"<style>
        :root { --main: rgb(0, 128, 0); --gap: 7px; --pad: var(--gap); }
        p { color: var(--main); margin: var(--gap) 0 var(--missing, 3px); padding-left: var(--pad) }
        .over { --main: blue }
        .cycle { --a: var(--b); --b: var(--a); color: var(--a, red) }
        .bad { color: var(--nothing) }
        .init { --main: initial; color: var(--main, rgb(1, 2, 3)) }
        .shortfb { margin: var(--none, 1px 2px) }
    </style><div class=over><p id=a>x</p></div><p id=b>y</p>
    <div style="color: rgb(9,9,9)"><p class=cycle id=c>z</p><p class=bad id=d>w</p></div><p class=init id=e>v</p>
    <p class=shortfb id=f>s</p>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    assert_eq!(s("#b").color, rgb(0, 128, 0));
    assert_eq!(s("#a").color, rgb(0, 0, 255));
    assert_eq!(s("#b").margin[0], Some(Lp::Px(7.0)));
    assert_eq!(s("#b").margin[2], Some(Lp::Px(3.0)));
    assert_eq!(s("#b").padding[3], Lp::Px(7.0));
    // A cycle makes both invalid: the fallback is used.
    assert_eq!(s("#c").color, rgb(255, 0, 0));
    // Invalid at computed-value time: color is inherited (unset).
    assert_eq!(s("#d").color, rgb(9, 9, 9));
    assert_eq!(s("#e").color, rgb(1, 2, 3));
    assert_eq!(s("#f").margin[1], Some(Lp::Px(2.0)));
    assert_eq!(s("#f").margin[0], Some(Lp::Px(1.0)));
}

#[test]
fn math_functions() {
    let html = r#"<style>
        html { font-size: 10px }
        p { font-size: calc(1rem + 4px); margin-top: calc(2em - 4px); margin-left: calc((10px + 2px) * 3);
            padding-top: min(5px, 2em); padding-left: clamp(1px, 50vw, 100px); z-index: calc(3 / 2);
            line-height: calc(1em * 2); width: calc(100% - 20px); max-width: min(100%, 600px) }
        .bad { margin-top: calc(10px + 5); margin-left: calc(10px -5px); padding-top: calc(10px * 2px) }
    </style><p id=a>x</p><p id=b class=bad>y</p>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    let a = s("#a");
    assert_eq!(a.font_size, 14.0);
    assert_eq!(a.margin[0], Some(Lp::Px(24.0)));
    assert_eq!(a.margin[3], Some(Lp::Px(36.0)));
    assert_eq!(a.padding[0], Lp::Px(5.0));
    assert_eq!(a.padding[3], Lp::Px(100.0));
    assert_eq!(a.z_index, Some(2));
    assert_eq!(a.line_height, LineHeight::Px(28.0));
    assert_eq!(a.width.unwrap().resolve(500.0), 480.0);
    assert_eq!(a.max_width.unwrap().resolve(500.0), 500.0);
    assert_eq!(a.max_width.unwrap().resolve(1000.0), 600.0);
    // Invalid expressions are dropped at parse time: the earlier declarations stay.
    let b = s("#b");
    assert_eq!(b.margin[0], Some(Lp::Px(24.0)));
    assert_eq!(b.margin[3], Some(Lp::Px(36.0)));
    assert_eq!(b.padding[0], Lp::Px(5.0));
}

#[test]
fn logical_shorthands() {
    let html = r#"<style>
        p { border-block: 3px solid red; border-inline-start: 2px dotted blue; inset-inline: 5px 7px; inset-block: 1px;
            border-inline-end-width: 4px; border-inline-end-style: solid }
    </style><p>x</p>"#;
    let (d, st) = styled(html, DESKTOP);
    let p = st.get(find(&d, "p")).unwrap().clone();
    assert_eq!(p.border_width, [3.0, 4.0, 3.0, 2.0]);
    assert_eq!(p.inset, [Some(Lp::Px(1.0)), Some(Lp::Px(7.0)), Some(Lp::Px(1.0)), Some(Lp::Px(5.0))]);
}

#[test]
fn several_background_layers() {
    let html = r#"<style>
        #a { background: url(top.png) no-repeat right 10px / 20px auto, linear-gradient(red, blue), url(under.png) #0f0 }
        #b { background-image: url(1.png), url(2.png), url(3.png); background-repeat: repeat-x, no-repeat }
        #c { background: url(x.png), url(y.png); background-image: none }
        #d { background-position: left, right bottom }
    </style><div id=a></div><div id=b></div><div id=c></div><div id=d></div>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    let a = s("#a").background_layers();
    assert_eq!(a.len(), 3);
    assert_eq!(a[0].url.as_deref(), Some("top.png"));
    assert_eq!(a[0].repeat, (Repeat::NoRepeat, Repeat::NoRepeat));
    assert_eq!(a[0].position, (Lp::Pct(100.0), Lp::Px(10.0)));
    assert_eq!(a[0].size, BgSize::Lens(Some(Lp::Px(20.0)), None));
    assert!(a[1].gradient.is_some() && a[1].url.is_none());
    assert_eq!(a[1].repeat, (Repeat::Repeat, Repeat::Repeat));
    assert_eq!(a[2].url.as_deref(), Some("under.png"));
    assert_eq!(s("#a").background_color, rgb(0, 255, 0));
    // Shorter lists repeat over the images.
    let b = s("#b").background_layers();
    assert_eq!(b.iter().map(|l| l.repeat.0).collect::<Vec<_>>(), [Repeat::Repeat, Repeat::NoRepeat, Repeat::Repeat]);
    assert_eq!(b[2].url.as_deref(), Some("3.png"));
    // A single later value drops the earlier layers.
    let c = s("#c");
    assert_eq!(c.background_layers().len(), 1);
    assert!(!c.has_background_image());
    assert!(c.background_more.as_ref().is_none_or(|m| m.images.is_empty()));
    assert_eq!(s("#d").background_more.as_ref().unwrap().pos_x, [Lp::Pct(100.0)]);
}

#[test]
fn rec2020_colors_and_whole_turns() {
    // rec2020 decodes with the plain 2.4 power: 0.1264752 is sRGB #141414. A whole turn is exactly no rotation.
    let html = r#"<div id=a style="color: color(rec2020 0.1264752 0.1264752 0.1264752); transform: rotate(360deg)"></div>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = st.get(find(&d, "#a")).unwrap().clone();
    assert!((s.color.r - 20.0).abs() < 0.01 && (s.color.g - 20.0).abs() < 0.01 && (s.color.b - 20.0).abs() < 0.01, "{:?}", s.color);
    assert_eq!(&*s.transform, &[TOp::Matrix([1.0, 0.0, -0.0, 1.0, 0.0, 0.0])]);
}

#[test]
fn a_counter_with_too_many_arguments_is_invalid() {
    // counter(name, style, more) drops the whole declaration; ::first-line rules make a first-line style.
    let (d, st) = styled(r#"<style>p::before { content: "ok" } p::before { content: counter(c, square, x) } p::first-line { color: green }</style><p>t</p>"#, DESKTOP);
    let p = find(&d, "p");
    assert_eq!(st.before(p).unwrap().content.as_ref().map(|c| c.len()), Some(1));
    assert_eq!(st.first_line(p).unwrap().color, rgb(0, 128, 0));
}

#[test]
fn monospace_alone_makes_medium_thirteen_pixels() {
    // Keyword sizes follow the family (13px medium for monospace alone); lengths do not.
    let (d, st) = styled(r#"<pre id=a>x</pre><pre id=b style="font-family: monospace, monospace">x</pre><div style="font-family: monospace"><p id=c style="font-family: serif">x</p><p id=e style="font-size: 2em">x</p></div><pre id=f style="font-size: 20px">x</pre>"#, DESKTOP);
    let fs = |q: &str| st.get(find(&d, q)).unwrap().font_size;
    assert_eq!((fs("#a"), fs("#b"), fs("#c"), fs("#e"), fs("#f")), (13.0, 16.0, 16.0, 26.0, 20.0));
}

#[test]
fn margin_trim_keywords_make_bits() {
    let (d, st) = styled(r#"<p id=a style="margin-trim: block">x</p><p id=b style="margin-trim: block-end inline-start">x</p><p id=c style="margin-trim: block block-start">x</p>"#, DESKTOP);
    let t = |q: &str| st.get(find(&d, q)).unwrap().margin_trim;
    assert_eq!((t("#a"), t("#b"), t("#c")), (3, 6, 0));
}

#[test]
fn multi_keyword_display() {
    let (d, st) = styled(r#"<div id=a style="display: inline flex"></div><div id=b style="display: flow-root inline"></div><div id=c style="display: list-item block"></div><div id=e style="display: inline list-item"></div><div id=f style="display: block block"></div>"#, DESKTOP);
    let s = |sel: &str| st.get(find(&d, sel)).unwrap().display;
    assert_eq!(s("#a"), Display::InlineFlex);
    assert_eq!(s("#b"), Display::InlineBlock);
    assert_eq!(s("#c"), Display::ListItem);
    // Not supported (an inline list item) or invalid: the declaration is dropped.
    assert_eq!(s("#e"), Display::Block);
    assert_eq!(s("#f"), Display::Block);
}

#[test]
fn flow_start_and_contain() {
    let (d, st) = styled(r#"<div id=a style="justify-content: flow-end; contain: content"></div><div id=b style="contain: strict size"></div>"#, DESKTOP);
    let a = st.get(find(&d, "#a")).unwrap();
    assert_eq!(a.justify_content, cyber_web::style::Align::FlexEnd);
    assert_eq!(a.contain, 1 | 2 | 16);
    // strict with another keyword is invalid.
    assert_eq!(st.get(find(&d, "#b")).unwrap().contain, 0);
}

#[test]
fn line_clamp_and_webkit_form_share_the_value() {
    // The later of the two wins; the -webkit- one works only in a vertical -webkit-box. `<integer> auto` is read.
    let (d, st) = styled(
        r#"<div id=a style="line-clamp:2;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:4"></div>
        <div id=b style="line-clamp:4;-webkit-line-clamp:3"></div><div id=c style="line-clamp:3 auto"></div>"#,
        DESKTOP,
    );
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    assert_eq!(s("#a").used_line_clamp(), Some(4));
    assert_eq!(s("#b").used_line_clamp(), None);
    assert_eq!((s("#c").used_line_clamp(), s("#c").line_clamp_auto), (Some(3), true));
}

#[test]
fn header_cells_centre_unless_an_alignment_is_inherited() {
    let html = r#"<table><tr><th id=a>a</th></tr></table><table style="text-align:end"><tr><th id=b>b</th></tr></table>"#;
    let (d, st) = styled(html, DESKTOP);
    let s = |q: &str| st.get(find(&d, q)).unwrap().clone();
    assert_eq!(s("#a").text_align, TextAlign::Center);
    assert_eq!(s("#b").text_align, TextAlign::End);
}
