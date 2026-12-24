//! Painting: the laid-out boxes become a display list (rectangles, text runs, images, clips) in the order of
//! CSS 2.1 Appendix E (simplified), and the list is drawn into a 0x00RRGGBB pixel buffer with the fonts of
//! `FontSet`, scrolled and clipped. The same order gives the hit test (which element is under a point).

use crate::css::color::{Color, Rgba};
use crate::dom::NodeId;
use crate::font::FontSet;
use crate::layout::{BoxId, Inline, Kind, Layout, Piece, Rect};
use crate::style::{BorderStyle, ComputedStyle, Display, Lp, Overflow, Position, Repeat};
use alloc::{rc::Rc, string::String, vec::Vec};

/// One thing to draw. Coordinates are page coordinates (before scrolling).
#[derive(Clone, Debug)]
pub enum Item {
    Rect { r: Rect, color: Rgba },
    /// A run of text with its left end at `x` on the baseline `y`.
    Text { x: f32, y: f32, text: String, style: Rc<ComputedStyle>, color: Rgba },
    /// A replaced element's picture: from `Images::picture`, or an inline `<svg>` drawn at the box's size.
    Image { node: NodeId, r: Rect, svg: Option<Rc<crate::svg::Svg>> },
    PushClip(Rect),
    PopClip,
    /// A filled quadrilateral (a rectangle under a rotation or skew), corners in order.
    Quad { p: [(f32, f32); 4], color: Rgba },
    /// A rectangle with rounded corners (radii: horizontal, vertical; top-left, top-right, bottom-right, bottom-left),
    /// minus an optional inner rounded rectangle (a border ring).
    RRect { r: Rect, radii: Radii, hole: Option<(Rect, Radii)>, color: Rgba },
    /// A background image (a picture by URL or a gradient) over the positioning `area`, sized, placed and
    /// repeated as the style says, painted inside `r` (rounded by `radii`). The size is found when drawing, once the
    /// picture's own size is known.
    /// `fixed`: `area` is the viewport at no scroll, and moves with the scroll.
    Layer { r: Rect, radii: Radii, area: Rect, img: LayerImg, size: crate::style::BgSize, pos: (Lp, Lp), rep: (Repeat, Repeat), alpha: f32, fixed: bool },
}

/// What a background layer shows.
#[derive(Clone, Debug)]
pub enum LayerImg {
    Url(Rc<str>),
    Gradient(Rc<crate::style::CGradient>),
}

/// Corner radii in pixels: (horizontal, vertical) for top-left, top-right, bottom-right, bottom-left.
pub type Radii = [(f32, f32); 4];

/// The used radii of a box (CSS Backgrounds 3 §5.5): percentages of the border box, scaled down together when
/// adjacent ones would overlap.
fn radii_of(s: &ComputedStyle, r: Rect) -> Option<Radii> {
    let mut out = [(0.0, 0.0); 4];
    for (k, (x, y)) in s.border_radius.iter().enumerate() {
        out[k] = (x.resolve(r.w).max(0.0), y.resolve(r.h).max(0.0));
    }
    if out.iter().all(|c| c.0 <= 0.0 || c.1 <= 0.0) {
        return None;
    }
    let mut f = 1.0f32;
    let mut fit = |len: f32, a: f32, b: f32| {
        if a + b > len && a + b > 0.0 {
            f = f.min(len / (a + b));
        }
    };
    fit(r.w, out[0].0, out[1].0);
    fit(r.w, out[3].0, out[2].0);
    fit(r.h, out[0].1, out[3].1);
    fit(r.h, out[1].1, out[2].1);
    for c in &mut out {
        c.0 *= f;
        c.1 *= f;
    }
    Some(out)
}

