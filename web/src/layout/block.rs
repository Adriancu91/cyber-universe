//! Block formatting contexts (CSS 2.1 §9.4.1, §9.5, §10.3, §10.6, §8.3.1): widths, auto heights,
//! margin collapsing (with a "pending margin" that resolves when content is placed), clearance and floats.

use super::{BoxId, Fonts, Frame, Inline, Kind, LBox, Piece, Rect, intrinsic, table};
use crate::style::{ComputedStyle, Display, Float, Lp, Overflow, Position};
use alloc::{string::String, vec::Vec};

pub struct Cx<'a> {
    pub fonts: &'a dyn Fonts,
    pub boxes: &'a mut Vec<LBox>,
    pub viewport: (f32, f32),
    /// Absolutely positioned boxes met during the flow, laid out at the end.
    pub abs: Vec<AbsPending>,
    /// Intrinsic widths already computed (see `intrinsic`).
    pub widths: alloc::collections::BTreeMap<BoxId, (f32, f32)>,
    /// The root element's box: it starts a block formatting context, so its margins never collapse with its
    /// children's (CSS 2.1 §8.3.1, §9.4.1).
    pub doc_root: Option<BoxId>,
    /// While intrinsic widths are measured: the definite content height of the box being measured, against which
    /// its replaced children resolve percentage heights (CSS Sizing 3 §5.2.1).
    pub icb_h: Option<f32>,
    /// What grids hand to their subgrids (see `grid`).
    pub grid_sub: super::grid::SubState,
    /// Inside a `line-clamp` container: its lines are not balanced (the clamp keeps the first ones as they are).
    pub clamping: bool,
    /// `line-clamp: <n>` on the block whose own lines are being laid out: balancing then evens out the first n.
    pub clamp_n: Option<usize>,
    /// The height a box's intrinsic widths see as definite though its own height is auto: an absolutely positioned
    /// box's height between top and bottom.
    pub given_h: Option<(BoxId, f32)>,
    /// A grid's row sizes from its first pass, for its items' percentage heights when its columns are sized again
    /// (CSS Grid 2 §12.1 step 3).
    pub grid_rows_hint: Option<(BoxId, alloc::vec::Vec<f32>, f32)>,
    /// The document is in quirks mode: a percentage height sees through auto-height blocks (Quirks §3.5).
    pub quirks: bool,
    /// Set by a block for the child it lays out next: whether its top / bottom edge has no border or padding (the
    /// child's margins there count as 0 for `height: stretch`). Read and cleared by that child.
    pub stretch_open: (bool, bool),
}

/// An absolutely positioned box waiting for the normal flow to end.
#[derive(Clone, Copy, Debug)]
pub struct AbsPending {
    pub bx: BoxId,
    /// Its static position, relative to the content box of `origin` (None: the page).
    pub origin: Option<BoxId>,
    pub sx: f32,
    pub sy: f32,
    /// The width of the static position's block when its direction is right to left (the static position is then its
    /// right edge, `sx` + this; CSS 2.1 §10.3.7).
    pub rtl_w: Option<f32>,
    /// The containing block: the nearest positioned ancestor's box (None: the viewport).
    pub cb: Option<BoxId>,
    /// A grid container's child whose containing block is that grid: its area's edges (left, top, right, bottom),
    /// relative to the grid's content box; None for an edge that stays on the padding edge (Grid §9.1).
    pub area: Option<[Option<f32>; 4]>,
    /// A grid child's self-alignment for an axis whose insets are both auto (CSS Align 3 §6.1, Grid §9): in its
    /// area (with `area`), else in the padding box of `origin` (the grid); the share of the free space before it,
    /// horizontally and vertically (0 start, 0.5 center, 1 end), and whether it is `safe` (an overflowing box goes
    /// to the start).
    pub align: Option<((f32, bool), (f32, bool))>,
}

/// Collapsing margins: the largest positive and the most negative.
#[derive(Clone, Copy, Debug, Default)]
pub struct Margin {
    pos: f32,
    neg: f32,
}

impl Margin {
    pub fn add(&mut self, m: f32) {
        if m >= 0.0 {
            self.pos = self.pos.max(m);
        } else {
            self.neg = self.neg.min(m);
        }
    }
    pub fn value(&self) -> f32 {
        self.pos + self.neg
    }
}

/// The floats of one block formatting context (their margin boxes, in the context's coordinates).
#[derive(Default, Clone)]
pub struct Floats {
    pub items: Vec<(Rect, bool)>,
}

impl Floats {
    /// The free band [x0, x1) for content between y and y + h.
    pub fn band(&self, y: f32, h: f32, mut x0: f32, mut x1: f32) -> (f32, f32) {
        let h = h.max(0.01);
        for (r, left) in &self.items {
            if r.y < y + h && r.bottom() > y && r.w > 0.0 {
                if *left {
                    x0 = x0.max(r.right());
                } else {
                    x1 = x1.min(r.x);
                }
            }
        }
        (x0, x1)
    }

    /// Where a float of margin box w × h goes: as high as possible from `y`, beside the earlier floats.
    pub fn place(&mut self, w: f32, h: f32, left: bool, mut y: f32, x0: f32, x1: f32) -> (f32, f32) {
        // Not above an earlier float's top (CSS 2.1 §9.5.1 rule 5).
        for (r, _) in &self.items {
            y = y.max(r.y);
        }
        loop {
            let (a, b) = self.band(y, h, x0, x1);
            let fits = b - a >= w - 0.01;
            // (A float on the same side outside the containing block still counts: rule 7.)
            let nothing_beside = (a - x0).abs() < 0.01
                && (b - x1).abs() < 0.01
                && !self.items.iter().any(|(r, l)| {
                    *l == left && r.w > 0.0 && r.y < y + h.max(0.01) && r.bottom() > y && if left { r.right() <= x0 + 0.01 } else { r.x >= x1 - 0.01 }
                });
            if fits || nothing_beside {
                let x = if left { a } else { b - w };
                self.items.push((Rect { x, y, w, h }, left));
                return (x, y);
            }
            // Move down to the next float bottom.
            let next = self.items.iter().filter(|(r, _)| r.bottom() > y && r.y < y + h.max(0.01)).map(|(r, _)| r.bottom()).fold(f32::MAX, f32::min);
            if next == f32::MAX {
                let x = if left { a } else { b - w };
                self.items.push((Rect { x, y, w, h }, left));
                return (x, y);
            }
            y = next;
        }
    }

    pub fn clear(&self, left: bool, right: bool) -> f32 {
        self.items.iter().filter(|(_, l)| (*l && left) || (!*l && right)).map(|(r, _)| r.bottom()).fold(f32::MIN, f32::max)
    }

    pub fn bottom(&self) -> f32 {
        self.items.iter().map(|(r, _)| r.bottom()).fold(0.0, f32::max)
    }
}

/// The state of a block formatting context while its in-flow boxes are placed.
#[derive(Clone)]
pub struct Flow {
    pub floats: Floats,
    /// Where the next content goes (before the pending margin).
    pub y: f32,
    pub pending: Margin,
    /// The pending margin joins a top margin with clearance: it does not collapse through the parent's bottom.
    pub cleared: bool,
    /// A container with `margin-trim: block-start` has no content yet: the margins adjoining its start are trimmed.
    pub trim_start: bool,
    /// Boxes whose top is not known yet: their top margins collapsed into `pending`.
    pub awaiting: Vec<BoxId>,
    /// The nearest positioned ancestor (the containing block for absolute boxes).
    pub positioned: Option<BoxId>,
    /// The formatting root these coordinates belong to.
    pub origin: Option<BoxId>,
}

impl Flow {
    pub fn new(origin: Option<BoxId>, positioned: Option<BoxId>) -> Flow {
        Flow { floats: Floats::default(), y: 0.0, pending: Margin::default(), cleared: false, trim_start: false, awaiting: Vec::new(), positioned, origin }
    }

    /// Places the pending margin: content starts here. Returns the new y.
    pub fn resolve(&mut self, boxes: &mut [LBox]) -> f32 {
        let y = self.y + self.pending.value();
        for b in self.awaiting.drain(..) {
            boxes[b].frame.content.y = y;
        }
        self.y = y;
        self.pending = Margin::default();
        self.cleared = false;
        self.trim_start = false;
        y
    }
}

pub fn lp(v: Lp, base: f32) -> f32 {
    v.resolve(base)
}

