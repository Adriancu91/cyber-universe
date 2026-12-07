//! Painting: the laid-out boxes become a display list (rectangles, text runs, images, clips) in the order of
//! CSS 2.1 Appendix E (simplified), and the list is drawn into a 0x00RRGGBB pixel buffer with the fonts of
//! `FontSet`, scrolled and clipped. The same order gives the hit test (which element is under a point).

use crate::css::color::{Color, Rgba};
use crate::dom::NodeId;
use crate::font::FontSet;
use crate::layout::{BoxId, Inline, Kind, Layout, Piece, Rect};
use crate::style::{BorderStyle, ComputedStyle, Display, Overflow, Position};
use alloc::{rc::Rc, string::String, vec::Vec};

/// One thing to draw. Coordinates are page coordinates (before scrolling).
#[derive(Clone, Debug)]
pub enum Item {
    Rect { r: Rect, color: Rgba },
    /// A run of text with its left end at `x` on the baseline `y`.
    Text { x: f32, y: f32, text: String, style: Rc<ComputedStyle>, color: Rgba },
    /// A replaced element's picture, scaled into `r` (the content box).
    Image { node: NodeId, r: Rect },
    PushClip(Rect),
    PopClip,
    /// A filled quadrilateral (a rectangle under a rotation or skew), corners in order.
    Quad { p: [(f32, f32); 4], color: Rgba },
}

/// A 2D affine matrix [a, b, c, d, e, f]: x' = a·x + c·y + e, y' = b·x + d·y + f.
type M = [f32; 6];

fn mul(a: M, b: M) -> M {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

fn apply(m: M, (x, y): (f32, f32)) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn corners(r: Rect) -> [(f32, f32); 4] {
    [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())]
}

fn bbox(p: &[(f32, f32)]) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &(x, y) in p {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// True when the matrix keeps rectangles axis-aligned (scales, translations, quarter turns).
fn axis_aligned(m: M) -> bool {
    (m[1] == 0.0 && m[2] == 0.0) || (m[0] == 0.0 && m[3] == 0.0)
}

/// The transform of a box: its matrix about the transform origin (CSS Transforms 1 §6, Transforms 2 for the
/// individual properties: translate, rotate, scale, then transform).
fn matrix_of(s: &ComputedStyle, r: Rect) -> M {
    let ox = r.x + s.transform_origin.0.resolve(r.w);
    let oy = r.y + s.transform_origin.1.resolve(r.h);
    let mut m: M = [1.0, 0.0, 0.0, 1.0, ox, oy];
    for op in s.translate.iter().chain(s.rotate.iter()).chain(s.scale.iter()).chain(s.transform.iter()) {
        let step = match *op {
            crate::style::TOp::Translate(x, y) => [1.0, 0.0, 0.0, 1.0, x.resolve(r.w), y.resolve(r.h)],
            crate::style::TOp::Matrix(k) => k,
        };
        m = mul(m, step);
    }
    mul(m, [1.0, 0.0, 0.0, 1.0, -ox, -oy])
}

/// A region the hit test looks at: the element of `node` covers `r`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub r: Rect,
    pub node: NodeId,
}

#[derive(Default)]
pub struct DisplayList {
    pub items: Vec<Item>,
    /// In paint order: the last region containing a point is the topmost.
    pub regions: Vec<Region>,
}

impl DisplayList {
    /// The element at page point (x, y): the topmost painted box or text there.
    pub fn hit(&self, x: f32, y: f32) -> Option<NodeId> {
        self.regions.iter().rev().find(|g| g.r.contains(x, y)).map(|g| g.node)
    }
}

fn resolve(c: Color, style: &ComputedStyle) -> Rgba {
    match c {
        Color::Current => style.color,
        Color::Rgba(c) => c,
    }
}

fn with_alpha(mut c: Rgba, k: f32) -> Rgba {
    c.a *= k as f64;
    c
}