/// The inner radii of a ring: each corner's radii less the adjacent border widths (top, right, bottom, left).
fn inner_radii(o: Radii, w: [f32; 4]) -> Radii {
    let sub = |a: f32, b: f32| (a - b).max(0.0);
    [
        (sub(o[0].0, w[3]), sub(o[0].1, w[0])),
        (sub(o[1].0, w[1]), sub(o[1].1, w[0])),
        (sub(o[2].0, w[1]), sub(o[2].1, w[2])),
        (sub(o[3].0, w[3]), sub(o[3].1, w[2])),
    ]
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
/// Moves `items` and `regions` through the matrix `m` (a transformed box, or the whole page at a zoom).
fn transform_items(items: &mut [Item], regions: &mut [Region], m: M) {
    let aligned = axis_aligned(m);
    for it in items.iter_mut() {
        match it {
            Item::Rect { r, color } => {
                let p = corners(*r).map(|c| apply(m, c));
                *it = if aligned { Item::Rect { r: bbox(&p), color: *color } } else { Item::Quad { p, color: *color } };
            }
            Item::Quad { p, .. } => *p = p.map(|c| apply(m, c)),
            Item::Layer { r, area, radii, .. } => {
                // Moved and scaled with the box (a rotation turns its box only).
                let (sx, sy) = if m[1] == 0.0 { (m[0].abs(), m[3].abs()) } else { (m[2].abs(), m[1].abs()) };
                *r = bbox(&corners(*r).map(|c| apply(m, c)));
                *area = bbox(&corners(*area).map(|c| apply(m, c)));
                *radii = radii.map(|(a, b)| (a * sx, b * sy));
            }
            Item::RRect { r, radii, hole, color } => {
                if aligned {
                    // Quarter turns swap the radii's axes; scales scale them.
                    let (sx, sy) = if m[1] == 0.0 { (m[0].abs(), m[3].abs()) } else { (m[2].abs(), m[1].abs()) };
                    let swap = m[1] != 0.0;
                    let fix = |rr: &Radii| rr.map(|(a, b)| if swap { (b * sx, a * sy) } else { (a * sx, b * sy) });
                    *r = bbox(&corners(*r).map(|c| apply(m, c)));
                    *radii = fix(radii);
                    if let Some((h, hr)) = hole {
                        *h = bbox(&corners(*h).map(|c| apply(m, c)));
                        *hr = fix(hr);
                    }
                } else if hole.is_none() {
                    *it = Item::Quad { p: corners(*r).map(|c| apply(m, c)), color: *color };
                } else {
                    *r = bbox(&corners(*r).map(|c| apply(m, c)));
                    if let Some((h, _)) = hole {
                        *h = bbox(&corners(*h).map(|c| apply(m, c)));
                    }
                }
            }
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
    for g in regions.iter_mut() {
        g.r = bbox(&corners(g.r).map(|c| apply(m, c)));
    }
}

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

    /// Scales everything from the page's top-left corner by `k` (the browser's zoom): boxes, text sizes, pictures,
    /// clips and the hit regions, as a uniform `transform: scale(k)` would.
    pub fn zoom(&mut self, k: f32) {
        if k > 0.0 && k != 1.0 {
            transform_items(&mut self.items, &mut self.regions, [k, 0.0, 0.0, k, 0.0, 0.0]);
        }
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

/// A style's background image layers, the bottom one first (the order they are painted in).
/// The viewport at no scroll: where `background-attachment: fixed` places an image.
fn viewport_of(lay: &Layout) -> Rect {
    Rect { x: 0.0, y: 0.0, w: lay.viewport.0, h: lay.viewport.1 }
}

fn layers(s: &ComputedStyle) -> Vec<(LayerImg, crate::style::BgLayer)> {
    if !s.has_background_image() {
        return Vec::new();
    }
    let mut out: Vec<_> = s
        .background_layers()
        .into_iter()
        .filter_map(|l| {
            let img = match (&l.gradient, &l.url) {
                (Some(g), _) => LayerImg::Gradient(g.clone()),
                (None, Some(u)) => LayerImg::Url(u.clone()),
                _ => return None,
            };
            Some((img, l))
        })
        .collect();
    out.reverse();
    out
}

struct Builder<'a> {
    lay: &'a Layout,
    out: DisplayList,
    /// The box whose background became the canvas's (the root, or body): it does not paint it again.
    canvas_src: Option<BoxId>,
    /// How many transformed boxes are around the one being painted: inside one, `fixed` backgrounds scroll.
    transformed: u32,
    /// Positioned boxes inside floats, painted by the float's parent stacking context instead (CSS 2.1 Appendix E).
    hoisted: Vec<BoxId>,
}

/// Builds the display list of a laid-out page.
pub fn build(lay: &Layout) -> DisplayList {
    let mut b = Builder { lay, out: DisplayList::default(), canvas_src: None, transformed: 0, hoisted: Vec::new() };
    if let Some(root) = lay.root {
        // The canvas takes the root's background (or body's, when the root has none) over the whole page; its
        // images are still sized and placed against the root element's box (CSS Backgrounds 3 §2.11.2).
        let has_bg = |s: &ComputedStyle| s.background_color.a > 0.0 || s.has_background_image();
        let mut src = root;
        if !has_bg(&lay.boxes[root].style)
            && let Some(&body) = lay.boxes[root].children.first()
            && lay.boxes[body].kind == Kind::Block
        {
            src = body;
        }
        let s = lay.boxes[src].style.clone();
        if has_bg(&s) && s.visible {
            b.canvas_src = Some(src);
            let r = Rect { x: 0.0, y: 0.0, w: lay.width.max(lay.viewport.0), h: lay.height.max(lay.viewport.1) };
            if s.background_color.a > 0.0 {
                b.out.items.push(Item::Rect { r, color: s.background_color });
            }
            let area = lay.boxes[root].frame.padding_box();
            for (img, l) in layers(&s) {
                b.out.items.push(Item::Layer { r, radii: [(0.0, 0.0); 4], area: if l.fixed { viewport_of(lay) } else { area }, img, size: l.size, pos: l.position, rep: l.repeat, alpha: 1.0, fixed: l.fixed });
            }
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
        if alpha <= 0.0 || self.lay.boxes[b].clamped {
            return;
        }
        if !root && self.style(b).has_transform() {
            let (i0, r0) = (self.out.items.len(), self.out.regions.len());
            self.transformed += 1;
            self.stack_inner(b, alpha, root);
            self.transformed -= 1;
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
        transform_items(&mut self.out.items[i0..], &mut self.out.regions[r0..], m);
    }

    fn stack_inner(&mut self, b: BoxId, alpha: f32, root: bool) {
        // clip: rect() cuts an absolutely positioned box and everything inside it (CSS 2.1 §11.1.2).
        let s = self.style(b);
        let cut = match s.clip_rect {
            Some(c) if matches!(s.position, Position::Absolute | Position::Fixed) => {
                let r = self.lay.boxes[b].frame.border_box();
                let (t, rt, bt, l) = (c[0].unwrap_or(0.0), c[1].unwrap_or(r.w), c[2].unwrap_or(r.h), c[3].unwrap_or(0.0));
                Some(Rect { x: r.x + l, y: r.y + t, w: (rt - l).max(0.0), h: (bt - t).max(0.0) })
            }
            _ => None,
        };
        if let Some(c) = cut {
            self.out.items.push(Item::PushClip(c));
        }
        self.stack_content(b, alpha, root);
        if cut.is_some() {
            self.out.items.push(Item::PopClip);
        }
    }

    fn stack_content(&mut self, b: BoxId, alpha: f32, root: bool) {
        // The root paints its borders even when its background went to the canvas (`background` skips that part).
        self.background(b, alpha, root);
        let clip = self.clip_of(b);
        if clip.is_some() {
            // The captions of a clipping table paint outside its clip (`blocks` leaves them out).
            for c in self.lay.boxes[b].captions.clone() {
                self.stack(c, alpha, false);
            }
        }
        if let Some(c) = clip {
            self.out.items.push(Item::PushClip(c));
        }
        let mut floats = Vec::new();
        let mut positioned = Vec::new();
        // In-flow blocks: backgrounds and borders, in tree order.
        let mut blocks = Vec::new();
        self.blocks(b, &mut blocks, &mut floats, &mut positioned);
        positioned.retain(|p| !self.hoisted.contains(p));
        // A float paints as a unit, but the positioned boxes inside it belong to this stacking context (unless the
        // float clips or groups them).
        let mut q: Vec<BoxId> = floats.clone();
        while let Some(f) = q.pop() {
            let st = self.style(f);
            // (Flex and grid items paint the same way but keep theirs, in order-modified document order.)
            if !self.is_float(f) || self.positioned(f) || self.clip_of(f).is_some() || st.opacity < 1.0 || st.has_transform() {
                continue;
            }
            let (mut bl, mut ff, mut pp) = (Vec::new(), Vec::new(), Vec::new());
            self.blocks(f, &mut bl, &mut ff, &mut pp);
            pp.retain(|&p| self.positioned(p));
            for p in pp {
                self.hoisted.push(p);
                positioned.push(p);
            }
            q.extend(ff);
        }
        // Positioned descendants by z-index (stable: tree order among equals); the negative ones go right after this
        // unit's own background, under its in-flow content (CSS 2.1 Appendix E, step 3).
        positioned.sort_by_key(|&p| self.style(p).z_index.unwrap_or(0));
        let below = positioned.iter().take_while(|&&p| self.style(p).z_index.is_some_and(|z| z < 0)).count();
        for &p in &positioned[..below] {
            self.stack_clipped(p, b, clip, alpha);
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
            self.stack_clipped(p, b, clip, alpha);
        }
    }

    /// Paints `p`, a positioned descendant of `b`, inside `b`'s overflow clip when `b` is on its chain of containing
    /// blocks (CSS 2.1 §11.1.1: overflow clips the descendants whose containing block is the box or inside it).
    fn stack_clipped(&mut self, p: BoxId, b: BoxId, clip: Option<Rect>, alpha: f32) {
        let clipped = clip.filter(|_| {
            let bs = self.style(b);
            match self.style(p).position {
                Position::Fixed => bs.has_transform(),
                Position::Absolute => bs.position != Position::Static || bs.has_transform(),
                _ => true,
            }
        });
        if let Some(c) = clipped {
            self.out.items.push(Item::PushClip(c));
        }
        self.stack(p, alpha, false);
        if clipped.is_some() {
            self.out.items.push(Item::PopClip);
        }
    }

    fn clip_of(&self, b: BoxId) -> Option<Rect> {
        // The root's overflow, or the body's when the root has none, belongs to the viewport (CSS Overflow 3 §3.3):
        // it scrolls the page and clips nothing here.
        if let Some(root) = self.lay.root {
            let visible = |s: &ComputedStyle| s.overflow_x == Overflow::Visible && s.overflow_y == Overflow::Visible;
            if b == root
                || (visible(self.style(root))
                    && self.lay.boxes[root].children.first() == Some(&b)
                    && self.lay.boxes[b].kind == Kind::Block)
            {
                return None;
            }
        }
        let s = self.style(b);
        let clips = |o: Overflow| o != Overflow::Visible;
        if clips(s.overflow_x) || clips(s.overflow_y) {
            let f = &self.lay.boxes[b].frame;
            let mut r = f.padding_box();
            // A table's overflow clips its rows, not its captions, which sit beside it in the wrapper (CSS 2.1 §17.4).
            if self.lay.boxes[b].kind == Kind::Table {
                let (a, z) = self.lay.boxes[b].captions_h;
                r.y += a;
                r.h = (r.h - a - z).max(0.0);
            }
            // overflow: clip may reach past the padding box (overflow-clip-margin, CSS Overflow 4 §3.3).
            if s.overflow_x == Overflow::Clip || s.overflow_y == Overflow::Clip {
                let (bx, m) = s.clip_margin;
                let base = match bx {
                    1 => f.content,
                    2 => f.border_box(),
                    _ => r,
                };
                r = Rect { x: base.x - m, y: base.y - m, w: base.w + 2.0 * m, h: base.h + 2.0 * m };
            }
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
        let caps: &[BoxId] = if self.clip_of(b).is_some() { &[] } else { &bx.captions };
        let mut kids: Vec<BoxId> = caps.iter().chain(bx.children.iter()).copied().collect();
        if items {
            // Order-modified document order (stable: tree order among equals).
            kids.sort_by_key(|&k| self.style(k).order);
        }
        for k in kids {
            if self.lay.boxes[k].clamped {
                self.unclamped_positioned(k, positioned);
                continue;
            }
            if self.positioned(k) || (items && self.style(k).z_index.is_some()) {
                positioned.push(k);
            } else if self.is_float(k) {
                floats.push(k);
            } else if !items
                && (self.lay.boxes[k].kind == Kind::InlineBlock
                    || (self.lay.boxes[k].kind == Kind::Replaced && self.style(k).display.is_inline_level()))
            {
                // Painted with the inline content (flex and grid items are never in a line: they paint here).
            } else if self.style(k).opacity < 1.0 || self.style(k).has_transform() {
                positioned.push(k);
            } else if items {
                // A flex or grid item paints like an inline block, whole, in order-modified document order
                // (CSS Flexbox 1 §5.4, CSS Grid 1 §9): with the floats, which paint the same way, before any inline
                // content (a flex or grid container has none of its own).
                floats.push(k);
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
                // A positioned float stacks by its z-index, like the floats among the block children.
                Inline::Float(f) if self.positioned(*f) => positioned.push(*f),
                Inline::Float(f) => floats.push(*f),
                Inline::Abs(a) => positioned.push(*a),
                _ => {}
            }
        }
    }

    /// The positioned boxes inside a box hidden by line-clamp that stay shown (their containing block is not
    /// hidden: CSS Overflow 4 §4.3).
    fn unclamped_positioned(&self, b: BoxId, positioned: &mut Vec<BoxId>) {
        let bx = &self.lay.boxes[b];
        let abs = bx.inlines.iter().filter_map(|i| if let Inline::Abs(a) = i { Some(*a) } else { None });
        for k in bx.children.iter().copied().chain(abs) {
            if !self.lay.boxes[k].clamped && self.positioned(k) {
                if !positioned.contains(&k) {
                    positioned.push(k);
                }
            } else if self.lay.boxes[k].clamped {
                self.unclamped_positioned(k, positioned);
            }
        }
    }

    fn background(&mut self, b: BoxId, alpha: f32, canvas: bool) {
        let canvas = canvas || self.canvas_src == Some(b);
        let bx = &self.lay.boxes[b];
        let s = bx.style.clone();
        let mut r = bx.frame.border_box();
        let mut area = bx.frame.padding_box();
        // A table's background and borders surround its rows, not its captions.
        if bx.kind == Kind::Table {
            let (a, z) = bx.captions_h;
            for q in [&mut r, &mut area] {
                q.y += a;
                q.h = (q.h - a - z).max(0.0);
            }
        }
        if let Some(n) = bx.node {
            self.out.regions.push(Region { r, node: n });
        }
        // A row without cells has nothing to paint its background beneath (CSS 2.1 §17.5.1).
        if !s.visible || bx.kind == Kind::InlineBox || (bx.kind == Kind::TableRow && bx.children.is_empty()) {
            return;
        }
        let radii = radii_of(&s, r);
        if !canvas && s.background_color.a > 0.0 {
            let color = with_alpha(s.background_color, alpha);
            self.out.items.push(match radii {
                Some(radii) => Item::RRect { r, radii, hole: None, color },
                None => Item::Rect { r, color },
            });
        }
        if !canvas {
            // The positioning area is the padding box (CSS Backgrounds 3 §3.7).
            for (img, l) in layers(&s) {
                let radii = radii.unwrap_or([(0.0, 0.0); 4]);
                self.out.items.push(Item::Layer { r, radii, area: if l.fixed && self.transformed == 0 { viewport_of(self.lay) } else { area }, img, size: l.size, pos: l.position, rep: l.repeat, alpha, fixed: l.fixed && self.transformed == 0 });
            }
        }
        // A table's column group and column backgrounds, under its rows (CSS 2.1 §17.5.1, layers 2 and 3), behind
        // each cell of the column.
        let painted = |s: &Option<Rc<ComputedStyle>>| s.as_ref().is_some_and(|s| s.background_color.a > 0.0 || s.has_background_image());
        if bx.kind == Kind::Table && bx.col_styles.iter().any(|(c, g)| painted(c) || painted(g)) {
            let cols = bx.col_styles.clone();
            let rows = bx.children.clone();
            // A column's area (for its images): its cells' horizontal extent, over all the rows; a column group's
            // spans its columns.
            let mut span: Vec<Option<(f32, f32)>> = alloc::vec![None; cols.len()];
            for &row in &rows {
                for &cell in &self.lay.boxes[row].children {
                    let cb = &self.lay.boxes[cell];
                    let (c, r) = (cb.col as usize, cb.frame.border_box());
                    if cb.colspan <= 1 && c < span.len() {
                        span[c] = Some(span[c].map_or((r.x, r.right()), |(a, z)| (a.min(r.x), z.max(r.right()))));
                    }
                }
            }
            let (top, bottom) = match (rows.first(), rows.last()) {
                (Some(&a), Some(&z)) => (self.lay.boxes[a].frame.border_box().y, self.lay.boxes[z].frame.border_box().bottom()),
                _ => (0.0, 0.0),
            };
            let area_of = |c: usize, group: bool| -> Option<Rect> {
                let same = |k: usize| if group { cols[k].1.as_ref().zip(cols[c].1.as_ref()).is_some_and(|(a, b)| Rc::ptr_eq(a, b)) } else { k == c };
                let (a, z) = (0..cols.len()).filter(|&k| same(k)).filter_map(|k| span[k]).fold(None, |acc: Option<(f32, f32)>, (a, z)| Some(acc.map_or((a, z), |(x, y)| (x.min(a), y.max(z)))))?;
                Some(Rect { x: a, y: top, w: z - a, h: bottom - top })
            };
            for &row in &rows {
                for &cell in &self.lay.boxes[row].children.clone() {
                    let cb = &self.lay.boxes[cell];
                    let c = cb.col as usize;
                    let Some((col, group)) = cols.get(c) else { continue };
                    let cr = cb.frame.border_box();
                    for (st, is_group) in [(group, true), (col, false)] {
                        let Some(st) = st else { continue };
                        if !st.visible {
                            continue;
                        }
                        if st.background_color.a > 0.0 {
                            self.out.items.push(Item::Rect { r: cr, color: with_alpha(st.background_color, alpha) });
                        }
                        let Some(area) = area_of(c, is_group) else { continue };
                        for (img, l) in layers(st) {
                            self.out.items.push(Item::Layer { r: cr, radii: [(0.0, 0.0); 4], area: if l.fixed && self.transformed == 0 { viewport_of(self.lay) } else { area }, img, size: l.size, pos: l.position, rep: l.repeat, alpha, fixed: l.fixed && self.transformed == 0 });
                        }
                    }
                }
            }
        }
        // The row groups' backgrounds, over the columns' and under the rows' (layer 4): the color and images over
        // each row of a group, the images placed in the group's whole area.
        if bx.kind == Kind::Table {
            let rows = bx.children.clone();
            let mut i = 0;
            while i < rows.len() {
                let Some(g) = self.lay.boxes[rows[i]].group.clone() else {
                    i += 1;
                    continue;
                };
                let mut j = i + 1;
                while j < rows.len() && self.lay.boxes[rows[j]].group.as_ref().is_some_and(|h| Rc::ptr_eq(h, &g)) {
                    j += 1;
                }
                if g.visible {
                    let first = self.lay.boxes[rows[i]].frame.border_box();
                    let last = self.lay.boxes[rows[j - 1]].frame.border_box();
                    let area = Rect { x: first.x, y: first.y, w: first.w, h: last.bottom() - first.y };
                    // Drawn row by row: not in the spacing between the rows.
                    for &row in &rows[i..j] {
                        let r = self.lay.boxes[row].frame.border_box();
                        if g.background_color.a > 0.0 {
                            self.out.items.push(Item::Rect { r, color: with_alpha(g.background_color, alpha) });
                        }
                        for (img, l) in layers(&g) {
                            self.out.items.push(Item::Layer { r, radii: [(0.0, 0.0); 4], area: if l.fixed && self.transformed == 0 { viewport_of(self.lay) } else { area }, img, size: l.size, pos: l.position, rep: l.repeat, alpha, fixed: l.fixed && self.transformed == 0 });
                        }
                    }
                }
                i = j;
            }
        }
        let collapsed_part = s.border_collapse && matches!(bx.kind, Kind::Table | Kind::TableRow);
        if let Some(cb) = bx.collapsed.clone() {
            self.collapsed_borders(r, &cb, alpha);
        } else if collapsed_part {
            // A table / row with collapsed borders: its borders are drawn by the cells.
        } else if bx.kind == Kind::TableRow {
            // Rows have no borders with separated borders (CSS 2.1 §17.6.1).
        } else if let Some(radii) = radii
            && self.rounded_border(r, &s, radii, alpha)
        {
            // Drawn as one ring.
        } else {
            self.borders(r, &s, [true, true, true, true], alpha);
        }
        if bx.kind == Kind::Replaced {
            if let Some(n) = bx.node {
                self.out.items.push(Item::Image { node: n, r: bx.frame.content, svg: bx.svg.clone() });
            } else if let Some(u) = bx.url.clone() {
                // An image of generated content: drawn as one picture filling its content box.
                let c = bx.frame.content;
                let size = crate::style::BgSize::Lens(Some(Lp::Px(c.w)), Some(Lp::Px(c.h)));
                let rep = (Repeat::NoRepeat, Repeat::NoRepeat);
                self.out.items.push(Item::Layer { r: c, radii: [(0.0, 0.0); 4], area: c, img: LayerImg::Url(u), size, pos: (Lp::ZERO, Lp::ZERO), rep, alpha, fixed: false });
            }
        }
    }

    /// A cell's collapsed borders, each centred on the grid line through the cell's border box edge (the vertical
    /// ones over the corners).
    fn collapsed_borders(&mut self, r: Rect, cb: &[crate::layout::CBorder; 4], alpha: f32) {
        let (t, rt, b, l) = (cb[0].width, cb[1].width, cb[2].width, cb[3].width);
        let rects = [
            Rect { x: r.x, y: r.y - t / 2.0, w: r.w, h: t },
            Rect { x: r.right() - rt / 2.0, y: r.y - t / 2.0, w: rt, h: r.h + (t + b) / 2.0 },
            Rect { x: r.x, y: r.bottom() - b / 2.0, w: r.w, h: b },
            Rect { x: r.x - l / 2.0, y: r.y - t / 2.0, w: l, h: r.h + (t + b) / 2.0 },
        ];
        for side in 0..4 {
            let e = &cb[side];
            if e.width <= 0.0 {
                continue;
            }
            let mut st = (*e.src).clone();
            st.border_style = [BorderStyle::None; 4];
            st.border_style[side] = e.style;
            st.border_width = [0.0; 4];
            st.border_width[side] = e.width;
            st.border_color[side] = e.color;
            let mut sides = [false; 4];
            sides[side] = true;
            self.borders(rects[side], &st, sides, alpha);
        }
    }

    /// A rounded border as one ring, when all its visible sides are solid and of one color; false otherwise.
    fn rounded_border(&mut self, r: Rect, s: &ComputedStyle, radii: Radii, alpha: f32) -> bool {
        let w = s.border_width;
        let shown: Vec<usize> = (0..4).filter(|&k| w[k] > 0.0 && !matches!(s.border_style[k], BorderStyle::None | BorderStyle::Hidden)).collect();
        if shown.is_empty() {
            return true;
        }
        let c0 = resolve(s.border_color[shown[0]], s);
        if !shown.iter().all(|&k| s.border_style[k] == BorderStyle::Solid && resolve(s.border_color[k], s) == c0) {
            return false;
        }
        let w = [0, 1, 2, 3].map(|k| if shown.contains(&k) { w[k] } else { 0.0 });
        let inner = Rect { x: r.x + w[3], y: r.y + w[0], w: (r.w - w[1] - w[3]).max(0.0), h: (r.h - w[0] - w[2]).max(0.0) };
        self.out.items.push(Item::RRect { r, radii, hole: Some((inner, inner_radii(radii, w))), color: with_alpha(c0, alpha) });
        true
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
        let first_line = self.lay.boxes[b].first_line.clone();
        let lines = &self.lay.boxes[b].lines;
        for li in 0..lines.len() {
            // Inline boxes' backgrounds first, then the text and atomic boxes over them.
            let n = self.lay.boxes[b].lines[li].pieces.len();
            // (Outer boxes under the ones inside them: the boxes are numbered in tree order.)
            let mut spans: Vec<usize> = (0..n).filter(|&i| matches!(self.lay.boxes[b].lines[li].pieces[i], Piece::Span { .. })).collect();
            spans.sort_by_key(|&i| if let Piece::Span { bx, .. } = self.lay.boxes[b].lines[li].pieces[i] { bx } else { 0 });
            let order: Vec<usize> = spans.into_iter().chain((0..n).filter(|&i| !matches!(self.lay.boxes[b].lines[li].pieces[i], Piece::Span { .. }))).collect();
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
                            // On the first line, text that takes its color from the element takes the ::first-line one.
                            let c = match &first_line {
                                Some((fl, owner)) if li == 0 && s.color == owner.color => fl.color,
                                _ => s.color,
                            };
                            let color = with_alpha(c, alpha);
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
    /// A background picture by its URL (as written in the style sheet), once loaded.
    /// In both, a pixel is 0xTTRRGGBB: TT = 255 - alpha (0 = opaque), the color not premultiplied.
    fn url_picture(&self, _url: &str) -> Option<(&[u32], usize, usize)> {
        None
    }
    /// A background picture that is an SVG document: drawn at the size its tile gets.
    fn url_vector(&self, _url: &str) -> Option<&crate::svg::Svg> {
        None
    }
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

/// A channel 0..=255 (a float, from the color functions) as a byte, rounded.
fn byte(v: f64) -> u32 {
    (v.clamp(0.0, 255.0) + 0.5) as u32
}

fn blend(dst: u32, c: Rgba, cover: u32) -> u32 {
    // cover: 0..=255 (coverage × alpha).
    let (r, g, b) = (byte(c.r), byte(c.g), byte(c.b));
    if cover >= 255 {
        return r << 16 | g << 8 | b;
    }
    let k = cover;
    let mix = |d: u32, s: u32| (s * k + d * (255 - k) + 127) / 255;
    let (dr, dg, db) = (dst >> 16 & 0xFF, dst >> 8 & 0xFF, dst & 0xFF);
    mix(dr, r) << 16 | mix(dg, g) << 8 | mix(db, b)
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
            Item::Image { node, r, svg } => {
                // An inline <svg> is drawn at its box's size.
                let drawn = svg.as_ref().map(|s| {
                    let (w, h) = (((r.w + 0.5) as usize).clamp(1, 4096), ((r.h + 0.5) as usize).clamp(1, 4096));
                    (s.render(w, h), w, h)
                });
                let Some((px, pw, ph)) = drawn.as_ref().map(|d| (d.0.as_slice(), d.1, d.2)).or_else(|| images.picture(*node)) else { continue };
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
                        let v = px[sy * pw + sx];
                        let tr = v >> 24;
                        let i = y * t.stride + x;
                        t.pixels[i] = if tr == 0 {
                            v & 0x00FF_FFFF
                        } else {
                            let c = Rgba { r: (v >> 16 & 0xFF) as f64, g: (v >> 8 & 0xFF) as f64, b: (v & 0xFF) as f64, a: 1.0 };
                            blend(t.pixels[i], c, 255 - tr)
                        };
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
            Item::RRect { r, radii, hole, color } => fill_rrect(t, clip, *r, radii, hole.as_ref(), &|_, _| *color),
            Item::Layer { r, radii, area, img, size, pos, rep, alpha, fixed } => {
                let moved = Rect { x: area.x + t.scroll_x, y: area.y + t.scroll_y, ..*area };
                let area = if *fixed { &moved } else { area };
                let (pic, vector) = match img {
                    LayerImg::Url(u) => match images.url_picture(u) {
                        Some(p) if p.1 > 0 && p.2 > 0 => (Some(p), None),
                        _ => match images.url_vector(u) {
                            Some(v) => (None, Some(v)),
                            None => continue,
                        },
                    },
                    LayerImg::Gradient(_) => (None, None),
                };
                let natural = match (pic, vector) {
                    (Some(p), _) => (Some(p.1 as f32), Some(p.2 as f32), Some(p.1 as f32 / p.2 as f32)),
                    (None, Some(v)) => v.natural(),
                    _ => (None, None, None),
                };
                let (tw, th) = tile_size(*size, *area, natural, *rep);
                if tw <= 0.0 || th <= 0.0 {
                    continue;
                }
                // A vector picture is drawn once at the tile's size.
                let drawn = vector.map(|v| {
                    let (pw, ph) = ((tw + 0.5) as usize, (th + 0.5) as usize);
                    (v.render(pw.clamp(1, 4096), ph.clamp(1, 4096)), pw.clamp(1, 4096), ph.clamp(1, 4096))
                });
                let pic = pic.or(drawn.as_ref().map(|d| (d.0.as_slice(), d.1, d.2)));
                let (ox, oy) = (area.x + pos.0.resolve(area.w - tw), area.y + pos.1.resolve(area.h - th));
                let (area, rep, a) = (*area, *rep, *alpha);
                let grad = match img {
                    LayerImg::Gradient(g) => Some(gradient_fn(g, Rect { x: 0.0, y: 0.0, w: tw, h: th })),
                    LayerImg::Url(_) => None,
                };
                fill_rrect(t, clip, *r, radii, None, &|x, y| {
                    let (Some(lx), Some(ly)) = (tile_local(x, rep.0, area.x, area.w, ox, tw), tile_local(y, rep.1, area.y, area.h, oy, th)) else {
                        return Rgba::TRANSPARENT;
                    };
                    match (&grad, pic) {
                        (Some(f), _) => with_alpha(f(lx, ly), a),
                        (None, Some((px, pw, ph))) => {
                            let sx = ((lx / tw * pw as f32) as usize).min(pw - 1);
                            let sy = ((ly / th * ph as f32) as usize).min(ph - 1);
                            let v = px[sy * pw + sx];
                            let op = (255 - (v >> 24)) as f64 / 255.0;
                            Rgba { r: (v >> 16 & 0xFF) as f64, g: (v >> 8 & 0xFF) as f64, b: (v & 0xFF) as f64, a: a as f64 * op }
                        }
                        _ => Rgba::TRANSPARENT,
                    }
                });
            }
        }
    }
}

/// The size of one background tile (CSS Backgrounds 3 §3.9, `round` §3.4; CSS Images 3 §5.3 for pictures that lack
/// some natural dimension): `natural` is the picture's own width, height and ratio (all None for a gradient,
/// which takes the positioning area's size).
fn tile_size(size: crate::style::BgSize, area: Rect, natural: (Option<f32>, Option<f32>, Option<f32>), rep: (Repeat, Repeat)) -> (f32, f32) {
    use crate::style::BgSize;
    let (nw, nh, ratio) = natural;
    let ratio = ratio.filter(|r| *r > 0.0 && r.is_finite());
    // The largest size of that ratio inside the area (contain) or covering it (cover).
    let fit = |cover: bool| match ratio {
        Some(r) => {
            let by_w = (area.w, area.w / r);
            let by_h = (area.h * r, area.h);
            if (by_w.1 <= area.h) != cover { by_w } else { by_h }
        }
        None => (area.w, area.h),
    };
    let (mut w, mut h, auto_w, auto_h) = match size {
        BgSize::Cover => {
            let (w, h) = fit(true);
            (w, h, false, false)
        }
        BgSize::Contain => {
            let (w, h) = fit(false);
            (w, h, false, false)
        }
        BgSize::Lens(a, b) => match (a.map(|v| v.resolve(area.w)), b.map(|v| v.resolve(area.h))) {
            (Some(w), Some(h)) => (w, h, false, false),
            (Some(w), None) => (w, ratio.map(|r| w / r).or(nh).unwrap_or(area.h), false, true),
            (None, Some(h)) => (ratio.map(|r| h * r).or(nw).unwrap_or(area.w), h, true, false),
            (None, None) => {
                let (w, h) = match (nw, nh) {
                    (Some(w), Some(h)) => (w, h),
                    (Some(w), None) => (w, ratio.map(|r| w / r).unwrap_or(area.h)),
                    (None, Some(h)) => (ratio.map(|r| h * r).unwrap_or(area.w), h),
                    (None, None) => fit(false),
                };
                (w, h, true, true)
            }
        },
    };
    // round: as many whole tiles as fit best; an automatic other side keeps the ratio.
    let round = |len: f32, t: f32| {
        if t <= 0.0 {
            return t;
        }
        let n = ((len / t) + 0.5) as i32;
        len / n.max(1) as f32
    };
    if rep.0 == Repeat::Round {
        let nw2 = round(area.w, w);
        if auto_h && rep.1 != Repeat::Round && w > 0.0 {
            h *= nw2 / w;
        }
        w = nw2;
    }
    if rep.1 == Repeat::Round {
        let nh2 = round(area.h, h);
        if auto_w && rep.0 != Repeat::Round && h > 0.0 {
            w *= nh2 / h;
        }
        h = nh2;
    }
    (w, h)
}

/// The coordinate inside its tile of page coordinate `v` on one axis (None between or outside the tiles):
/// the area starts at `a0` with length `alen`, a tile of length `t` sits at `o`.
fn tile_local(v: f32, mode: Repeat, a0: f32, alen: f32, o: f32, t: f32) -> Option<f32> {
    let wrap = |d: f32, len: f32| d - crate::font::raster::libm_floor(d / len) as f32 * len;
    match mode {
        Repeat::Repeat | Repeat::Round => Some(wrap(v - o, t)),
        Repeat::NoRepeat => {
            let d = v - o;
            (0.0..t).contains(&d).then_some(d)
        }
        Repeat::Space => {
            let n = crate::font::raster::libm_floor(alen / t + 1e-4);
            if n < 2 {
                let d = v - o;
                return (n == 1 && (0.0..t).contains(&d)).then_some(d);
            }
            let period = t + (alen - n as f32 * t) / (n - 1) as f32;
            let d = v - a0;
            let k = crate::font::raster::libm_floor(d / period);
            if k < 0 || k >= n {
                return None;
            }
            let w = d - k as f32 * period;
            (w < t).then_some(w)
        }
    }
}

/// The paint of a gradient over `area`: a function of the page point (CSS Images 3 §3.1–3.4; stops fixed up as in
/// §3.5.3, colors mixed premultiplied in sRGB).
fn gradient_fn(g: &crate::style::CGradient, area: Rect) -> impl Fn(f32, f32) -> Rgba + '_ {
    use crate::css::gradient::{LinDir, RSize, Shape};
    let sqrt = crate::font::raster::libm_sqrt;
    let (w, h) = (area.w.max(0.0), area.h.max(0.0));
    // The geometry: t (in pixels along the gradient line / ray) of a point, and the line's length.
    enum Geo {
        Lin { cx: f32, cy: f32, dx: f32, dy: f32, len: f32 },
        Rad { cx: f32, cy: f32, rx: f32, ry: f32 },
    }
    let geo = match &g.shape {
        Shape::Linear(d) => {
            let (dx, dy) = match *d {
                LinDir::Angle(a) => {
                    let (s, c) = crate::css::calc::sin_cos(a);
                    (s, -c)
                }
                LinDir::Corner(sx, sy) => {
                    let n = sqrt(w * w + h * h).max(1e-6);
                    (sx * h / n, sy * w / n)
                }
            };
            let len = (w * dx).abs() + (h * dy).abs();
            Geo::Lin { cx: area.x + w / 2.0, cy: area.y + h / 2.0, dx, dy, len }
        }
        Shape::Radial { circle, size, at } => {
            let (cx, cy) = (at.0.resolve(w), at.1.resolve(h));
            let (l, r, t, b) = (cx.abs(), (w - cx).abs(), cy.abs(), (h - cy).abs());
            let (near_x, far_x, near_y, far_y) = (l.min(r), l.max(r), t.min(b), t.max(b));
            let (rx, ry) = match (size, *circle) {
                (RSize::Explicit(a, b), _) => (a.resolve(w), b.resolve(h)),
                (RSize::ClosestSide, true) => (near_x.min(near_y), near_x.min(near_y)),
                (RSize::FarthestSide, true) => (far_x.max(far_y), far_x.max(far_y)),
                (RSize::ClosestCorner, true) => {
                    let d = sqrt(near_x * near_x + near_y * near_y);
                    (d, d)
                }
                (RSize::FarthestCorner, true) => {
                    let d = sqrt(far_x * far_x + far_y * far_y);
                    (d, d)
                }
                (RSize::ClosestSide, false) => (near_x, near_y),
                (RSize::FarthestSide, false) => (far_x, far_y),
                (RSize::ClosestCorner, false) => (near_x * core::f32::consts::SQRT_2, near_y * core::f32::consts::SQRT_2),
                (RSize::FarthestCorner, false) => (far_x * core::f32::consts::SQRT_2, far_y * core::f32::consts::SQRT_2),
            };
            Geo::Rad { cx: area.x + cx, cy: area.y + cy, rx, ry }
        }
    };
    let line = match geo {
        Geo::Lin { len, .. } => len,
        Geo::Rad { rx, .. } => rx,
    };
    // Stop positions in pixels, fixed up: first 0, last the line's end, never decreasing, gaps evenly spread.
    let n = g.stops.len();
    let mut pos: Vec<Option<f32>> = g.stops.iter().map(|s| s.1.map(|p| p.resolve(line))).collect();
    if n > 0 {
        if pos[0].is_none() {
            pos[0] = Some(0.0);
        }
        if pos[n - 1].is_none() {
            pos[n - 1] = Some(line);
        }
    }
    let mut maxp = f32::NEG_INFINITY;
    for p in pos.iter_mut().flatten() {
        maxp = maxp.max(*p);
        *p = maxp;
    }
    let mut i = 0;
    while i < n {
        if pos[i].is_none() {
            let a = i - 1;
            let mut z = i;
            while pos[z].is_none() {
                z += 1;
            }
            let (pa, pz) = (pos[a].unwrap_or(0.0), pos[z].unwrap_or(0.0));
            for (k, p) in pos.iter_mut().enumerate().take(z).skip(i) {
                *p = Some(pa + (pz - pa) * (k - a) as f32 / (z - a) as f32);
            }
            i = z;
        }
        i += 1;
    }
    let stops: Vec<(f32, Rgba)> = pos.into_iter().zip(g.stops.iter()).map(|(p, s)| (p.unwrap_or(0.0), s.0)).collect();
    let repeating = g.repeating;
    move |x: f32, y: f32| -> Rgba {
        let Some(&(first, c0)) = stops.first() else { return Rgba::TRANSPARENT };
        let (last, cl) = stops[stops.len() - 1];
        let mut t = match geo {
            Geo::Lin { cx, cy, dx, dy, len } => (x - cx) * dx + (y - cy) * dy + len / 2.0,
            Geo::Rad { cx, cy, rx, ry } => {
                if rx <= 0.0 || ry <= 0.0 {
                    return cl;
                }
                let (u, v) = ((x - cx) / rx, (y - cy) / ry);
                sqrt(u * u + v * v) * rx
            }
        };
        if repeating {
            let period = last - first;
            if period <= 1e-6 {
                return cl;
            }
            let d = t - first;
            t = first + d - crate::font::raster::libm_floor(d / period) as f32 * period;
        }
        if t <= first {
            return c0;
        }
        if t >= last {
            return cl;
        }
        let k = stops.iter().position(|s| s.0 > t).unwrap_or(stops.len() - 1);
        let (pa, ca) = stops[k - 1];
        let (pb, cb) = stops[k];
        let f = if pb > pa { ((t - pa) / (pb - pa)) as f64 } else { 1.0 };
        // Premultiplied mixing.
        let a = ca.a + (cb.a - ca.a) * f;
        if a <= 0.0 {
            return Rgba::TRANSPARENT;
        }
        let mix = |p: f64, q: f64| (p * ca.a + (q * cb.a - p * ca.a) * f) / a;
        Rgba { r: mix(ca.r, cb.r), g: mix(ca.g, cb.g), b: mix(ca.b, cb.b), a }
    }
}

/// The horizontal span of a rounded rectangle at height `y` (None above or below it).
fn rrect_span(r: Rect, k: &Radii, y: f32) -> Option<(f32, f32)> {
    if y < r.y || y >= r.bottom() {
        return None;
    }
    let sqrt = crate::font::raster::libm_sqrt;
    // How far a corner of radii (rx, ry) pulls the edge in at distance d (0..ry) from the corner's straight part.
    let pull = |(rx, ry): (f32, f32), d: f32| if rx <= 0.0 || ry <= 0.0 || d <= 0.0 { 0.0 } else { let t = (d / ry).min(1.0); rx * (1.0 - sqrt(1.0 - t * t)) };
    let top = |c: (f32, f32)| r.y + c.1 - y;
    let bottom = |c: (f32, f32)| y - (r.bottom() - c.1);
    let xl = r.x + pull(k[0], top(k[0])).max(pull(k[3], bottom(k[3])));
    let xr = r.right() - pull(k[1], top(k[1])).max(pull(k[2], bottom(k[2])));
    (xr > xl).then_some((xl, xr))
}

/// Fills a rounded rectangle (minus `hole`), with smooth edges: 4 samples down each pixel row, exact coverage across.
/// `color` gives the paint at a page point.
fn fill_rrect(t: &mut Target, clip: (i32, i32, i32, i32), r: Rect, radii: &Radii, hole: Option<&(Rect, Radii)>, color: &dyn Fn(f32, f32) -> Rgba) {
    // Edges snapped to whole pixels, as the plain rectangles are (the corners stay smooth).
    let snap = |r: Rect| {
        let (x0, y0) = (floor(r.x - t.scroll_x + 0.5) as f32, floor(r.y - t.scroll_y + 0.5) as f32);
        let (x1, y1) = (floor(r.right() - t.scroll_x + 0.5) as f32, floor(r.bottom() - t.scroll_y + 0.5) as f32);
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    };
    let r = snap(r);
    let hole = hole.map(|(h, k)| (snap(*h), *k));
    let x0 = floor(r.x).max(clip.0);
    let x1 = (floor(r.right()) + 1).min(clip.2);
    let y0 = floor(r.y).max(clip.1);
    let y1 = (floor(r.bottom()) + 1).min(clip.3);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let mut cov = alloc::vec![0.0f32; (x1 - x0) as usize];
    let add = |a: f32, b: f32, sign: f32, cov: &mut [f32]| {
        let (a, b) = (a.max(x0 as f32), b.min(x1 as f32));
        if b <= a {
            return;
        }
        let (ia, ib) = (floor(a), floor(b));
        for px in ia..=ib.min(x1 - 1) {
            let lo = a.max(px as f32);
            let hi = b.min(px as f32 + 1.0);
            if hi > lo {
                cov[(px - x0) as usize] += sign * (hi - lo);
            }
        }
    };
    for y in y0..y1 {
        cov.iter_mut().for_each(|c| *c = 0.0);
        for sub in 0..4 {
            let sy = y as f32 + (sub as f32 + 0.5) / 4.0;
            if let Some((a, b)) = rrect_span(r, radii, sy) {
                add(a, b, 0.25, &mut cov);
                if let Some((h, k)) = &hole
                    && let Some((ha, hb)) = rrect_span(*h, k, sy)
                {
                    let (ha, hb) = (ha.max(a), hb.min(b));
                    if hb > ha {
                        add(ha, hb, -0.25, &mut cov);
                    }
                }
            }
        }
        let row = y as usize * t.stride;
        let py = y as f32 + 0.5 + t.scroll_y;
        for (i, c) in cov.iter().enumerate() {
            if *c > 0.001 {
                let col = color((x0 + i as i32) as f32 + 0.5 + t.scroll_x, py);
                let k = (c.min(1.0) * col.a as f32 * 255.0 + 0.5) as u32;
                if k == 0 {
                    continue;
                }
                let p = &mut t.pixels[row + x0 as usize + i];
                *p = blend(*p, col, k);
            }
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