/// The used padding and border widths.
pub fn edges(s: &ComputedStyle, cb_w: f32) -> (super::Edges, super::Edges) {
    // A table with collapsed borders has no padding, and half of its border (the other half is the cells'; CSS 2.1
    // §17.6.2).
    if s.border_collapse && matches!(s.display, Display::Table | Display::InlineTable) {
        let bw = |i: usize| if matches!(s.border_style[i], crate::style::BorderStyle::None | crate::style::BorderStyle::Hidden) { 0.0 } else { s.border_width[i] / 2.0 };
        return (super::Edges::default(), super::Edges { top: bw(0), right: bw(1), bottom: bw(2), left: bw(3) });
    }
    let p = super::Edges { top: lp(s.padding[0], cb_w), right: lp(s.padding[1], cb_w), bottom: lp(s.padding[2], cb_w), left: lp(s.padding[3], cb_w) };
    // A side whose style is none / hidden has no border (styles made by layout itself skip the cascade's fix-up).
    let bw = |i: usize| if matches!(s.border_style[i], crate::style::BorderStyle::None | crate::style::BorderStyle::Hidden) { 0.0 } else { s.border_width[i] };
    let b = super::Edges { top: bw(0), right: bw(1), bottom: bw(2), left: bw(3) };
    (p, b)
}

/// True when the box starts a new block formatting context (CSS 2.1 §9.4.1).
pub fn is_formatting_root(cx: &Cx, id: BoxId) -> bool {
    let b = &cx.boxes[id];
    let s = &b.style;
    // The body's overflow belongs to the viewport when the root has none (CSS Overflow 3 §3.3).
    let to_viewport = || {
        cx.doc_root.is_some_and(|r| {
            let rs = &cx.boxes[r].style;
            rs.overflow_x == Overflow::Visible && rs.overflow_y == Overflow::Visible && cx.boxes[r].children.first() == Some(&id) && b.kind == Kind::Block
        })
    };
    matches!(b.kind, Kind::InlineBlock | Kind::Replaced | Kind::Table | Kind::TableCell | Kind::TableCaption)
        || s.is_out_of_flow()
        || s.overflow_x != Overflow::Visible && s.overflow_x != Overflow::Clip && !to_viewport()
        || matches!(s.display, Display::FlowRoot | Display::Flex | Display::Grid | Display::InlineFlex | Display::InlineGrid)
        || s.used_line_clamp().is_some()
        // Layout and paint containment, and query containers (CSS Contain 2 §3.2, §3.4; Conditional 5 §6).
        || s.contain & 3 != 0
        || s.container
}

/// Adds the top margins of `b`'s first in-flow block children that collapse with `b`'s own (each one's first child
/// too, while the top stays open).
fn leading_margins(cx: &Cx, b: BoxId, cb_w: f32, m: &mut Margin) {
    if !cx.boxes[b].inlines.is_empty() {
        return;
    }
    let Some(&k) = cx.boxes[b].children.iter().find(|&&k| {
        let ks = &cx.boxes[k].style;
        ks.float == Float::None && !matches!(ks.position, Position::Absolute | Position::Fixed)
    }) else {
        return;
    };
    let ks = &cx.boxes[k].style;
    if ks.clear != crate::style::Clear::None {
        return;
    }
    m.add(ks.margin[0].map_or(0.0, |v| lp(v, cb_w)));
    let (p, bd) = edges(ks, cb_w);
    if !is_formatting_root(cx, k) && p.top + bd.top == 0.0 {
        leading_margins(cx, k, cb_w, m);
    }
}

/// Empty children at the end of `b` sit after the margins collapsed so far, not after `b`'s own bottom margin.
fn place_empty_ends(cx: &mut Cx, flow: &mut Flow, b: BoxId) {
    let at = flow.y + flow.pending.value();
    let kids = &cx.boxes[b].children;
    let ends: Vec<BoxId> = flow.awaiting.iter().copied().filter(|x| kids.contains(x)).collect();
    flow.awaiting.retain(|x| !ends.contains(x));
    for k in ends {
        cx.boxes[k].frame.content.y = at;
    }
}

/// Lays out the root element's box in the initial containing block (the viewport).
pub fn layout_root(cx: &mut Cx, root: BoxId, vw: f32, vh: f32) {
    resolve_size_keywords(cx);
    let mut flow = Flow::new(None, None);
    if cx.boxes[root].style.float != Float::None {
        // A floating root shrinks to fit and floats in the initial containing block (CSS 2.1 §9.5).
        place_float(cx, &mut flow, root, 0.0, vw, Some(vh), None);
    } else {
        layout_block_child(cx, &mut flow, root, 0.0, vw, Some(vh), cx.boxes[root].style.rtl);
    }
    flow.resolve(cx.boxes);
}

/// width / min-width / max-width: min-content and max-content become the box's own intrinsic widths (CSS Sizing 3
/// §3.2; they do not depend on the containing block). fit-content needs the available width: see `fit_width`.
fn resolve_size_keywords(cx: &mut Cx) {
    // Deepest first (boxes come after their ancestors): an ancestor's intrinsic width then sees its descendants'.
    for b in (0..cx.boxes.len()).rev() {
        let s = cx.boxes[b].style.clone();
        if s.width_kw == 0 && s.min_width_kw == 0 && s.max_width_kw == 0 {
            continue;
        }
        if !matches!(s.width_kw, 1 | 2) && !matches!(s.min_width_kw, 1 | 2) && !matches!(s.max_width_kw, 1 | 2) {
            continue;
        }
        let (mn, mx) = intrinsic::content_widths(cx, b);
        let (p, bd) = edges(&s, 0.0);
        let extra = if s.border_box_sizing { p.h() + bd.h() } else { 0.0 };
        let px = |k: u8| match k {
            1 => Some(Lp::Px(mn + extra)),
            2 => Some(Lp::Px(mx + extra)),
            _ => None,
        };
        let st = alloc::rc::Rc::make_mut(&mut cx.boxes[b].style);
        if let Some(v) = px(s.width_kw) {
            st.width = Some(v);
        }
        if let Some(v) = px(s.min_width_kw) {
            st.min_width = v;
        }
        if let Some(v) = px(s.max_width_kw) {
            st.max_width = Some(v);
        }
    }
}

/// A block-level box's fit-content width (`width: fit-content` or `fit-content(<length>)`), content box, for an
/// available width (margins out): min(max-content, max(min-content, the available width or the given length)).
fn fit_width(cx: &mut Cx, b: BoxId, avail: f32, cb_w: f32) -> Option<f32> {
    let s = cx.boxes[b].style.clone();
    if s.width_kw != 3 || cx.boxes[b].kind == Kind::Replaced {
        return None;
    }
    let (p, bd) = edges(&s, cb_w);
    let ph = p.h() + bd.h();
    let ml = s.margin[3].map_or(0.0, |m| lp(m, cb_w));
    let mr = s.margin[1].map_or(0.0, |m| lp(m, cb_w));
    // fit-content(L): L stands for the available width, margins, borders and padding out of it (CSS Sizing 4 §5.1).
    let room = s.fit_limit.map_or(avail, |l| lp(l, cb_w)) - ml - mr - ph;
    let (mn, mx) = intrinsic::content_widths(cx, b);
    Some(mn.max(room).min(mx).max(0.0))
}

/// Content width for a block-level box in normal flow (CSS 2.1 §10.3.3), with the horizontal margins.
fn block_width(s: &ComputedStyle, frame: &mut Frame, cb_w: f32, avail_w: f32, fixed: Option<f32>, cb_rtl: bool) -> f32 {
    let ph = frame.padding.h() + frame.border.h();
    let ml = s.margin[3].map(|m| lp(m, cb_w));
    let mr = s.margin[1].map(|m| lp(m, cb_w));
    let mut w = fixed.or_else(|| s.width.map(|v| lp(v, cb_w))).map(|w| if s.border_box_sizing && fixed.is_none() { (w - ph).max(0.0) } else { w });
    if let Some(ww) = w {
        w = Some(stretch_limits(s, clamp_w(s, ww, cb_w, ph), avail_w - ml.unwrap_or(0.0) - mr.unwrap_or(0.0) - ph));
    }
    match w {
        None => {
            let (l, r) = (ml.unwrap_or(0.0), mr.unwrap_or(0.0));
            let w = clamp_w(s, (avail_w - l - r - ph).max(0.0), cb_w, ph);
            frame.margin.left = l;
            frame.margin.right = avail_w - l - ph - w;
            if s.width.is_none() && w > avail_w - l - r - ph {
                frame.margin.right = r;
            }
            frame.margin.right = r.max(frame.margin.right.min(r));
            if cb_rtl {
                // A right-to-left containing block: the left margin gives way instead.
                frame.margin.right = r;
                frame.margin.left = avail_w - r - ph - w;
            }
            w
        }
        Some(w) => {
            let free = avail_w - w - ph;
            match (ml, mr) {
                (None, None) => {
                    let half = (free / 2.0).max(0.0);
                    frame.margin.left = half;
                    frame.margin.right = free - half;
                }
                (None, Some(r)) => {
                    frame.margin.right = r;
                    frame.margin.left = (free - r).max(0.0);
                }
                (Some(l), None) => {
                    frame.margin.left = l;
                    frame.margin.right = free - l;
                }
                (Some(l), Some(r)) => {
                    // Over-constrained: the margin at the end of the line gives way (CSS 2.1 §10.3.3).
                    frame.margin.left = if cb_rtl { free - r } else { l };
                    frame.margin.right = r;
                }
            }
            w
        }
    }
}