struct Builder<'a> {
    lay: &'a Layout,
    out: DisplayList,
}

/// Builds the display list of a laid-out page.
pub fn build(lay: &Layout) -> DisplayList {
    let mut b = Builder { lay, out: DisplayList::default() };
    if let Some(root) = lay.root {
        // The canvas takes the root's background (or body's, when the root has none) over the whole page.
        let mut bg = lay.boxes[root].style.background_color;
        if bg.a == 0.0 {
            if let Some(&body) = lay.boxes[root].children.first() {
                if lay.boxes[body].kind == Kind::Block {
                    bg = lay.boxes[body].style.background_color;
                }
            }
        }
        if bg.a > 0.0 {
            let r = Rect { x: 0.0, y: 0.0, w: lay.width.max(lay.viewport.0), h: lay.height.max(lay.viewport.1) };
            b.out.items.push(Item::Rect { r, color: bg });
        }
        b.stack(root, 1.0, true);
    }
    b.out
}

impl Builder<'_> {
    fn style(&self, b: BoxId) -> &Rc<ComputedStyle> {
        &self.lay.boxes[b].style
    }

    fn positioned(&self, b: BoxId) -> bool {
        self.style(b).position != Position::Static
    }

    fn is_float(&self, b: BoxId) -> bool {
        self.style(b).float != crate::style::Float::None
    }

    /// Paints `b` and everything inside it as one unit (a stacking context, a float, an inline-block).
    fn stack(&mut self, b: BoxId, alpha: f32, root: bool) {
        let alpha = alpha * self.style(b).opacity;
        if alpha <= 0.0 {
            return;
        }
        if !root && self.style(b).has_transform() {
            let (i0, r0) = (self.out.items.len(), self.out.regions.len());
            self.stack_inner(b, alpha, root);
            let m = matrix_of(&self.style(b).clone(), self.lay.boxes[b].frame.border_box());
            if m != [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] {
                self.transform_from(i0, r0, m);
            }
            return;
        }
        self.stack_inner(b, alpha, root);
    }

    /// Moves what was added since (`i0`, `r0`) through the matrix `m`.
    fn transform_from(&mut self, i0: usize, r0: usize, m: M) {
        let aligned = axis_aligned(m);
        for it in &mut self.out.items[i0..] {
            match it {
                Item::Rect { r, color } => {
                    let p = corners(*r).map(|c| apply(m, c));
                    *it = if aligned { Item::Rect { r: bbox(&p), color: *color } } else { Item::Quad { p, color: *color } };
                }
                Item::Quad { p, .. } => *p = p.map(|c| apply(m, c)),
                Item::Image { r, .. } => *r = bbox(&corners(*r).map(|c| apply(m, c))),
                Item::PushClip(r) => *r = bbox(&corners(*r).map(|c| apply(m, c))),
                Item::Text { x, y, style, .. } => {
                    (*x, *y) = apply(m, (*x, *y));
                    // A uniform scale scales the text; other transforms only move it.
                    let k = if m[1] == 0.0 && m[2] == 0.0 && m[0] == m[3] { m[0] } else { 1.0 };
                    if k != 1.0 && k > 0.0 {
                        let mut st = (**style).clone();
                        st.font_size *= k;
                        st.letter_spacing *= k;
                        st.word_spacing *= k;
                        *style = Rc::new(st);
                    }
                }
                Item::PopClip => {}
            }
        }
        for g in &mut self.out.regions[r0..] {
            g.r = bbox(&corners(g.r).map(|c| apply(m, c)));
        }
    }

    fn stack_inner(&mut self, b: BoxId, alpha: f32, root: bool) {
        if !root || self.lay.boxes[b].style.background_color.a > 0.0 {
            self.background(b, alpha, root);
        }
        let clip = self.clip_of(b);
        if let Some(c) = clip {
            self.out.items.push(Item::PushClip(c));
        }
        let mut floats = Vec::new();
        let mut positioned = Vec::new();
        // In-flow blocks: backgrounds and borders, in tree order.
        let mut blocks = Vec::new();
        self.blocks(b, &mut blocks, &mut floats, &mut positioned);
        // Positioned descendants by z-index (stable: tree order among equals); the negative ones go right after this
        // unit's own background, under its in-flow content (CSS 2.1 Appendix E, step 3).
        positioned.sort_by_key(|&p| self.style(p).z_index.unwrap_or(0));
        let below = positioned.iter().take_while(|&&p| self.style(p).z_index.is_some_and(|z| z < 0)).count();
        for &p in &positioned[..below] {
            self.stack(p, alpha, false);
        }
        for &k in &blocks {
            self.background(k, alpha, false);
        }
        for f in floats {
            self.stack(f, alpha, false);
        }
        // Inline content of b and of its in-flow blocks (positioned boxes met there are added after the others).
        let mut later = Vec::new();
        self.inline_content(b, alpha, &mut later);
        for k in blocks {
            self.inline_content(k, alpha, &mut later);
        }
        if let Some(_) = clip {
            self.out.items.push(Item::PopClip);
        }
        let mut rest: Vec<BoxId> = positioned[below..].to_vec();
        rest.extend(later);
        rest.sort_by_key(|&p| self.style(p).z_index.unwrap_or(0));
        for p in rest {
            self.stack(p, alpha, false);
        }
    }

    fn clip_of(&self, b: BoxId) -> Option<Rect> {
        let s = self.style(b);
        let clips = |o: Overflow| o != Overflow::Visible;
        if clips(s.overflow_x) || clips(s.overflow_y) {
            let mut r = self.lay.boxes[b].frame.padding_box();
            if !clips(s.overflow_x) {
                r.x -= 1e6;
                r.w += 2e6;
            }
            if !clips(s.overflow_y) {
                r.y -= 1e6;
                r.h += 2e6;
            }
            Some(r)
        } else {
            None
        }
    }

    /// Collects b's in-flow block descendants (stopping at units painted on their own).
    fn blocks(&self, b: BoxId, blocks: &mut Vec<BoxId>, floats: &mut Vec<BoxId>, positioned: &mut Vec<BoxId>) {
        let bx = &self.lay.boxes[b];
        // Flex and grid items with a z-index make stacking contexts, like positioned boxes (Flexbox §4.3, Grid §9).
        let items = matches!(bx.style.display, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid);
        for &k in bx.captions.iter().chain(bx.children.iter()) {
            if self.positioned(k) || (items && self.style(k).z_index.is_some()) {
                positioned.push(k);
            } else if self.is_float(k) {
                floats.push(k);
            } else if !items && matches!(self.lay.boxes[k].kind, Kind::InlineBlock | Kind::Replaced) {
                // Painted with the inline content (flex and grid items are never in a line: they paint here).
            } else if self.style(k).opacity < 1.0 || self.style(k).has_transform() {
                positioned.push(k);
            } else {
                blocks.push(k);
                if self.clip_of(k).is_some() {
                    // A clipping block paints its inside as a unit, so the clip covers it all.
                    blocks.pop();
                    positioned.push(k);
                    continue;
                }
                self.blocks(k, blocks, floats, positioned);
            }
        }
        for i in &bx.inlines {
            match i {
                Inline::Float(f) => floats.push(*f),
                Inline::Abs(a) => positioned.push(*a),
                _ => {}
            }
        }
    }

    fn background(&mut self, b: BoxId, alpha: f32, canvas: bool) {
        let bx = &self.lay.boxes[b];
        let s = bx.style.clone();
        let r = bx.frame.border_box();
        if let Some(n) = bx.node {
            self.out.regions.push(Region { r, node: n });
        }
        if !s.visible || bx.kind == Kind::InlineBox {
            return;
        }
        if !canvas && s.background_color.a > 0.0 {
            self.out.items.push(Item::Rect { r, color: with_alpha(s.background_color, alpha) });
        }
        self.borders(r, &s, [true, true, true, true], alpha);
        if bx.kind == Kind::Replaced {
            if let Some(n) = bx.node {
                self.out.items.push(Item::Image { node: n, r: bx.frame.content });
            }
        }
    }

    /// The four borders of the border box `r` (`sides` says which are drawn: an inline box split over lines
    /// has no left border on its later pieces and no right border on its earlier ones).
    fn borders(&mut self, r: Rect, s: &ComputedStyle, sides: [bool; 4], alpha: f32) {
        let w = s.border_width;
        for side in 0..4 {
            if !sides[side] || w[side] <= 0.0 || matches!(s.border_style[side], BorderStyle::None | BorderStyle::Hidden) {
                continue;
            }
            let mut c = resolve(s.border_color[side], s);
            // 3D styles: the top / left of inset and groove are darker, the others lighter (and the reverse).
            let dark = matches!((s.border_style[side], side), (BorderStyle::Inset | BorderStyle::Groove, 0 | 3) | (BorderStyle::Outset | BorderStyle::Ridge, 1 | 2));
            if matches!(s.border_style[side], BorderStyle::Inset | BorderStyle::Outset | BorderStyle::Groove | BorderStyle::Ridge) {
                let k = if dark { 0.6 } else { 1.0 };
                c = Rgba { r: c.r * k, g: c.g * k, b: c.b * k, a: c.a };
            }
            let c = with_alpha(c, alpha);
            let t = w[side];
            let edge = match side {
                0 => Rect { x: r.x, y: r.y, w: r.w, h: t },
                1 => Rect { x: r.right() - t, y: r.y, w: t, h: r.h },
                2 => Rect { x: r.x, y: r.bottom() - t, w: r.w, h: t },
                _ => Rect { x: r.x, y: r.y, w: t, h: r.h },
            };
            match s.border_style[side] {
                BorderStyle::Dotted | BorderStyle::Dashed => {
                    let dash = if s.border_style[side] == BorderStyle::Dotted { t } else { (t * 3.0).max(3.0) };
                    let horizontal = side == 0 || side == 2;
                    let len = if horizontal { edge.w } else { edge.h };
                    let mut at = 0.0;
                    while at < len {
                        let l = dash.min(len - at);
                        let piece = if horizontal { Rect { x: edge.x + at, w: l, ..edge } } else { Rect { y: edge.y + at, h: l, ..edge } };
                        self.out.items.push(Item::Rect { r: piece, color: c });
                        at += dash * 2.0;
                    }
                }
                BorderStyle::Double if t >= 3.0 => {
                    let third = t / 3.0;
                    let (a, b) = match side {
                        0 | 2 => (Rect { h: third, ..edge }, Rect { y: edge.y + t - third, h: third, ..edge }),
                        _ => (Rect { w: third, ..edge }, Rect { x: edge.x + t - third, w: third, ..edge }),
                    };
                    self.out.items.push(Item::Rect { r: a, color: c });
                    self.out.items.push(Item::Rect { r: b, color: c });
                }
                _ => self.out.items.push(Item::Rect { r: edge, color: c }),
            }
        }
    }

    fn inline_content(&mut self, b: BoxId, alpha: f32, positioned: &mut Vec<BoxId>) {
        let bx = &self.lay.boxes[b];
        // The list marker.
        if let (Some((text, ms)), Some((mx, my))) = (&bx.marker, bx.marker_at) {
            if ms.visible && !bx.style.list_style_inside {
                let item = Item::Text { x: mx, y: my, text: text.clone(), style: ms.clone(), color: with_alpha(ms.color, alpha) };
                self.out.items.push(item);
            }
        }
        let lines = &self.lay.boxes[b].lines;
        for li in 0..lines.len() {
            // Inline boxes' backgrounds first, then the text and atomic boxes over them.
            let n = self.lay.boxes[b].lines[li].pieces.len();
            let spans = (0..n).filter(|&i| matches!(self.lay.boxes[b].lines[li].pieces[i], Piece::Span { .. }));
            let order: Vec<usize> = spans.chain((0..n).filter(|&i| !matches!(self.lay.boxes[b].lines[li].pieces[i], Piece::Span { .. }))).collect();
            for pi in order {
                let p = self.lay.boxes[b].lines[li].pieces[pi].clone();
                match p {
                    Piece::Span { bx: ib, x, w, top, h, first, last } => {
                        let s = self.style(ib).clone();
                        let f = self.lay.boxes[ib].frame;
                        // The span's border box: the content area plus padding and borders (left / right only at its ends).
                        let l = if first { f.padding.left + f.border.left } else { 0.0 };
                        let rr = if last { f.padding.right + f.border.right } else { 0.0 };
                        let r = Rect { x: x - l, y: top - f.padding.top - f.border.top, w: w + l + rr, h: h + f.padding.v() + f.border.v() };
                        if let Some(n) = self.lay.boxes[ib].node {
                            self.out.regions.push(Region { r, node: n });
                        }
                        if s.visible {
                            if s.background_color.a > 0.0 {
                                self.out.items.push(Item::Rect { r, color: with_alpha(s.background_color, alpha) });
                            }
                            self.borders(r, &s, [true, last, true, first], alpha);
                        }
                    }
                    Piece::Text { bx: tb, x, y, w, text } => {
                        let s = self.style(tb).clone();
                        if let Some(n) = self.lay.boxes[tb].node {
                            let (asc, desc) = (s.font_size * 0.9, s.font_size * 0.25);
                            self.out.regions.push(Region { r: Rect { x, y: y - asc, w, h: asc + desc }, node: n });
                        }
                        if s.visible && !text.is_empty() {
                            let color = with_alpha(s.color, alpha);
                            self.out.items.push(Item::Text { x, y, text, style: s, color });
                        }
                    }
                    Piece::Atomic(a) => {
                        if self.positioned(a) {
                            positioned.push(a);
                        } else {
                            self.stack(a, alpha, false);
                        }
                    }
                }
            }
        }
    }
}

