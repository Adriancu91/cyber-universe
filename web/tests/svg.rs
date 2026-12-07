//! SVG pictures: parsing, natural sizes and drawing, on small documents written by us.

use cyber_web::svg::{Svg, is_svg};

/// The pixel at (x, y) as (alpha, r, g, b).
fn at(px: &[u32], w: usize, x: usize, y: usize) -> (u32, u32, u32, u32) {
    let v = px[y * w + x];
    (255 - (v >> 24), v >> 16 & 0xFF, v >> 8 & 0xFF, v & 0xFF)
}

#[test]
fn recognizes_svg_documents() {
    assert!(is_svg(b"<?xml version=\"1.0\"?>\n<!DOCTYPE svg PUBLIC \"x\" \"y\">\n<!-- c --><svg xmlns=\"http://www.w3.org/2000/svg\"/>"));
    assert!(is_svg(b"  <svg:svg xmlns:svg=\"http://www.w3.org/2000/svg\"></svg:svg>"));
    assert!(!is_svg(b"<html><svg></svg></html>"));
    assert!(!is_svg(b"\x89PNG\r\n"));
}

#[test]
fn natural_size_and_ratio() {
    let s = Svg::parse(r#"<svg width="8px" height="50%" viewBox="0 0 4 64"/>"#).unwrap();
    assert_eq!(s.natural(), (Some(8.0), None, Some(4.0 / 64.0)));
    let s = Svg::parse(r#"<svg width="2in" height="1in"/>"#).unwrap();
    assert_eq!(s.natural(), (Some(192.0), Some(96.0), Some(2.0)));
    let s = Svg::parse(r#"<svg viewBox="0 0 200 100"/>"#).unwrap();
    assert_eq!(s.natural(), (None, None, Some(2.0)));
    assert_eq!(s.default_size(), (300.0, 150.0));
}

#[test]
fn shapes_fill_their_area() {
    let s = Svg::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10" preserveAspectRatio="none">
            <rect width="50%" height="100%" fill="lime"/>
            <circle cx="15" cy="5" r="4" style="fill: #00f; fill-opacity: 0.5"/>
        </svg>"#,
    )
    .unwrap();
    let px = s.render(40, 20);
    assert_eq!(at(&px, 40, 5, 10), (255, 0, 255, 0));
    // The circle at half opacity; outside it nothing.
    assert_eq!(at(&px, 40, 30, 10), (128, 0, 0, 255));
    assert_eq!(at(&px, 40, 39, 0).0, 0);
}

#[test]
fn view_box_keeps_the_ratio_by_default() {
    // A 10 x 10 square in a 40 x 20 viewport: 20 x 20, centered (x from 10 to 30).
    let s = Svg::parse(r#"<svg viewBox="0 0 10 10"><rect width="10" height="10" fill="red"/></svg>"#).unwrap();
    let px = s.render(40, 20);
    assert_eq!(at(&px, 40, 5, 10).0, 0);
    assert_eq!(at(&px, 40, 20, 10), (255, 255, 0, 0));
    assert_eq!(at(&px, 40, 35, 10).0, 0);
    // A zero-height viewBox draws nothing.
    let s = Svg::parse(r#"<svg viewBox="0 0 8 0"><rect width="100%" height="100%" fill="lime"/></svg>"#).unwrap();
    assert!(s.render(8, 8).iter().all(|v| v >> 24 == 255));
}

#[test]
fn paths_transforms_and_strokes() {
    // A triangle with relative commands, moved by a transform; a horizontal line 4 wide.
    let s = Svg::parse(
        r#"<svg width="40" height="40">
            <g transform="translate(20 0)"><path d="m0 0 h20 v20 z" fill="black"/></g>
            <line x1="0" y1="30" x2="16" y2="30" stroke="blue" stroke-width="4"/>
            <path d="M2 2 A 6 6 0 0 0 14 2" fill="none" stroke="red" stroke-width="2"/>
        </svg>"#,
    )
    .unwrap();
    let px = s.render(40, 40);
    assert_eq!(at(&px, 40, 38, 5), (255, 0, 0, 0));
    assert_eq!(at(&px, 40, 25, 15).0, 0);
    assert_eq!(at(&px, 40, 8, 30), (255, 0, 0, 255));
    assert_eq!(at(&px, 40, 8, 33).0, 0);
    // The arc (a half circle of radius 6 around (8, 2); sweep 0 turns counter-clockwise on screen, through y = 8).
    assert_eq!(at(&px, 40, 8, 8).1, 255);
    assert_eq!(at(&px, 40, 8, 4).0, 0);
}

#[test]
fn use_and_inherited_paint() {
    let s = Svg::parse(
        r##"<svg width="20" height="10" fill="green">
            <defs><rect id="r" width="10" height="10"/></defs>
            <use href="#r"/><use xlink:href="#r" x="10" fill="yellow"/>
        </svg>"##,
    )
    .unwrap();
    let px = s.render(20, 10);
    assert_eq!(at(&px, 20, 5, 5), (255, 0, 128, 0));
    assert_eq!(at(&px, 20, 15, 5), (255, 255, 255, 0));
}