/// min-width / max-width: stretch on a content width: `fill` is the stretched content width (CSS Sizing 4 §6.1).
fn stretch_limits(s: &ComputedStyle, w: f32, fill: f32) -> f32 {
    let fill = fill.max(0.0);
    let w = if s.max_width_kw == 4 { w.min(fill) } else { w };
    if s.min_width_kw == 4 { w.max(fill) } else { w }
}

/// min-width / max-width on a content width.
pub fn clamp_w(s: &ComputedStyle, w: f32, cb_w: f32, ph: f32) -> f32 {
    let adj = |v: f32| if s.border_box_sizing { (v - ph).max(0.0) } else { v };
    let mut w = w;
    let own_max = s.max_width.map(|mx| adj(lp(mx, cb_w)));
    let own_min = adj(lp(s.min_width, cb_w));
    if let Some(mx) = own_max {
        w = w.min(mx);
    }
    // With aspect-ratio and an automatic height, fixed min / max heights transfer to the width (CSS Sizing 4 §5.1),
    // a transferred maximum floored by the own minimum and a transferred minimum capped by the own maximum.
    if let Some((r, _)) = s.aspect_ratio
        && s.height.is_none()
        && (s.width.is_none() || s.width_kw != 0)
    {
        if let Some(Lp::Px(mh)) = s.max_height {
            w = w.min(adj(mh * r).max(own_min));
        }
        if let Lp::Px(mh) = s.min_height
            && mh > 0.0
        {
            let t = adj(mh * r);
            w = w.max(own_max.map_or(t, |m| t.min(m)));
        }
    }
    w.max(own_min)
}

pub fn clamp_h(s: &ComputedStyle, h: f32, cb_h: Option<f32>, pv: f32) -> f32 {
    let adj = |v: f32| if s.border_box_sizing { (v - pv).max(0.0) } else { v };
    let res = |v: Lp| v.resolve_opt(cb_h);
    let mut h = h;
    if let Some(mx) = s.max_height.and_then(res) {
        h = h.min(adj(mx));
    }
    if let Some(mn) = res(s.min_height) {
        h = h.max(adj(mn));
    }
    h
}

/// The content height `aspect-ratio` gives a box of content width `w` whose height is auto (CSS Sizing 4 §5.1;
/// the ratio is of the box-sizing box). Replaced elements keep their own ratio when `auto` comes with it.
pub fn ratio_height(s: &ComputedStyle, w: f32, ph: f32, pv: f32) -> Option<f32> {
    let (r, auto) = s.aspect_ratio?;
    // (A percentage height reaching here had no definite base: it behaves as auto.)
    if s.height.is_some_and(|h| !h.has_pct()) {
        return None;
    }
    // With `auto` the ratio is of the content box, whatever box-sizing says.
    Some(if s.border_box_sizing && !auto { ((w + ph) / r - pv).max(0.0) } else { w / r })
}

/// The height for a box whose content needs `content`: a ratio-derived height grows to fit its content while
/// min-height is auto and the content is not clipped (CSS Sizing 4 §5.2, the automatic minimum size).
pub fn ratio_or_content(s: &ComputedStyle, spec_h: Option<f32>, content: f32) -> f32 {
    // A size-contained box's content counts as its contain-intrinsic-height.
    let content = if s.size_contained().1 { s.contain_h.unwrap_or(0.0) } else { content };
    match spec_h {
        Some(h) if ratio_grows(s) => h.max(content),
        Some(h) => h,
        None => content,
    }
}

fn ratio_grows(s: &ComputedStyle) -> bool {
    s.aspect_ratio.is_some() && s.height.is_none() && s.min_height_auto && s.overflow_y == crate::style::Overflow::Visible
}

/// `layout_root_content` for a box whose height may come from aspect-ratio: the content is measured first, and the
/// ratio height is used only when the content fits in it.
pub fn layout_root_ratio(cx: &mut Cx, b: BoxId, w: f32, spec_h: Option<f32>, positioned: Option<BoxId>) -> f32 {
    let s = cx.boxes[b].style.clone();
    // (A wrapping column flex container takes the ratio's height as its definite main size: its lines wrap in it.)
    let column_wrap = matches!(s.display, crate::style::Display::Flex | crate::style::Display::InlineFlex)
        && matches!(s.flex_direction, crate::style::FlexDirection::Column | crate::style::FlexDirection::ColumnReverse)
        && s.flex_wrap != crate::style::FlexWrap::NoWrap;
    let Some(rh) = spec_h.filter(|_| ratio_grows(&s) && !column_wrap) else {
        return layout_root_content(cx, b, w, spec_h, positioned);
    };
    let mark = cx.abs.len();
    let c = layout_root_content(cx, b, w, None, positioned);
    if c >= rh {
        return c;
    }
    cx.abs.truncate(mark);
    layout_root_content(cx, b, w, spec_h, positioned)
}

/// A width from aspect-ratio is at least the min-content width while min-width is auto (CSS Sizing 4 §5.2).
pub fn ratio_width_min(cx: &mut Cx, b: BoxId, w: f32) -> f32 {
    let s = &cx.boxes[b].style;
    if s.min_width_auto && s.overflow_x == crate::style::Overflow::Visible {
        w.max(super::intrinsic::content_widths(cx, b).0)
    } else {
        w
    }
}

/// The content width `aspect-ratio` gives a box of content height `h` whose width is auto.
pub fn ratio_width(s: &ComputedStyle, h: f32, ph: f32, pv: f32) -> Option<f32> {
    if s.width.is_some() {
        return None;
    }
    ratio_width_of(s, h, ph, pv)
}

/// The content width the aspect-ratio gives for content height `h`, whatever the specified width.
pub fn ratio_width_of(s: &ComputedStyle, h: f32, ph: f32, pv: f32) -> Option<f32> {
    let (r, auto) = s.aspect_ratio?;
    Some(if s.border_box_sizing && !auto { ((h + pv) * r - ph).max(0.0) } else { h * r })
}

/// The specified height, when it resolves (a percentage needs a definite containing block height).
pub fn spec_height(s: &ComputedStyle, cb_h: Option<f32>, pv: f32) -> Option<f32> {
    let Some(h) = s.height.and_then(|v| v.resolve_opt(cb_h)) else {
        // A size-contained box of auto height is as tall as its contain-intrinsic-height (unless a ratio sizes it).
        return (s.size_contained().1 && s.aspect_ratio.is_none()).then(|| s.contain_h.unwrap_or(0.0));
    };
    Some(if s.border_box_sizing { (h - pv).max(0.0) } else { h })
}

/// `height: stretch` (CSS Sizing 4 §6.1): the containing block's definite height less the box's margins, borders and
/// padding (content box). A margin on an edge of the parent with no border or padding (`open`) would collapse
/// through it, so it counts as 0 (csswg-drafts issue 11044).
#[inline(never)]
fn stretch_height(s: &ComputedStyle, f: &Frame, cb_h: Option<f32>, open: (bool, bool)) -> Option<f32> {
    if s.height_kw != 4 || s.height.is_some() {
        return None;
    }
    let mt = if open.0 { 0.0 } else { f.margin.top };
    let mb = if open.1 { 0.0 } else { f.margin.bottom };
    Some((cb_h? - mt - mb - f.padding.v() - f.border.v()).max(0.0))
}

/// A table with collapsed borders takes its border from its cells' (see `table::collapse_borders`): settled before
/// its frame is read.
pub(super) fn settle_table_borders(cx: &mut Cx, b: BoxId) {
    if cx.boxes[b].kind == Kind::Table && cx.boxes[b].style.border_collapse {
        table::intrinsic(cx, b);
    }
}