/// Where the list is drawn: a pixel buffer, the part of the page it shows, and how images are found.
pub struct Target<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    /// Row length of `pixels` (>= width).
    pub stride: usize,
    /// The page point shown at the buffer's top-left pixel.
    pub scroll_x: f32,
    pub scroll_y: f32,
}

/// The pictures of a page, for `Item::Image`: 0x00RRGGBB pixels, row by row.
pub trait Images {
    fn picture(&self, node: NodeId) -> Option<(&[u32], usize, usize)>;
}

pub struct NoImages;
impl Images for NoImages {
    fn picture(&self, _: NodeId) -> Option<(&[u32], usize, usize)> {
        None
    }
}

fn floor(v: f32) -> i32 {
    crate::font::raster::libm_floor(v)
}

/// Integer pixel bounds (x0, y0, x1, y1) of `r` in the target, cut to `clip`.
fn pixel_box(r: Rect, t: &Target, clip: (i32, i32, i32, i32)) -> Option<(usize, usize, usize, usize)> {
    let x0 = floor(r.x - t.scroll_x + 0.5).max(clip.0);
    let y0 = floor(r.y - t.scroll_y + 0.5).max(clip.1);
    let x1 = floor(r.right() - t.scroll_x + 0.5).min(clip.2);
    let y1 = floor(r.bottom() - t.scroll_y + 0.5).min(clip.3);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as usize, y0 as usize, x1 as usize, y1 as usize))
}