/// Lays out one in-flow block-level box of a flow, at the flow's position, in a containing block
/// [cb_x, cb_x + cb_w) of the flow's coordinates.
pub fn layout_block_child(cx: &mut Cx, flow: &mut Flow, b: BoxId, cb_x: f32, cb_w: f32, cb_h: Option<f32>, cb_rtl: bool) {
    settle_table_borders(cx, b);
    let open = core::mem::take(&mut cx.stretch_open);
    let s = cx.boxes[b].style.clone();
    let root = is_formatting_root(cx, b) || cx.doc_root == Some(b);
    let mut frame = Frame::default();
    let (p, bd) = edges(&s, cb_w);
    frame.padding = p;
    frame.border = bd;
    frame.margin.top = if flow.trim_start { 0.0 } else { s.margin[0].map_or(0.0, |m| lp(m, cb_w)) };
    frame.margin.bottom = s.margin[2].map_or(0.0, |m| lp(m, cb_w));

    // Clearance (CSS 2.1 §9.5.2): the box goes below the floats it clears.
    let clear = s.clear;
    let mut cleared_here = false;
    // The top margin a box with clearance had (its border edge is placed past the floats instead).
    let mut clear_top = 0.0;
    if clear != crate::style::Clear::None {
        let (l, r) = match clear {
            crate::style::Clear::Left => (true, false),
            crate::style::Clear::Right => (false, true),
            _ => (true, true),
        };
        let fy = flow.floats.clear(l, r);
        let mut m = flow.pending;
        m.add(frame.margin.top);
        // The hypothetical position counts the first children's top margins that collapse with this box's.
        if !root && frame.padding.top + frame.border.top == 0.0 {
            leading_margins(cx, b, cb_w, &mut m);
        }
        if flow.y + m.value() < fy {
            flow.resolve(cx.boxes);
            flow.y = fy;
            clear_top = frame.margin.top;
            frame.margin.top = 0.0;
            flow.cleared = true;
            cleared_here = true;
        }
    }
    // With clearance, the top margins of the first children that collapse with this box's are inside the clearance:
    // they are trimmed (the box's border edge, and theirs, sit just past the floats).
    let absorb = cleared_here && !root && frame.padding.top + frame.border.top == 0.0 && !flow.trim_start;
    if absorb {
        flow.trim_start = true;
    }

    let is_table = cx.boxes[b].kind == Kind::Table;
    // Width.
    let mut avail = cb_w;
    let mut x_off = 0.0;
    if root || is_table {
        // A formatting root sits beside the floats (CSS 2.1 §9.5): use the free band at its top.
        let mut m = flow.pending;
        m.add(frame.margin.top);
        let mut y = flow.y + m.value();
        // A box of fixed width moves down past the floats until it fits beside them, over its whole height when that
        // is known. A positive margin at the end of the line does not count: it gives way, as when over-constrained.
        // (max-width: stretch makes any band wide enough)
        let need = (!is_table && cx.boxes[b].kind != Kind::Replaced && s.max_width_kw != 4)
            .then_some(s.width)
            .flatten()
            .map(|w| lp(w, cb_w) + if s.border_box_sizing { 0.0 } else { frame.padding.h() + frame.border.h() } + s.margin[if cb_rtl { 1 } else { 3 }].map_or(0.0, |m| lp(m, cb_w)) + s.margin[if cb_rtl { 3 } else { 1 }].map_or(0.0, |m| lp(m, cb_w).min(0.0)))
            // A table needs at least its narrowest (min-content) width.
            .or_else(|| (is_table && !flow.floats.items.is_empty()).then(|| table::table_width(cx, b, 0.0, cb_w)))
            // An auto width needs room for its start margin, padding and borders.
            .or_else(|| {
                (!is_table && s.width.is_none() && cx.boxes[b].kind != Kind::Replaced && !flow.floats.items.is_empty())
                    .then(|| s.margin[if cb_rtl { 1 } else { 3 }].map_or(0.0, |m| lp(m, cb_w)).max(0.0) + frame.padding.h() + frame.border.h())
            });
        let pv = frame.padding.v() + frame.border.v();
        let hh = spec_height(&s, cb_h, pv).map_or(1.0, |h| h + pv);
        let (mut a, mut z) = flow.floats.band(y, hh, cb_x, cb_x + cb_w);
        if let Some(need) = need {
            let start = y;
            while z - a < need - 0.01 && (a > cb_x + 0.01 || z < cb_x + cb_w - 0.01) {
                let next = flow.floats.items.iter().filter(|(r, _)| r.bottom() > y && r.y < y + hh).map(|(r, _)| r.bottom()).fold(f32::MAX, f32::min);
                if next == f32::MAX {
                    break;
                }
                y = next;
                (a, z) = flow.floats.band(y, hh, cb_x, cb_x + cb_w);
            }
            if y > start {
                flow.resolve(cx.boxes);
                flow.y = y - frame.margin.top;
            }
        }
        // Only the border box keeps clear of the floats: the margins may reach over them.
        let ol = s.margin[3].map_or(0.0, |m| lp(m, cb_w)).clamp(0.0, (a - cb_x).max(0.0));
        let or = s.margin[1].map_or(0.0, |m| lp(m, cb_w)).clamp(0.0, (cb_x + cb_w - z).max(0.0));
        avail = z - a + ol + or;
        x_off = a - cb_x - ol;
    }
    // A block-level replaced element keeps its own size (CSS 2.1 §10.3.4, §10.6.2), not the stretched width.
    // (width: stretch fills the band beside the floats)
    let replaced = (cx.boxes[b].kind == Kind::Replaced).then(|| replaced_size(&cx.boxes[b], if s.width_kw == 4 { avail } else { cb_w }, cb_h));
    let fixed_w = if is_table {
        Some(table::table_width(cx, b, avail - s.margin[1].map_or(0.0, |m| lp(m, cb_w)) - s.margin[3].map_or(0.0, |m| lp(m, cb_w)), cb_w))
    } else {
        replaced.map(|r| r.0).or_else(|| fit_width(cx, b, avail, cb_w)).or_else(|| {
            // An auto width with a definite height and an aspect-ratio: the ratio gives it (CSS Sizing 4 §5.1).
            if s.width_kw != 0 {
                return None;
            }
            let (ph, pv) = (frame.padding.h() + frame.border.h(), frame.padding.v() + frame.border.v());
            let h = spec_height(&s, cb_h, pv)?;
            ratio_width(&s, h, ph, pv).map(|v| ratio_width_min(cx, b, v))
        })
    };
    let mut w = block_width(&s, &mut frame, cb_w, avail, fixed_w, cb_rtl);
    // Percentage min / max heights transfer through the ratio too, once the containing block height is known.
    if let Some((r, _)) = s.aspect_ratio
        && s.height.is_none()
        && s.width.is_none()
        && s.width_kw == 0
        && let Some(ch) = cb_h
    {
        let ph = frame.padding.h() + frame.border.h();
        let adj = |v: f32| if s.border_box_sizing { (v - ph).max(0.0) } else { v };
        let own_min = adj(lp(s.min_width, cb_w));
        if let Some(Lp::Pct(p)) = s.max_height {
            w = w.min(adj(ch * p / 100.0 * r).max(own_min));
        }
        if let Lp::Pct(p) = s.min_height {
            w = w.max(adj(ch * p / 100.0 * r));
        }
    }
    frame.content.w = w;
    frame.content.x = cb_x + x_off + frame.margin.left + frame.border.left + frame.padding.left;
    cx.boxes[b].frame = frame;

    let pv = frame.padding.v() + frame.border.v();
    let spec_h = spec_height(&s, cb_h, pv)
        .or_else(|| ratio_height(&s, w, frame.padding.h() + frame.border.h(), pv))
        .or_else(|| stretch_height(&s, &frame, cb_h, open))
        .map(|h| clamp_h(&s, h, cb_h, pv));
    let positioned = if s.is_positioned() { Some(b) } else { flow.positioned };

    // Top: the margin collapses with what is pending unless border, padding or a new context separates.
    flow.pending.add(frame.margin.top);
    let top_closed = frame.border.top + frame.padding.top > 0.0 || root || is_table;
    if top_closed {
        let y = flow.resolve(cx.boxes);
        cx.boxes[b].frame.content.y = y + frame.border.top + frame.padding.top;
        flow.y = cx.boxes[b].frame.content.y;
    } else {
        flow.awaiting.push(b);
        cx.boxes[b].frame.content.y = flow.y + flow.pending.value();
    }

    if root || is_table {
        // A new formatting context: laid out in its own coordinates, then it takes its height in this flow.
        cx.boxes[b].root = true;
        let h = if is_table {
            // A table never gets shorter than its rows: max-height cannot cut them (CSS 2.1 §17.5.3).
            let rows = table::layout_table(cx, b, w, positioned, cb_h, true);
            clamp_h(&s, ratio_or_content(&s, spec_h, rows), cb_h, pv).max(rows)
        } else if let Some((_, rh)) = replaced {
            rh
        } else {
            clamp_h(&s, ratio_or_content(&s, spec_h, layout_root_ratio(cx, b, w, spec_h, positioned)), cb_h, pv)
        };
        cx.boxes[b].frame.content.h = h;
        let bottom = cx.boxes[b].frame.content.y + h + frame.padding.bottom + frame.border.bottom;
        flow.y = bottom;
        flow.pending = Margin::default();
        flow.cleared = false;
        flow.pending.add(frame.margin.bottom);
        list_marker(cx, b);
        return;
    }

    let content_top_known = top_closed;
    // Content.
    let saved_positioned = flow.positioned;
    flow.positioned = positioned;
    if !cx.boxes[b].inlines.is_empty() {
        let x0 = cx.boxes[b].frame.content.x;
        // An anonymous block's lines see the height of the block around it (CSS 2.1 §9.2.1.1).
        let saved = cx.given_h;
        if cx.boxes[b].kind == Kind::AnonBlock
            && let Some(h) = cb_h
        {
            cx.given_h = Some((b, h));
        }
        super::inline::layout_lines(cx, b, x0, w, flow);
        cx.given_h = saved;
    } else {
        let kids = cx.boxes[b].children.clone();
        // Anonymous blocks are skipped when percentages look for their containing block (CSS 2.1 §9.2.1.1).
        // (In quirks mode an auto-height block passes its containing block's height on, too.)
        let see_through = cx.quirks && spec_h.is_none() && s.height.is_none() && !s.is_out_of_flow() && s.display == Display::Block;
        let cb_h_kids = if cx.boxes[b].kind == Kind::AnonBlock || see_through { cb_h } else { spec_h };
        let x0 = cx.boxes[b].frame.content.x;
        // margin-trim: the margins of the children at this box's start and end edges are trimmed (CSS Box 4 §3.3).
        let trim = cx.boxes[b].style.margin_trim;
        let outer_trim = flow.trim_start;
        flow.trim_start = trim & 1 != 0 || outer_trim;
        for k in kids {
            let ks = cx.boxes[k].style.clone();
            if ks.float != Float::None {
                place_float(cx, flow, k, x0, w, cb_h_kids, positioned);
            } else if matches!(ks.position, Position::Absolute | Position::Fixed) {
                let y = flow.y + flow.pending.value();
                cx.abs.push(AbsPending { bx: k, origin: flow.origin, sx: x0, sy: y, rtl_w: cx.boxes[b].style.rtl.then_some(w), cb: if ks.position == Position::Fixed { None } else { positioned }, area: None, align: None });
            } else {
                let f = &cx.boxes[b].frame;
                cx.stretch_open = (f.border.top + f.padding.top == 0.0, f.border.bottom + f.padding.bottom == 0.0);
                layout_block_child(cx, flow, k, x0, w, cb_h_kids, cx.boxes[b].style.rtl);
            }
        }
        if flow.trim_start && trim & 1 != 0 {
            flow.trim_start = outer_trim;
        }
        if trim & 2 != 0 && !flow.awaiting.contains(&b) {
            // The margins at the end edge: those pending after the last content.
            flow.pending = Margin::default();
        }
    }
    flow.positioned = saved_positioned;
    if absorb {
        flow.trim_start = false;
    }

    // Bottom.
    // A lone marker line is content: the box is not empty and its bottom is closed by that line.
    let lone = lone_marker_line(cx, b);
    let still_awaiting = flow.awaiting.contains(&b);
    // An empty box collapses through with a zero height too (CSS 2.1 §8.3.1).
    let open_shape = frame.border.bottom + frame.padding.bottom == 0.0 && (spec_h.is_none() || (still_awaiting && spec_h == Some(0.0))) && lone.is_none();
    // min-height / max-height keep the last child's bottom margin inside only when they change the height; that
    // margin is then dropped (an empty box still needs a zero min-height to collapse through).
    let natural = (flow.y - cx.boxes[b].frame.content.y).max(0.0);
    let clamped = (open_shape && !still_awaiting).then(|| clamp_h(&s, natural, cb_h, pv)).filter(|h| *h != natural);
    let bottom_open = open_shape && clamped.is_none() && (!still_awaiting || clamp_h(&s, 0.0, cb_h, pv) == 0.0) && (still_awaiting || !flow.cleared);
    if let Some(h) = clamped {
        let top = cx.boxes[b].frame.content.y;
        flow.resolve(cx.boxes);
        cx.boxes[b].frame.content.h = h;
        flow.y = top + h;
        flow.pending.add(frame.margin.bottom);
    } else if bottom_open && !content_top_known {
        // The last child's bottom margin collapses through this box's bottom.
        let top = if still_awaiting { flow.y + flow.pending.value() } else { cx.boxes[b].frame.content.y };
        let h = if still_awaiting { 0.0 } else { (flow.y - top).max(0.0) };
        cx.boxes[b].frame.content.h = h;
        if still_awaiting {
            // An empty box: its margins collapse through it; it sits where the pending margins end.
            cx.boxes[b].frame.content.y = top;
            // Unless its top margin collapses with its parent's (the parent still awaits its content), that is its
            // final place, and its own empty descendants': the margins that follow do not move it (CSS 2.1 §8.3.1).
            if !flow.awaiting.iter().any(|&a| cx.boxes[a].children.contains(&b))
                && let Some(i) = flow.awaiting.iter().position(|&a| a == b)
            {
                for k in flow.awaiting.split_off(i) {
                    cx.boxes[k].frame.content.y = top;
                }
            }
        } else {
            place_empty_ends(cx, flow, b);
        }
        if flow.trim_start {
            // Still at a trimmed start edge: this empty box's margins are trimmed too.
        } else if still_awaiting && cleared_here {
            // An empty box placed by clearance: its own margins collapse with those that follow, counted from where
            // its top margin would start, but not through the parent's bottom (CSS 2.1 §8.3.1).
            flow.y = top - clear_top;
            flow.pending = Margin::default();
            flow.pending.add(clear_top);
            flow.pending.add(frame.margin.bottom);
            flow.cleared = true;
        } else {
            flow.pending.add(frame.margin.bottom);
        }
    } else if bottom_open {
        let top = cx.boxes[b].frame.content.y;
        cx.boxes[b].frame.content.h = (flow.y - top).max(0.0);
        place_empty_ends(cx, flow, b);
        flow.pending.add(frame.margin.bottom);
    } else {
        flow.resolve(cx.boxes);
        let top = cx.boxes[b].frame.content.y;
        let mut content_h = (flow.y - top).max(0.0);
        if let Some(lh) = lone {
            content_h = content_h.max(lh);
        }
        let h = clamp_h(&s, ratio_or_content(&s, spec_h, content_h), cb_h, pv);
        cx.boxes[b].frame.content.h = h;
        flow.y = top + h + frame.padding.bottom + frame.border.bottom;
        flow.pending.add(frame.margin.bottom);
    }
    list_marker(cx, b);
}