fn blend(dst: u32, c: Rgba, cover: u32) -> u32 {
    // cover: 0..=255 (coverage × alpha).
    if cover >= 255 {
        return (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32;
    }
    let k = cover;
    let mix = |d: u32, s: u32| (s * k + d * (255 - k) + 127) / 255;
    let (dr, dg, db) = (dst >> 16 & 0xFF, dst >> 8 & 0xFF, dst & 0xFF);
    mix(dr, c.r as u32) << 16 | mix(dg, c.g as u32) << 8 | mix(db, c.b as u32)
}

/// Draws the display list. Text needs `fonts`; when it has no faces, text is skipped.
pub fn draw(list: &DisplayList, t: &mut Target, fonts: &FontSet, images: &dyn Images) {
    let full = (0, 0, t.width as i32, t.height as i32);
    let mut clips: Vec<(i32, i32, i32, i32)> = alloc::vec![full];
    for item in &list.items {
        let clip = *clips.last().unwrap();
        match item {
            Item::PushClip(r) => {
                let x0 = floor(r.x - t.scroll_x + 0.5).max(clip.0);
                let y0 = floor(r.y - t.scroll_y + 0.5).max(clip.1);
                let x1 = floor(r.right() - t.scroll_x + 0.5).min(clip.2);
                let y1 = floor(r.bottom() - t.scroll_y + 0.5).min(clip.3);
                clips.push((x0, y0, x1.max(x0), y1.max(y0)));
            }
            Item::PopClip => {
                if clips.len() > 1 {
                    clips.pop();
                }
            }
            Item::Rect { r, color } => {
                let Some((x0, y0, x1, y1)) = pixel_box(*r, t, clip) else { continue };
                let cover = (color.a * 255.0 + 0.5) as u32;
                if cover == 0 {
                    continue;
                }
                for y in y0..y1 {
                    let row = &mut t.pixels[y * t.stride + x0..y * t.stride + x1];
                    if cover >= 255 {
                        row.fill(blend(0, *color, 255));
                    } else {
                        for p in row {
                            *p = blend(*p, *color, cover);
                        }
                    }
                }
            }
            Item::Image { node, r } => {
                let Some((px, pw, ph)) = images.picture(*node) else { continue };
                let Some((x0, y0, x1, y1)) = pixel_box(*r, t, clip) else { continue };
                if pw == 0 || ph == 0 || r.w <= 0.0 || r.h <= 0.0 {
                    continue;
                }
                // Nearest pixel, from the image's own top-left corner.
                let ox = r.x - t.scroll_x;
                let oy = r.y - t.scroll_y;
                for y in y0..y1 {
                    let sy = (((y as f32 + 0.5 - oy) / r.h * ph as f32) as usize).min(ph - 1);
                    for x in x0..x1 {
                        let sx = (((x as f32 + 0.5 - ox) / r.w * pw as f32) as usize).min(pw - 1);
                        t.pixels[y * t.stride + x] = px[sy * pw + sx] & 0x00FF_FFFF;
                    }
                }
            }
            Item::Text { x, y, text, style, color } => {
                if fonts.is_empty() || color.a <= 0.0 {
                    continue;
                }
                draw_text(t, clip, fonts, *x, *y, text, style, *color);
            }
            Item::Quad { p, color } => fill_quad(t, clip, p, *color),
        }
    }
}

/// Fills a convex quadrilateral: a pixel is in when its centre is.
fn fill_quad(t: &mut Target, clip: (i32, i32, i32, i32), p: &[(f32, f32); 4], color: Rgba) {
    let cover = (color.a * 255.0 + 0.5) as u32;
    if cover == 0 {
        return;
    }
    let q = p.map(|(x, y)| (x - t.scroll_x, y - t.scroll_y));
    let b = bbox(&q);
    let y0 = floor(b.y).max(clip.1);
    let y1 = (floor(b.bottom()) + 1).min(clip.3);
    for y in y0..y1 {
        let cy = y as f32 + 0.5;
        let (mut xl, mut xr) = (f32::INFINITY, f32::NEG_INFINITY);
        for i in 0..4 {
            let (a, c) = (q[i], q[(i + 1) % 4]);
            if (a.1 <= cy && c.1 > cy) || (c.1 <= cy && a.1 > cy) {
                let x = a.0 + (cy - a.1) / (c.1 - a.1) * (c.0 - a.0);
                xl = xl.min(x);
                xr = xr.max(x);
            }
        }
        if xl >= xr {
            continue;
        }
        let x0 = floor(xl + 0.5).max(clip.0);
        let x1 = floor(xr + 0.5).min(clip.2);
        if x1 <= x0 {
            continue;
        }
        let row = &mut t.pixels[y as usize * t.stride + x0 as usize..y as usize * t.stride + x1 as usize];
        for px in row {
            *px = blend(*px, color, cover);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(t: &mut Target, clip: (i32, i32, i32, i32), fonts: &FontSet, x: f32, y: f32, text: &str, s: &ComputedStyle, color: Rgba) {
    let size = s.font_size;
    if size < 1.0 {
        return;
    }
    let face = fonts.pick(s);
    let (asc, desc, _) = fonts.vmetrics(face, size);
    let sx = x - t.scroll_x;
    let sy = y - t.scroll_y;
    // Lines wholly outside the clip are skipped early.
    if sy + desc < clip.1 as f32 || sy - asc > clip.3 as f32 {
        return;
    }
    let (glyphs, width) = fonts.shape_spaced(text, face, size, s.letter_spacing, s.word_spacing);
    let base_y = floor(sy + 0.5);
    for g in &glyphs {
        let gx = sx + g.x;
        if gx > clip.2 as f32 + size || gx < clip.0 as f32 - 2.0 * size {
            continue;
        }
        let bm = fonts.render(face, g.glyph, size, gx);
        blit(t, clip, &bm, floor(gx) + bm.left, base_y - bm.top, color);
        if let Some((comma, dx, dy)) = g.below {
            let cx = gx + dx;
            let bm = fonts.render(face, comma, size, cx);
            blit(t, clip, &bm, floor(cx) + bm.left, floor(sy + dy + 0.5) - bm.top, color);
        }
    }
    // Decorations: underline under the baseline, overline at the ascent, line-through near the x-height middle.
    let d = s.decorations_in_effect as i32;
    if d != 0 {
        let th = (size / 14.0).max(1.0);
        let dc = with_alpha(s.decorations_color, color.a as f32);
        let mut line = |yy: f32| {
            let r = Rect { x: sx + t.scroll_x, y: yy + t.scroll_y, w: width, h: th };
            if let Some((x0, y0, x1, y1)) = pixel_box(r, t, clip) {
                for row in y0..y1.max(y0 + 1).min(clip.3 as usize) {
                    for p in &mut t.pixels[row * t.stride + x0..row * t.stride + x1] {
                        *p = blend(*p, dc, (dc.a * 255.0) as u32);
                    }
                }
            }
        };
        if d & crate::css::props::UNDERLINE != 0 {
            line(sy + desc * 0.45);
        }
        if d & crate::css::props::OVERLINE != 0 {
            line(sy - asc);
        }
        if d & crate::css::props::LINE_THROUGH != 0 {
            line(sy - size * 0.3);
        }
    }
}

fn blit(t: &mut Target, clip: (i32, i32, i32, i32), bm: &crate::font::Bitmap, x: i32, y: i32, color: Rgba) {
    let alpha = (color.a * 256.0) as u32;
    for row in 0..bm.h as i32 {
        let py = y + row;
        if py < clip.1 || py >= clip.3 {
            continue;
        }
        for col in 0..bm.w as i32 {
            let px = x + col;
            if px < clip.0 || px >= clip.2 {
                continue;
            }
            let c = bm.data[row as usize * bm.w + col as usize] as u32;
            if c == 0 {
                continue;
            }
            let cover = c * alpha >> 8;
            let i = py as usize * t.stride + px as usize;
            t.pixels[i] = blend(t.pixels[i], color, cover);
        }
    }
}