/// The content of a formatting root of content width `w`; returns the content height (auto).
pub fn layout_root_content(cx: &mut Cx, b: BoxId, w: f32, spec_h: Option<f32>, positioned: Option<BoxId>) -> f32 {
    cx.boxes[b].root = true;
    if matches!(cx.boxes[b].style.display, Display::Flex | Display::InlineFlex) && cx.boxes[b].kind != Kind::Replaced {
        return super::flex::layout_flex(cx, b, w, spec_h, positioned);
    }
    if matches!(cx.boxes[b].style.display, Display::Grid | Display::InlineGrid) && cx.boxes[b].kind != Kind::Replaced {
        return super::grid::layout_grid(cx, b, w, spec_h, positioned);
    }
    let mut flow = Flow::new(Some(b), positioned);
    let was_clamping = cx.clamping;
    cx.clamping |= cx.boxes[b].style.used_line_clamp().is_some();
    if !cx.boxes[b].inlines.is_empty() {
        let s = &cx.boxes[b].style;
        let was_n = cx.clamp_n;
        cx.clamp_n = s.used_line_clamp().filter(|&n| n > 0 && !s.line_clamp_auto).map(|n| n as usize);
        super::inline::layout_lines(cx, b, 0.0, w, &mut flow);
        cx.clamp_n = was_n;
    } else {
        let kids = cx.boxes[b].children.clone();
        for k in kids {
            let ks = cx.boxes[k].style.clone();
            if ks.float != Float::None {
                place_float(cx, &mut flow, k, 0.0, w, spec_h, positioned);
            } else if matches!(ks.position, Position::Absolute | Position::Fixed) {
                let y = flow.y + flow.pending.value();
                cx.abs.push(AbsPending { bx: k, origin: Some(b), sx: 0.0, sy: y, rtl_w: cx.boxes[b].style.rtl.then_some(w), cb: if ks.position == Position::Fixed { None } else { positioned }, area: None, align: None });
            } else {
                // (An anonymous block's lines take the height only when the box sets one: a flexed or stretched
                // height stays indefinite for them.)
                let kh = if cx.boxes[k].kind == Kind::AnonBlock && cx.boxes[b].style.height.is_none() { None } else { spec_h };
                layout_block_child(cx, &mut flow, k, 0.0, w, kh, cx.boxes[b].style.rtl);
            }
        }
    }
    cx.clamping = was_clamping;
    let end = flow.y + flow.pending.value();
    flow.resolve(cx.boxes);
    let mut h = end.max(flow.floats.bottom());
    // line-clamp: auto (0 here) keeps the lines that fit in the height, or else in max-height (CSS Overflow 4 §4.3).
    let clamp = match cx.boxes[b].style.used_line_clamp() {
        Some(n) if n == 0 || cx.boxes[b].style.line_clamp_auto => {
            let s = &cx.boxes[b].style;
            let f = cx.boxes[b].frame;
            let pv = f.padding.v() + f.border.v();
            let max = s.max_height.and_then(|m| if let Lp::Px(v) = m { Some(v) } else { None }).map(|v| if s.border_box_sizing { v - pv } else { v });
            // (A min-height above the max-height wins: CSS 2.1 §10.7.)
            let min = if let Lp::Px(v) = s.min_height { if s.border_box_sizing { v - pv } else { v } } else { 0.0 };
            let fit = spec_h.or(max.map(|m| m.max(min))).map(|limit| (fitting_lines(cx.boxes, b, limit).max(1), Some(limit)));
            // `<integer> auto`: whichever clamp point comes first.
            match fit {
                Some((k, limit)) if n == 0 || k < n as usize => Some((k, limit)),
                _ if n > 0 => Some((n as usize, None)),
                _ => None,
            }
        }
        n => n.map(|n| (n as usize, None)),
    };
    if let Some((n, limit)) = clamp
        && let Some(ch) = clamp_lines(cx, b, n, limit)
    {
        h = ch;
    }
    // Baselines for inline-block / cells: the first and last line inside.
    let (fb, lb) = baselines(cx.boxes, b);
    cx.boxes[b].first_baseline = fb;
    cx.boxes[b].last_baseline = lb;
    h
}

/// The in-flow descendants of formatting root `b` that share its coordinates, in document order (`b` first; a nested
/// formatting root is listed, not entered).
fn flow_order(boxes: &[LBox], b: BoxId) -> Vec<BoxId> {
    let mut stack = alloc::vec![b];
    let mut order = Vec::new();
    while let Some(k) = stack.pop() {
        order.push(k);
        if k != b && boxes[k].root {
            continue;
        }
        for &c in boxes[k].children.iter().rev() {
            if !boxes[c].style.is_out_of_flow() {
                stack.push(c);
            }
        }
    }
    order
}

/// How many lines of formatting root `b`, from the first, end within `limit` of its content top.
/// A line fits when the bottom padding and borders of the blocks around it fit too.
fn fitting_lines(boxes: &[LBox], b: BoxId, limit: f32) -> usize {
    let mut n = 0;
    let order = flow_order(boxes, b);
    for &k in &order {
        if k != b && boxes[k].root {
            continue;
        }
        let end = closing(boxes, &order, b, k);
        // A line in the overflow of a block around it ends with that block: clamping there would not shorten it.
        let cap = order.iter().filter(|&&q| q != b && contains(boxes, q, k)).map(|&q| boxes[q].frame.content).fold(f32::INFINITY, |m, c| m.min(c.y + c.h));
        for l in &boxes[k].lines {
            let bottom = (l.rect.y + l.rect.h).min(cap);
            if bottom + end > limit + 0.5 {
                return n;
            }
            n += 1;
        }
    }
    n
}

/// What the blocks around box `k` (inside formatting root `b`) add below a line of `k` were it to end them: their
/// bottom padding and borders, and their bottom margins, adjoining ones collapsed (CSS 2.1 §8.3.1).
fn closing(boxes: &[LBox], order: &[BoxId], b: BoxId, k: BoxId) -> f32 {
    let (mut total, mut m) = (0.0f32, 0.0f32);
    for &q in order.iter().rev().filter(|&&q| q != b && contains(boxes, q, k)) {
        let f = &boxes[q].frame;
        let pb = f.padding.bottom + f.border.bottom;
        if pb > 0.0 {
            total += m + pb;
            m = 0.0;
        }
        m = m.max(f.margin.bottom);
    }
    total + m
}

/// `line-clamp: n` on formatting root `b` (CSS Overflow 4 §4.3): the lines after the n-th, and the boxes after it,
/// are not shown; the n-th line ends with "…" (`block-ellipsis: auto`). Returns the content height up to the end of
/// the n-th line, or None when there are no more than n lines. With `line-clamp: auto` (`limit`: the height to fit),
/// empty blocks after that line that still fit stay, and then the clamp point follows a box: no ellipsis.
fn clamp_lines(cx: &mut Cx, b: BoxId, n: usize, limit: Option<f32>) -> Option<f32> {
    let order = flow_order(cx.boxes, b);
    let mut seen = 0;
    let mut at = None;
    for (i, &k) in order.iter().enumerate() {
        if k != b && cx.boxes[k].root {
            continue;
        }
        let lines = cx.boxes[k].lines.len();
        if seen + lines > n {
            at = Some((i, n - seen));
            break;
        }
        seen += lines;
    }
    let (i, keep) = at?;
    // The last line kept: in this box, or the last box before it that has lines.
    let k = order[i];
    cx.boxes[k].lines.truncate(keep);
    let li = order[..=i].iter().rposition(|&q| !cx.boxes[q].lines.is_empty() && (q == order[0] || !cx.boxes[q].root))?;
    let last = order[li];
    // The boxes after the last line kept start below the clamp (those holding it come before it): hidden, empty
    // ones and the box whose lines all went included.
    let mut after = None;
    if let Some(limit) = limit {
        for (j, &q) in order.iter().enumerate().skip(li + 1) {
            if contains(cx.boxes, last, q) {
                continue;
            }
            let f = &cx.boxes[q].frame;
            // (An empty block's margins collapse through it, with the ones before it.)
            let r = f.border_box();
            let end = if r.h > 0.0 { r.y + r.h + f.margin.bottom } else { r.y };
            if !cx.boxes[q].lines.is_empty() || end > limit + 0.5 {
                break;
            }
            // (An anonymous block, around out-of-flow boxes only, does not count.)
            if cx.boxes[q].node.is_some() {
                after = Some(j);
            }
        }
    }
    for &later in &order[after.unwrap_or(li) + 1..] {
        if !contains(cx.boxes, last, later) {
            hide(cx.boxes, later);
        }
    }
    if after.is_none() {
        // The ellipsis must fit in the line: words before it go, from the end, back to a break opportunity
        // (CSS Overflow 4 §4.4).
        if let Some(ln) = cx.boxes[last].lines.last()
            && let Some(Piece::Text { bx, .. }) = ln.pieces.iter().rev().find(|p| matches!(p, Piece::Text { .. }))
        {
            let st = cx.boxes[*bx].style.clone();
            let ell = cx.fonts.width("\u{2026}", &st);
            let right = ln.rect.x + ln.rect.w;
            // Only at soft wrap opportunities: none in text that does not wrap.
            let tries = if st.white_space.wraps() { 64 } else { 0 };
            for _ in 0..tries {
                let ln = cx.boxes[last].lines.last_mut()?;
                let Some(pi) = ln.pieces.iter().rposition(|p| matches!(p, Piece::Text { .. })) else { break };
                let Piece::Text { bx, x, w, text, .. } = &ln.pieces[pi] else { break };
                if x + w + ell <= right + 0.5 {
                    break;
                }
                let (bx, x) = (*bx, *x);
                let trimmed = text.trim_end_matches(' ');
                match trimmed.rfind(' ') {
                    Some(sp) if ln.pieces.len() > 1 || sp > 0 => {
                        let keep = String::from(&trimmed[..sp]);
                        let st = cx.boxes[bx].style.clone();
                        let nw = cx.fonts.width(&keep, &st);
                        let ln = cx.boxes[last].lines.last_mut()?;
                        if let Piece::Text { w, text, .. } = &mut ln.pieces[pi] {
                            *w = nw;
                            *text = keep;
                        }
                    }
                    // A whole word left: it goes too when an earlier piece can end the line.
                    _ if ln.pieces[..pi].iter().any(|p| matches!(p, Piece::Text { .. })) => {
                        ln.pieces.remove(pi);
                    }
                    // The line's only word goes too: the ellipsis stands alone.
                    _ => {
                        ln.pieces.remove(pi);
                        break;
                    }
                }
                let _ = x;
            }
        }
    }
    let line = cx.boxes[last].lines.last()?.clone();
    if after.is_none() {
        // The ellipsis at the end of the line's text (on the left in right-to-left text), styled like the block's
        // root inline box, not like the inline box it ends (CSS Overflow 4 §4.4).
        let texts = line.pieces.iter().filter_map(|p| if let Piece::Text { x, w, .. } = p { Some((*x, x + w)) } else { None });
        let (left, right) = texts.fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), (a, z)| (l.min(a), r.max(z)));
        {
            let st = cx.boxes[last].style.clone();
            let w = cx.fonts.width("\u{2026}", &st);
            let x = match (left.is_finite(), st.rtl) {
                (true, true) => left - w,
                (true, false) => right,
                (false, true) => line.rect.x + line.rect.w - w,
                (false, false) => line.rect.x,
            };
            cx.boxes[last].lines.last_mut().unwrap().pieces.push(Piece::Text { bx: last, x, y: line.baseline, w, text: String::from("\u{2026}") });
        }
    }
    // Floats met in inline content after the clamp point (placed below the last line kept) are hidden too.
    let below = line.rect.y + line.rect.h - 0.5;
    for &q in &order[..=li] {
        let floats: Vec<BoxId> = cx.boxes[q].inlines.iter().filter_map(|i| if let Inline::Float(f) = i { Some(*f) } else { None }).collect();
        for f in floats {
            if cx.boxes[f].frame.margin_box().y >= below {
                hide(cx.boxes, f);
            }
        }
    }
    // The blocks that hold the clamp point end with it, innermost first, each with its bottom padding and border;
    // a bottom margin stays inside the first block below it with bottom padding or border (else it collapses on).
    let mut bottom = line.rect.y + line.rect.h;
    let mut m = 0.0f32;
    for &q in order[1..=li].iter().rev() {
        if contains(cx.boxes, q, last) {
            let f = &mut cx.boxes[q].frame;
            let pb = f.padding.bottom + f.border.bottom;
            if pb > 0.0 {
                bottom += m;
                m = 0.0;
            }
            // (A block with a set length height keeps it.)
            if !matches!(cx.boxes[q].style.height, Some(Lp::Px(_))) {
                cx.boxes[q].frame.content.h = (bottom - cx.boxes[q].frame.content.y).max(0.0);
            }
            let f = &cx.boxes[q].frame;
            bottom = f.content.y + f.content.h + pb;
            m = m.max(f.margin.bottom);
        }
    }
    let mut end = bottom + m;
    // Empty blocks kept after it.
    if let Some(j) = after {
        let f = &cx.boxes[order[j]].frame;
        let r = f.border_box();
        end = end.max(if r.h > 0.0 { r.y + r.h + f.margin.bottom } else { r.y });
    }
    Some(end)
}

fn contains(boxes: &[LBox], a: BoxId, b: BoxId) -> bool {
    a == b || boxes[a].children.iter().any(|&c| contains(boxes, c, b))
}

/// Hides box `b` after a line-clamp point with what it holds; an absolutely positioned box stays when its containing
/// block is not hidden too, CSS Overflow 4 §4.3. `positioned` / `transformed`: a hidden ancestor holds absolutely /
/// fixed positioned descendants.
fn hide(boxes: &mut [LBox], b: BoxId) {
    hide_under(boxes, b, false, false);
}

fn hide_under(boxes: &mut [LBox], b: BoxId, positioned: bool, transformed: bool) {
    boxes[b].clamped = true;
    boxes[b].lines.clear();
    let transformed = transformed || boxes[b].style.has_transform();
    let positioned = positioned || transformed || boxes[b].style.position != Position::Static;
    // Absolutely positioned boxes met in inline content sit in the inlines, not the children.
    let abs = boxes[b].inlines.iter().filter_map(|i| if let Inline::Abs(a) = i { Some(*a) } else { None });
    let kids: Vec<BoxId> = boxes[b].children.iter().copied().chain(abs).collect();
    for k in kids {
        match boxes[k].style.position {
            Position::Fixed if !transformed => continue,
            Position::Absolute if !positioned => continue,
            _ => hide_under(boxes, k, positioned, transformed),
        }
    }
}

/// First / last line baselines inside a formatting root, relative to its content top.
fn baselines(boxes: &[LBox], b: BoxId) -> (Option<f32>, Option<f32>) {
    let top = 0.0;
    let mut first = None;
    let mut last = None;
    let mut stack = alloc::vec![b];
    // In-flow descendants in document order share the root's coordinates (the root's own lines too).
    let mut order = Vec::new();
    while let Some(k) = stack.pop() {
        order.push(k);
        if k != b && boxes[k].root {
            continue;
        }
        for &c in boxes[k].children.iter().rev() {
            if !boxes[c].style.is_out_of_flow() {
                stack.push(c);
            }
        }
    }
    for k in order {
        if k != b && boxes[k].root {
            continue;
        }
        // An outside marker of an item with no line makes a line of its own.
        if boxes[k].lines.is_empty()
            && let Some((_, mb)) = boxes[k].marker_at
            && !boxes[k].style.list_style_inside
        {
            let y = if k == b { mb } else { boxes[k].frame.content.y + mb };
            if first.is_none() {
                first = Some(y - top);
            }
            last = Some(y - top);
        }
        for l in &boxes[k].lines {
            if first.is_none() {
                first = Some(l.baseline - top);
            }
            last = Some(l.baseline - top);
        }
    }
    (first, last)
}

/// Shrink-to-fit width (CSS 2.1 §10.3.5): min(max(min-content, available), max-content), content box.
pub fn shrink_to_fit(cx: &mut Cx, b: BoxId, avail: f32) -> f32 {
    let (mn, mx) = intrinsic::content_widths(cx, b);
    mn.max(avail).min(mx)
}

/// Lays out a float and places it in the flow's float list; `cb_x`, `cb_w`: its containing block.
pub fn place_float(cx: &mut Cx, flow: &mut Flow, b: BoxId, cb_x: f32, cb_w: f32, cb_h: Option<f32>, positioned: Option<BoxId>) {
    let y = flow.y + flow.pending.value();
    let (mw, mh) = layout_atomic_box(cx, b, cb_w, cb_h, positioned);
    let left = cx.boxes[b].style.float == Float::Left;
    let s = cx.boxes[b].style.clone();
    let mut y0 = y;
    if s.clear != crate::style::Clear::None {
        let (l, r) = match s.clear {
            crate::style::Clear::Left => (true, false),
            crate::style::Clear::Right => (false, true),
            _ => (true, true),
        };
        y0 = y0.max(flow.floats.clear(l, r));
    }
    let (x, fy) = flow.floats.place(mw, mh, left, y0, cb_x, cb_x + cb_w);
    let f = &mut cx.boxes[b].frame;
    f.content.x = x + f.margin.left + f.border.left + f.padding.left;
    f.content.y = fy + f.margin.top + f.border.top + f.padding.top;
}

/// Sizes a float / inline-block / absolutely positioned box's content as a formatting root, in a containing
/// block of width `cb_w` and, when definite, height `cb_h` (for percentage heights); returns its margin box
/// size. The position is set by the caller.
pub fn layout_atomic_box(cx: &mut Cx, b: BoxId, cb_w: f32, cb_h: Option<f32>, positioned: Option<BoxId>) -> (f32, f32) {
    settle_table_borders(cx, b);
    let s = cx.boxes[b].style.clone();
    let mut frame = Frame::default();
    let (p, bd) = edges(&s, cb_w);
    frame.padding = p;
    frame.border = bd;
    frame.margin.top = s.margin[0].map_or(0.0, |m| lp(m, cb_w));
    frame.margin.bottom = s.margin[2].map_or(0.0, |m| lp(m, cb_w));
    frame.margin.left = s.margin[3].map_or(0.0, |m| lp(m, cb_w));
    frame.margin.right = s.margin[1].map_or(0.0, |m| lp(m, cb_w));
    let ph = frame.padding.h() + frame.border.h();
    let pv = frame.padding.v() + frame.border.v();
    cx.boxes[b].frame = frame;
    cx.boxes[b].root = true;
    let kind = cx.boxes[b].kind;
    let (w, h);
    if kind == Kind::Replaced {
        let (rw, rh) = replaced_size(&cx.boxes[b], cb_w, cb_h);
        w = rw;
        h = rh;
    } else if kind == Kind::Table {
        let avail = cb_w - frame.margin.h();
        w = table::table_width(cx, b, avail, cb_w);
        let content = table::layout_table(cx, b, w, positioned, None, true);
        // The specified height (min / max applied), unless the rows need more: a table never cuts its rows.
        h = clamp_h(&s, spec_height(&s, cb_h, pv).map_or(content, |sh| sh.max(content)), cb_h, pv).max(content);
    } else {
        let spec = s.width.map(|v| lp(v, cb_w)).map(|v| if s.border_box_sizing { (v - ph).max(0.0) } else { v });
        // width: stretch fills the containing block (floats beside do not narrow it: CSS Sizing 4 §6.1).
        let spec = spec.or_else(|| (s.width_kw == 4).then(|| (cb_w - frame.margin.h() - ph).max(0.0)));
        let spec = spec.or_else(|| spec_height(&s, cb_h, pv).and_then(|h| ratio_width(&s, h, ph, pv)).map(|v| ratio_width_min(cx, b, v)));
        let ww = match spec {
            Some(v) => clamp_w(&s, v, cb_w, ph),
            None => clamp_w(&s, shrink_to_fit(cx, b, (cb_w - frame.margin.h() - ph).max(0.0)), cb_w, ph),
        };
        w = ww;
        let spec_h = spec_height(&s, cb_h, pv).or_else(|| ratio_height(&s, w, ph, pv)).map(|h| clamp_h(&s, h, cb_h, pv));
        let ch = layout_root_ratio(cx, b, w, spec_h, if s.is_positioned() { Some(b) } else { positioned });
        h = clamp_h(&s, ratio_or_content(&s, spec_h, ch), cb_h, pv);
    }
    let f = &mut cx.boxes[b].frame;
    f.content.w = w;
    f.content.h = h;
    list_marker(cx, b);
    let f = cx.boxes[b].frame;
    (f.margin_box().w, f.margin_box().h)
}

/// The used size of a replaced element (CSS 2.1 §10.3.2, §10.6.2), content box.
pub fn replaced_size(b: &LBox, cb_w: f32, cb_h: Option<f32>) -> (f32, f32) {
    let s = &b.style;
    let (p, bd) = edges(s, cb_w);
    let ph = p.h() + bd.h();
    let pv = p.v() + bd.v();
    let w = s.width.map(|v| lp(v, cb_w)).map(|v| if s.border_box_sizing { (v - ph).max(0.0) } else { v });
    // width: stretch fills the containing block, margins out.
    let w = w.or_else(|| (s.width_kw == 4).then(|| (cb_w - s.margin[1].map_or(0.0, |m| lp(m, cb_w)) - s.margin[3].map_or(0.0, |m| lp(m, cb_w)) - ph).max(0.0)));
    // height: stretch fills a definite containing block height, margins out.
    let h = spec_height(s, cb_h, pv).or_else(|| {
        (s.height_kw == 4 && s.height.is_none()).then_some(cb_h).flatten().map(|c| {
            let m = |i: usize| s.margin[i].map_or(0.0, |m| lp(m, cb_w));
            (c - m(0) - m(2) - pv).max(0.0)
        })
    });
    let (iw, ih) = b.intrinsic.unwrap_or((0.0, 0.0));
    let natural = if ih > 0.0 && !b.no_ratio { iw / ih } else { 0.0 };
    // aspect-ratio: `auto <ratio>` keeps the picture's own ratio when it has one; `<ratio>` alone replaces it.
    let ratio = match s.aspect_ratio {
        Some((r, auto)) if !auto || natural == 0.0 => r,
        _ => natural,
    };
    // A ratio from the property applies to the box-sizing box (the content box with `auto`); the picture's own
    // ratio to the content box.
    let (dw, dh) = if ratio != natural && s.border_box_sizing && !s.aspect_ratio.is_some_and(|a| a.1) { (ph, pv) } else { (0.0, 0.0) };
    let h_of = |w: f32| ((w + dw) / ratio - dh).max(0.0);
    let w_of = |h: f32| ((h + dh) * ratio - dw).max(0.0);
    let (w, h) = match (w, h) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, if ratio > 0.0 { h_of(w) } else { ih }),
        (None, Some(h)) => (if ratio > 0.0 { w_of(h) } else { iw }, h),
        (None, None) if ratio != natural && iw > 0.0 => (iw, h_of(iw)),
        (None, None) if b.fills && ratio > 0.0 => {
            let m = |i: usize| s.margin[i].map_or(0.0, |m| lp(m, cb_w));
            let w = (cb_w - m(1) - m(3) - ph).max(0.0);
            (w, h_of(w))
        }
        (None, None) => (iw, ih),
    };
    let w2 = clamp_w(s, w, cb_w, ph);
    let h2 = clamp_h(s, h, cb_h, pv);
    // Keep the ratio when only one of them was clamped and the other was automatic.
    if (w2 - w).abs() > 0.01 && s.height.is_none() && ratio > 0.0 {
        return (w2, clamp_h(s, h_of(w2), cb_h, pv));
    }
    if (h2 - h).abs() > 0.01 && s.width.is_none() && ratio > 0.0 {
        return (clamp_w(s, w_of(h2), cb_w, ph), h2);
    }
    (w2, h2)
}

/// The line height of an outside marker in a list item with no line inside: the item is at least that tall
/// (the marker makes a line of its own, as in browsers).
fn lone_marker_line(cx: &Cx, b: BoxId) -> Option<f32> {
    let (_, ms) = cx.boxes[b].marker.as_ref()?;
    if cx.boxes[b].style.list_style_inside || marker_line(cx, b).is_some() {
        return None;
    }
    Some(if ms.line_height == crate::style::LineHeight::Normal { cx.fonts.normal_line_height(ms) } else { ms.line_height_px() })
}

/// The baseline of the first line in list item `b` (relative to its content box), if it has one.
fn marker_line(cx: &Cx, b: BoxId) -> Option<f32> {
    let f = cx.boxes[b].frame;
    // Coordinates of b's descendants: relative to b's content box when b is a root, else shared with b.
    let origin_y = if cx.boxes[b].root { 0.0 } else { f.content.y };
    let mut stack = alloc::vec![b];
    while let Some(k) = stack.pop() {
        if let Some(l) = cx.boxes[k].lines.first() {
            return Some(l.baseline - origin_y);
        }
        if k != b && cx.boxes[k].root {
            if let Some(fb) = cx.boxes[k].first_baseline {
                return Some(cx.boxes[k].frame.content.y + fb - origin_y);
            }
            continue;
        }
        for &c in cx.boxes[k].children.iter().rev() {
            if !cx.boxes[c].style.is_out_of_flow() {
                stack.push(c);
            }
        }
    }
    None
}

/// Places an outside list marker beside the first line (or the top) of a list item.
/// `marker_at` is stored relative to the item's content box; `finish` makes it absolute.
fn list_marker(cx: &mut Cx, b: BoxId) {
    let Some((text, ms)) = cx.boxes[b].marker.clone() else { return };
    if cx.boxes[b].style.list_style_inside {
        return;
    }
    let (asc, _) = cx.fonts.metrics(&ms);
    let base = marker_line(cx, b);
    let w = cx.fonts.width(&text, &ms);
    // No line in the item: the marker sits on a line of its own, half-leading included.
    let alone = || {
        let (a, d) = cx.fonts.metrics(&ms);
        let lh = if ms.line_height == crate::style::LineHeight::Normal { cx.fonts.normal_line_height(&ms) } else { ms.line_height_px() };
        (lh - (a + d)) / 2.0 + asc
    };
    let base = base.unwrap_or_else(alone);
    cx.boxes[b].marker_at = Some((-w, base));
}
