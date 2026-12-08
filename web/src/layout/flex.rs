//! Flex layout (CSS Flexible Box Layout 1 §9): the items of a flex container are sized from their flex base
//! sizes, collected into lines, flexed (grown or shrunk, with min / max limits frozen in a loop, §9.7), then
//! aligned on the main axis (auto margins, justify-content) and on the cross axis (align-content between lines,
//! align-self / auto margins inside a line, stretch, first baselines).
//!
//! The work is done in "flow" coordinates (main axis start → end, cross start → end) and mirrored at the end
//! for the reverse directions and wrap-reverse. Item coordinates are relative to the container's content box,
//! as for every formatting root.

use super::block::{AbsPending, Cx, clamp_h, clamp_w, edges, layout_root_content, lp, replaced_size, shrink_to_fit, spec_height};
use super::{BoxId, Edges, Kind, intrinsic, table};
use crate::style::{Align, ComputedStyle, Display, FlexWrap, Lp, Overflow, Position};
use alloc::{rc::Rc, vec::Vec};

struct Item {
    bx: BoxId,
    s: Rc<ComputedStyle>,
    pad: Edges,
    bd: Edges,
    /// Physical margins (top, right, bottom, left); None = auto until resolved.
    margin: [Option<f32>; 4],
    /// Content-box sizes on the main axis.
    base: f32,
    hypo: f32,
    min: f32,
    max: f32,
    target: f32,
    frozen: bool,
    /// Content-box size on the cross axis.
    cross: f32,
    /// The first baseline, from the item's outer (margin box) cross-start edge (row containers only).
    asc: Option<f32>,
    /// The position of the outer box in flow coordinates.
    main_pos: f32,
    cross_pos: f32,
    /// Index into `cx.abs` before the item's first layout (to drop duplicates when it is laid out again).
    abs_mark: usize,
    /// A collapsed item (visibility: collapse): the cross size of its line, kept as a strut (§4.4).
    strut: Option<f32>,
}

/// Physical side indices: top, right, bottom, left.
#[derive(Clone, Copy)]
struct Axes {
    row: bool,
    /// Main start / end and cross start / end sides.
    ms: usize,
    me: usize,
    cs: usize,
    ce: usize,
}

impl Item {
    fn m(&self, side: usize) -> f32 {
        self.margin[side].unwrap_or(0.0)
    }
    fn main_pb(&self, ax: Axes) -> f32 {
        if ax.row { self.pad.h() + self.bd.h() } else { self.pad.v() + self.bd.v() }
    }
    fn cross_pb(&self, ax: Axes) -> f32 {
        if ax.row { self.pad.v() + self.bd.v() } else { self.pad.h() + self.bd.h() }
    }
    fn outer_main(&self, ax: Axes, size: f32) -> f32 {
        size + self.main_pb(ax) + self.m(ax.ms) + self.m(ax.me)
    }
    fn outer_cross(&self, ax: Axes) -> f32 {
        self.cross + self.cross_pb(ax) + self.m(ax.cs) + self.m(ax.ce)
    }
}

/// align-self, with `auto` taken from the container's align-items and `normal` as stretch (§8.3).
fn align_of(s: &ComputedStyle, cs: &ComputedStyle) -> Align {
    // (-webkit-box has no align-self: -webkit-box-align rules every item)
    let a = if s.align_self == Align::Auto || cs.webkit_box { cs.align_items } else { s.align_self };
    if matches!(a, Align::Normal | Align::Auto) { Align::Stretch } else { a }
}

/// A non-replaced item's main size from its aspect-ratio and definite cross size.
/// `stretched`: the item is stretched in a single-line container, so a definite container cross size is its own
/// (§9.8 item 1).
fn ratio_main(cx: &Cx, it: &Item, row: bool, cross_def: Option<f32>, stretched: bool) -> Option<f32> {
    if cx.boxes[it.bx].kind == Kind::Replaced {
        // (flex-basis: content ignores the width, §7.2.3)
        return stretched_replaced_width(cx, it, row, cross_def, stretched, !it.s.flex_basis_content);
    }
    if it.s.aspect_ratio.is_none() {
        return None;
    }
    let (ph, pv) = (it.pad.h() + it.bd.h(), it.pad.v() + it.bd.v());
    let auto_margins = if row { it.margin[0].is_none() || it.margin[2].is_none() } else { it.margin[1].is_none() || it.margin[3].is_none() };
    let stretched = stretched && !auto_margins;
    if row {
        let h = spec_height(&it.s, cross_def, pv).or_else(|| {
            let c = cross_def.filter(|_| stretched && it.s.height.is_none())?;
            Some(clamp_h(&it.s, (c - it.margin[0].unwrap_or(0.0) - it.margin[2].unwrap_or(0.0) - pv).max(0.0), cross_def, pv))
        })?;
        super::block::ratio_width(&it.s, h, ph, pv)
    } else {
        // The item's width is resolved first (stretched, fixed or fit-content): the ratio turns it into the
        // max-content height (§9.2 step 3E). The min / max heights are ignored for the base size, so a fit-content
        // width they changed through the ratio is not used.
        let transferred = it.s.max_height.is_some() || !matches!(it.s.min_height, Lp::Px(0.0));
        if it.s.width.is_none() && !stretched && transferred {
            return None;
        }
        super::block::ratio_height(&it.s, it.cross, ph, pv)
    }
}

/// The width of a replaced item without its own height stretched to a definite row: its ratio applied to the
/// stretched height (min / max width applied). A specified width wins unless `own_width` is false.
fn stretched_replaced_width(cx: &Cx, it: &Item, row: bool, cross_def: Option<f32>, stretched: bool, own_width: bool) -> Option<f32> {
    let auto_margins = it.margin[0].is_none() || it.margin[2].is_none();
    if !row || !stretched || auto_margins || it.s.height.is_some() || !matches!(it.s.height_kw, 0 | 4) || (own_width && it.s.width.is_some()) {
        return None;
    }
    let (ph, pv) = (it.pad.h() + it.bd.h(), it.pad.v() + it.bd.v());
    let c = cross_def?;
    let h = clamp_h(&it.s, (c - it.margin[0].unwrap_or(0.0) - it.margin[2].unwrap_or(0.0) - pv).max(0.0), cross_def, pv);
    let r = super::grid::replaced_ratio(&cx.boxes[it.bx])?;
    Some(clamp_w(&it.s, h * r, 0.0, ph))
}

/// A table is never narrower than its min-content width (CSS 2.1 §17.5.2): the floor of its content width.
fn table_floor(cx: &mut Cx, it: &Item) -> f32 {
    if !matches!(cx.boxes[it.bx].kind, Kind::Table) {
        return 0.0;
    }
    intrinsic::content_widths(cx, it.bx).0
}

/// True when a child of `b` has a percentage height, min-height or max-height (or flex-basis, in a column).
fn pct_kids(cx: &Cx, b: BoxId) -> bool {
    let col = matches!(cx.boxes[b].style.display, Display::Flex | Display::InlineFlex) && !cx.boxes[b].style.flex_direction.is_row();
    cx.boxes[b].children.iter().any(|&k| {
        let s = &cx.boxes[k].style;
        s.height.is_some_and(|h| h.has_pct()) || s.min_height.has_pct() || s.max_height.is_some_and(|h| h.has_pct()) || (col && s.flex_basis.is_some_and(|v| v.has_pct()))
    })
}

/// The height a column item is laid out with: its flexed main size, unless that is just its content height (no
/// definite basis, no ratio, not grown, in a column of indefinite height, §9.8): then its children's percentages
/// stay auto.
fn column_main(it: &Item, main_avail: Option<f32>) -> Option<f32> {
    // (a definite basis: a length, or auto with a definite height; flex-basis: content is the content height)
    let basis = match it.s.flex_basis {
        Some(v) => resolve_opt(v, main_avail).is_some(),
        None => !it.s.flex_basis_content && spec_height(&it.s, None, it.pad.v() + it.bd.v()).is_some(),
    };
    // (shrunk below its content by the container's max-height it stays indefinite; its own min-height makes it definite)
    let auto = main_avail.is_none() && !basis && it.s.aspect_ratio.is_none() && it.target < it.base + 0.01;
    (!auto).then_some(it.target)
}

fn resolve_opt(v: Lp, base: Option<f32>) -> Option<f32> {
    v.resolve_opt(base)
}

/// Lays out an item's content at content width `w` (and a definite content height, if any); returns the
/// content height it needs. `cb_h` is the container's definite content height, for percentages.
fn layout_item(cx: &mut Cx, it: &Item, w: f32, spec_h: Option<f32>, cb_h: Option<f32>, positioned: Option<BoxId>) -> f32 {
    layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, w, spec_h, cb_h, positioned)
}

/// Lays out the content of a flex / grid item `k` (padding `pad`, border `bd`) at content width `w`, as a formatting
/// root; returns the content height it needs (or `spec_h`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_box_content(cx: &mut Cx, k: BoxId, s: &ComputedStyle, pad: Edges, bd: Edges, w: f32, spec_h: Option<f32>, cb_h: Option<f32>, positioned: Option<BoxId>) -> f32 {
    {
        let f = &mut cx.boxes[k].frame;
        f.padding = pad;
        f.border = bd;
        f.content.w = w;
    }
    cx.boxes[k].root = true;
    let positioned = if s.is_positioned() { Some(k) } else { positioned };
    match cx.boxes[k].kind {
        Kind::Replaced => {
            if let Some(h) = spec_h {
                return h;
            }
            let (iw, ih) = cx.boxes[k].intrinsic.unwrap_or((0.0, 0.0));
            // (A percentage height with nothing definite to resolve against is auto.)
            let auto_h = spec_height(s, cb_h, pad.v() + bd.v()).is_none();
            // aspect-ratio without `auto` (or with no natural ratio) replaces the picture's ratio.
            if auto_h
                && let Some((r, auto)) = s.aspect_ratio
                && r > 0.0
                && (!auto || iw <= 0.0 || ih <= 0.0)
            {
                return w / r;
            }
            if auto_h && iw > 0.0 && ih > 0.0 && !cx.boxes[k].no_ratio {
                return w * ih / iw;
            }
            replaced_size(&cx.boxes[k], w, cb_h).1
        }
        Kind::Table => match spec_h {
            // A definite height from the container (a stretched or flexed item) is the table's own while laid out.
            Some(h) if s.height.is_none_or(|v| v.resolve_opt(cb_h).is_none_or(|g| (g - h).abs() > 0.01)) => {
                let own = cx.boxes[k].style.clone();
                Rc::make_mut(&mut cx.boxes[k].style).height = Some(Lp::Px(h + pad.v() + bd.v()));
                let mark = cx.abs.len();
                let mut r = table::layout_table(cx, k, w, positioned, cb_h, false);
                // (captions are outside the table's height: the second time, they come out of it)
                if r > h + 0.01 {
                    cx.abs.truncate(mark);
                    Rc::make_mut(&mut cx.boxes[k].style).height = Some(Lp::Px((2.0 * h - r + pad.v() + bd.v()).max(0.0)));
                    r = table::layout_table(cx, k, w, positioned, cb_h, false);
                }
                cx.boxes[k].style = own;
                r
            }
            _ => table::layout_table(cx, k, w, positioned, cb_h, false),
        },
        _ => layout_root_content(cx, k, w, spec_h, positioned),
    }
}

/// The content-box width of an item on the cross axis of a column container (before stretching).
/// `room` is the width offered to each line (less than `w` under flex-line-count); percentages use `w`.
fn column_item_width(cx: &mut Cx, it: &Item, w: f32, room: f32, stretch: bool) -> f32 {
    let s = &it.s;
    let ph = it.pad.h() + it.bd.h();
    let avail = (room - it.m(1) - it.m(3) - ph).max(0.0);
    let spec = s.width.map(|v| lp(v, w)).map(|v| if s.border_box_sizing { (v - ph).max(0.0) } else { v });
    let v = match spec {
        Some(v) => v,
        None if stretch && it.margin[1].is_some() && it.margin[3].is_some() => avail,
        None if cx.boxes[it.bx].kind == Kind::Replaced => replaced_size(&cx.boxes[it.bx], w, None).0,
        None => shrink_to_fit(cx, it.bx, avail),
    };
    clamp_w(s, v, w, ph)
}

/// Lays out the items of flex container `b` (content width `w`, definite content height `spec_h` if any);
/// returns the content height.
pub fn layout_flex(cx: &mut Cx, b: BoxId, w: f32, spec_h: Option<f32>, positioned: Option<BoxId>) -> f32 {
    // Collapsed items (§4.4): laid out once as if visible, to find their lines' cross sizes; then again as
    // zero-size struts that keep those cross sizes.
    let collapsed = cx.boxes[b].children.iter().any(|&k| {
        let s = &cx.boxes[k].style;
        s.collapse && !matches!(s.position, Position::Absolute | Position::Fixed)
    });
    if !collapsed {
        return flex_pass(cx, b, w, spec_h, positioned, None).0;
    }
    let mark = cx.abs.len();
    let struts = flex_pass(cx, b, w, spec_h, positioned, None).1;
    cx.abs.truncate(mark);
    flex_pass(cx, b, w, spec_h, positioned, Some(&struts)).0
}

/// One flex layout; `struts`: the collapsed items' strut cross sizes (None: the first pass, which returns them).
#[inline(never)]
fn flex_pass(cx: &mut Cx, b: BoxId, w: f32, spec_h: Option<f32>, positioned: Option<BoxId>, struts: Option<&[(BoxId, f32)]>) -> (f32, Vec<(BoxId, f32)>) {
    cx.boxes[b].root = true;
    // Items are painted (and laid out) in order-modified document order (Flexbox §5.4, Grid §9).
    let mut kids = core::mem::take(&mut cx.boxes[b].children);
    kids.sort_by_key(|&k| cx.boxes[k].style.order);
    cx.boxes[b].children = kids;
    let cs = cx.boxes[b].style.clone();
    let row = cs.flex_direction.is_row();
    let reverse = cs.flex_direction.is_reverse();
    let wrap_rev = cs.flex_wrap == FlexWrap::WrapReverse;
    let (ms, me, mut c_s, mut c_e) = match (row, reverse) {
        (true, false) => (3, 1, 0, 2),
        (true, true) => (1, 3, 0, 2),
        (false, false) => (0, 2, 3, 1),
        (false, true) => (2, 0, 3, 1),
    };
    if wrap_rev {
        core::mem::swap(&mut c_s, &mut c_e);
    }
    let ax = Axes { row, ms, me, cs: c_s, ce: c_e };
    let main_avail = if row { Some(w) } else { spec_h };
    let cross_def = if row { spec_h } else { Some(w) };
    let col_gap = cs.column_gap.map_or(0.0, |g| lp(g, w));
    let row_gap = cs.row_gap.and_then(|g| resolve_opt(g, spec_h)).unwrap_or(0.0);
    let (gap_main, gap_cross) = if row { (col_gap, row_gap) } else { (row_gap, col_gap) };

    // The items, in `order` (a stable sort keeps the document order among equals).
    let mut items: Vec<Item> = Vec::new();
    for k in cx.boxes[b].children.clone() {
        let s = cx.boxes[k].style.clone();
        if matches!(s.position, Position::Absolute | Position::Fixed) {
            // Its static position: as if it were the sole flex item (§4.1): justify-content on the main axis,
            // align-self on the cross axis, in the content box.
            let fs = |flipped: bool| if flipped { 1.0 } else { 0.0 };
            let main = match cs.justify_content {
                Align::Center | Align::SpaceAround | Align::SpaceEvenly => 0.5,
                Align::End => 1.0,
                Align::FlexEnd => 1.0 - fs(reverse),
                Align::FlexStart => fs(reverse),
                _ => 0.0,
            };
            let own = if s.align_self == Align::Auto { cs.align_items } else { s.align_self };
            let cross = match own {
                Align::Center => 0.5,
                Align::End | Align::SelfEnd | Align::LastBaseline => 1.0,
                Align::Start | Align::SelfStart => 0.0,
                Align::FlexEnd => 1.0 - fs(wrap_rev),
                _ => fs(wrap_rev),
            };
            let main = (main, false);
            let cross = (cross, s.self_safe & 1 != 0);
            let (mut hx, vy) = if row { (main, cross) } else { (cross, main) };
            // Right to left: the horizontal start is the right edge.
            if cs.rtl {
                hx.0 = 1.0 - hx.0;
            }
            let align = Some((hx, vy));
            cx.abs.push(AbsPending { bx: k, origin: Some(b), sx: 0.0, sy: 0.0, rtl_w: None, cb: if s.position == Position::Fixed { None } else { positioned }, area: None, align });
            continue;
        }
        let (pad, bd) = edges(&s, w);
        let margin = [0, 1, 2, 3].map(|i| s.margin[i].map(|m| lp(m, w)));
        let strut = struts.and_then(|v| v.iter().find(|x| x.0 == k)).map(|x| x.1);
        // (a strut has no size of its own)
        let (pad, bd, margin) = if strut.is_some() { (Edges::default(), Edges::default(), [Some(0.0); 4]) } else { (pad, bd, margin) };
        items.push(Item {
            bx: k,
            s,
            pad,
            bd,
            margin,
            base: 0.0,
            hypo: 0.0,
            min: 0.0,
            max: f32::INFINITY,
            target: 0.0,
            frozen: false,
            cross: 0.0,
            asc: None,
            main_pos: 0.0,
            cross_pos: 0.0,
            abs_mark: 0,
            strut,
        });
    }
    items.sort_by_key(|it| it.s.order);

    // Column containers: the items' widths come first (their heights depend on them).
    let single = cs.flex_wrap == FlexWrap::NoWrap || cs.webkit_box;
    if !row {
        // flex-line-count N shares the width among N lines (Flexbox 2 §6.1).
        let n = cs.flex_line_count.max(1) as f32;
        let room = if single { w } else { ((w - gap_cross * (n - 1.0)) / n).max(0.0) };
        for it in items.iter_mut() {
            let stretch = single && align_of(&it.s, &cs) == Align::Stretch;
            it.cross = column_item_width(cx, it, w, room, stretch).max(table_floor(cx, it));
        }
    }

    // Flex base sizes, hypothetical main sizes, min / max (§9.2 step 3, §4.5).
    for it in items.iter_mut() {
        if it.strut.is_some() {
            (it.base, it.hypo, it.min, it.max) = (0.0, 0.0, 0.0, 0.0);
            continue;
        }
        let s = it.s.clone();
        let pb = it.main_pb(ax);
        let adj = |v: f32| if s.border_box_sizing { (v - pb).max(0.0) } else { v };
        let size_prop = if row { s.width } else { s.height };
        let definite = |v: Option<Lp>| v.and_then(|v| resolve_opt(v, main_avail)).map(adj);
        let spec_main = definite(size_prop);
        let mut content_main: Option<f32> = None;
        // (A table's height leaves out its captions: in a column, its laid-out height, captions in, is its size.)
        let table_col = !row && matches!(cx.boxes[it.bx].kind, Kind::Table);
        let mut content = |cx: &mut Cx, it: &Item| -> f32 {
            if let Some(c) = content_main {
                return c;
            }
            let c = if row {
                if cx.boxes[it.bx].kind == Kind::Replaced {
                    replaced_size(&cx.boxes[it.bx], w, cross_def).0
                } else {
                    intrinsic::content_widths(cx, it.bx).1
                }
            } else {
                let mark = cx.abs.len();
                let h = layout_item(cx, it, it.cross, spec_height(&it.s, None, it.pad.v() + it.bd.v()), None, positioned);
                cx.abs.truncate(mark);
                h
            };
            content_main = Some(c);
            c
        };
        // fit-content(L): L within the content's min and max; stretch(L): the margin box fills L (Sizing 4 §5).
        // (an auto basis takes width: fit-content(L) the same way)
        let auto_fit = (row && s.flex_basis.is_none() && !s.flex_basis_content && s.width_kw == 3).then_some(s.fit_limit).flatten();
        let basis_fn = s.flex_basis_fn.or(auto_fit.map(|l| (1, l))).and_then(|(k, l)| resolve_opt(l, main_avail).map(|v| (k, v)));
        let out = it.m(ax.ms) + it.m(ax.me) + pb;
        it.base = match s.flex_basis.and_then(|v| resolve_opt(v, main_avail)) {
            _ if let Some((1, v)) = basis_fn => {
                let (mn, mx) = if row { intrinsic::content_widths(cx, it.bx) } else { (content(cx, it), content(cx, it)) };
                (v - out).max(mn).min(mx.max(mn))
            }
            _ if let Some((_, v)) = basis_fn => (v - out).max(0.0),
            Some(v) => adj(v),
            // flex-basis: content is the content size: a ratio through a definite cross size, else the max-content.
            // (a percentage of an indefinite main size is content, §7.2.3)
            None if s.flex_basis_content || s.flex_basis.is_some() => {
                let pv = it.pad.v() + it.bd.v();
                let cross = if row { spec_height(&s, cross_def, pv) } else { s.width.map(|v| lp(v, w)).map(|v| if s.border_box_sizing { (v - it.pad.h() - it.bd.h()).max(0.0) } else { v }) };
                match (s.aspect_ratio, cross) {
                    (Some((r, _)), Some(c)) if r > 0.0 && cx.boxes[it.bx].kind != Kind::Replaced => if row { c * r } else { c / r },
                    _ => match ratio_main(cx, it, row, cross_def, single && align_of(&it.s, &cs) == Align::Stretch) {
                        Some(v) => v,
                        None => content(cx, it),
                    },
                }
            }
            None => match spec_main {
                Some(_) if table_col => content(cx, it),
                Some(v) => v,
                // aspect-ratio with a definite cross size gives the main size (§9.2 step 3B).
                None => match ratio_main(cx, it, row, cross_def, single && align_of(&it.s, &cs) == Align::Stretch) {
                    Some(v) => v,
                    None => content(cx, it),
                },
            },
        };
        // max-* and min-* (min-*: auto is the automatic minimum, §4.5).
        let (max_p, min_p, min_auto, ov) =
            if row { (s.max_width, s.min_width, s.min_width_auto, s.overflow_x) } else { (s.max_height, s.min_height, s.min_height_auto, s.overflow_y) };
        it.max = max_p.and_then(|v| resolve_opt(v, main_avail)).map(adj).unwrap_or(f32::INFINITY);
        it.min = if min_auto && matches!(ov, Overflow::Visible | Overflow::Clip) {
            let c = if row {
                if cx.boxes[it.bx].kind == Kind::Replaced {
                    let pv = it.pad.v() + it.bd.v();
                    stretched_replaced_width(cx, it, row, cross_def, single && align_of(&it.s, &cs) == Align::Stretch, true)
                        // (the content size, §4.5: a definite height through the ratio, else the natural width,
                        // either within the min / max height through the ratio)
                        .or_else(|| {
                            let r = super::grid::replaced_ratio(&cx.boxes[it.bx])?;
                            let h = match spec_height(&it.s, cross_def, pv) {
                                Some(h) => h,
                                None => cx.boxes[it.bx].intrinsic.filter(|_| !cx.boxes[it.bx].fills).map(|n| n.0).filter(|v| *v > 0.0)? / r,
                            };
                            Some(clamp_h(&it.s, h, cross_def, pv) * r)
                        })
                        .unwrap_or_else(|| replaced_size(&cx.boxes[it.bx], w, cross_def).0)
                } else {
                    intrinsic::content_widths(cx, it.bx).0
                }
            } else if cx.boxes[it.bx].kind == Kind::Replaced
                && let Some(r) = super::grid::replaced_ratio(&cx.boxes[it.bx]).filter(|r| *r > 0.0)
            {
                // A replaced item's content size: its width through its ratio (§4.5).
                it.cross / r
            } else {
                content(cx, it)
            };
            let c = match spec_main.filter(|_| !table_col) {
                Some(v) => c.min(v),
                None => c,
            };
            c.min(it.max)
        } else {
            resolve_opt(min_p, main_avail).map(adj).unwrap_or(0.0)
        };
        // min-height: min-content (and its kin) in a column is the content height, whatever the overflow.
        if !row && s.min_height_kw != 0 {
            it.min = content(cx, it);
        }
        if row {
            it.min = it.min.max(table_floor(cx, it));
        }
        it.hypo = it.base.min(it.max).max(it.min);
    }

    // Lines (§9.3).
    let outers: Vec<f32> = items.iter().map(|it| it.outer_main(ax, it.hypo)).collect();
    // A balanced column of auto height takes the shortest length that fits its items on flex-line-count lines.
    let def_main = main_avail;
    let mut clamped_col = None;
    let mut main_avail = match main_avail {
        None if cs.flex_balance && !cs.webkit_box && !single && cs.flex_line_count > 1 => {
            Some(balanced_length(&outers, gap_main, cs.flex_line_count as usize))
        }
        // A column of auto height past its max-height (or short of its min-height) flexes in that size (§9.2
        // step 4), which stays indefinite for the items' children.
        None if !row => {
            let pv = if cs.border_box_sizing { let (p, bd) = edges(&cs, w); p.v() + bd.v() } else { 0.0 };
            let px = |v: Option<Lp>| v.and_then(|v| resolve_opt(v, None)).map(|v| (v - pv).max(0.0));
            let (mn, mx) = (px(Some(cs.min_height)).unwrap_or(0.0), px(cs.max_height).unwrap_or(f32::INFINITY));
            let sum = outers.iter().sum::<f32>() + gap_main * outers.len().saturating_sub(1) as f32;
            clamped_col = Some((mn, mx));
            (sum > mx + 0.01 || sum < mn - 0.01).then(|| sum.min(mx).max(mn))
        }
        m => m,
    };
    let collect = |limit: Option<f32>| -> Vec<(usize, usize)> {
        let mut lines = Vec::new();
        let mut start = 0;
        let mut used = 0.0f32;
        for (i, &o) in outers.iter().enumerate() {
            let breaks = !single && i > start && limit.is_some_and(|a| used + gap_main + o > a + 0.01);
            if breaks {
                lines.push((start, i));
                start = i;
                used = o;
            } else {
                used += if i > start { gap_main + o } else { o };
            }
        }
        if !outers.is_empty() {
            lines.push((start, outers.len()));
        }
        lines
    };
    let mut lines = collect(main_avail);
    // Wrapped at its max-height, a multi-line column of auto height is as long as its longest line (within its
    // min / max height), not the max-height itself.
    if let (Some((mn, mx)), Some(_), false) = (clamped_col, main_avail, single) {
        let longest = lines
            .iter()
            .map(|&(a, b)| outers[a..b].iter().sum::<f32>() + gap_main * (b - a).saturating_sub(1) as f32)
            .fold(0.0f32, f32::max);
        main_avail = Some(longest.min(mx).max(mn));
    }
    // flex-wrap: balance (Flexbox 2 §9.3, §9.7): as many lines as greedy wrapping (at least flex-line-count, at
    // most one per item), split to minimize the sum of squared gaps between each line and the container, ties
    // going to the earlier lines holding more items. Sizes are floored at zero; a legacy -webkit-box never balances.
    if cs.flex_balance
        && !cs.webkit_box
        && !single
        && let Some(avail) = main_avail
        && outers.len() <= 400
    {
        let sizes: Vec<f32> = outers.iter().map(|o| o.max(0.0)).collect();
        let n = sizes.len();
        let mut greedy = if n > 0 { 1 } else { 0 };
        let mut used = 0.0f32;
        for (i, &o) in sizes.iter().enumerate() {
            if i > 0 && used + gap_main + o > avail + 0.01 {
                greedy += 1;
                used = o;
            } else {
                used += if i > 0 { gap_main + o } else { o };
            }
        }
        let k = greedy.max(cs.flex_line_count as usize).min(n);
        if k > 0 {
            let mut pre = alloc::vec![0.0f32; n + 1];
            for i in 0..n {
                pre[i + 1] = pre[i] + sizes[i];
            }
            // The size of the line holding items a..b, or None when it overflows with more than one item.
            let line = |a: usize, b: usize| {
                let len = pre[b] - pre[a] + gap_main * (b - a - 1) as f32;
                (b - a == 1 || len <= avail + 0.01).then(|| (avail - len) * (avail - len))
            };
            // best[j][i]: the least error putting items i.. on j lines, with the end of the first line.
            let mut best = alloc::vec![alloc::vec![(f32::INFINITY, n); n + 1]; k + 1];
            best[0][n] = (0.0, n);
            for j in 1..=k {
                for i in (0..n).rev() {
                    for e in (i + 1..=n).rev() {
                        let rest = best[j - 1][e].0;
                        if !rest.is_finite() {
                            continue;
                        }
                        let Some(c) = line(i, e) else { continue };
                        if c + rest < best[j][i].0 - 1e-3 {
                            best[j][i] = (c + rest, e);
                        }
                    }
                }
            }
            if best[k][0].0.is_finite() {
                lines.clear();
                let (mut i, mut j) = (0, k);
                while j > 0 {
                    let e = best[j][i].1;
                    lines.push((i, e));
                    i = e;
                    j -= 1;
                }
            }
        }
    }

    // Flexible lengths (§9.7), line by line.
    for &(a, z) in &lines {
        let line = &mut items[a..z];
        let gaps = gap_main * (line.len().saturating_sub(1)) as f32;
        let used: f32 = line.iter().map(|it| it.outer_main(ax, it.hypo)).sum::<f32>() + gaps;
        let Some(avail) = main_avail else {
            for it in line.iter_mut() {
                it.target = it.hypo;
            }
            continue;
        };
        let grow = used < avail;
        for it in line.iter_mut() {
            let factor = (if grow { it.s.flex_grow } else { it.s.flex_shrink }).min(1e30);
            it.frozen = factor == 0.0 || (grow && it.base > it.hypo) || (!grow && it.base < it.hypo);
            it.target = if it.frozen { it.hypo } else { it.base };
        }
        let free_of = |line: &[Item]| {
            avail - gaps - line.iter().map(|it| it.outer_main(ax, if it.frozen { it.target } else { it.base })).sum::<f32>()
        };
        let initial_free = free_of(line);
        for _ in 0..=line.len() {
            if line.iter().all(|it| it.frozen) {
                break;
            }
            let mut free = free_of(line);
            // (calc(infinity) factors are capped so that their sums and ratios stay finite)
            let factors: f32 = line.iter().filter(|it| !it.frozen).map(|it| (if grow { it.s.flex_grow } else { it.s.flex_shrink }).min(1e30)).sum();
            if factors < 1.0 {
                let x = initial_free * factors;
                if x.abs() < free.abs() {
                    free = x;
                }
            }
            if grow {
                for it in line.iter_mut().filter(|it| !it.frozen) {
                    it.target = it.base + if factors > 0.0 { free * it.s.flex_grow.min(1e30) / factors } else { 0.0 };
                }
            } else {
                let scaled: f32 = line.iter().filter(|it| !it.frozen).map(|it| it.s.flex_shrink.min(1e30) * it.base).sum();
                for it in line.iter_mut().filter(|it| !it.frozen) {
                    it.target = it.base + if scaled > 0.0 { free * it.s.flex_shrink.min(1e30) * it.base / scaled } else { 0.0 };
                }
            }
            // Fix min / max violations; freeze the ones of the total violation's sign.
            let mut total = 0.0;
            let mut viol = alloc::vec![0.0f32; line.len()];
            for (i, it) in line.iter_mut().enumerate() {
                if it.frozen {
                    continue;
                }
                let c = it.target.min(it.max).max(it.min).max(0.0);
                viol[i] = c - it.target;
                total += viol[i];
                it.target = c;
            }
            for (i, it) in line.iter_mut().enumerate() {
                if it.frozen {
                    continue;
                }
                if total.abs() < 0.001 || (total > 0.0 && viol[i] > 0.0) || (total < 0.0 && viol[i] < 0.0) {
                    it.frozen = true;
                }
            }
        }
    }

    // Hypothetical cross sizes (§9.4): lay the items out at their main sizes.
    for it in items.iter_mut() {
        it.abs_mark = cx.abs.len();
        let pv = it.pad.v() + it.bd.v();
        if row {
            let spec = spec_height(&it.s, cross_def, pv).or_else(|| {
                (cx.boxes[it.bx].kind != Kind::Replaced).then(|| super::block::ratio_height(&it.s, it.target, it.pad.h() + it.bd.h(), pv)).flatten()
            });
            let h = layout_item(cx, it, it.target, spec, cross_def, positioned);
            it.cross = clamp_h(&it.s, spec.unwrap_or(h), cross_def, pv);
            let fb = cx.boxes[it.bx].first_baseline;
            let top = it.m(0) + it.bd.top + it.pad.top;
            it.asc = Some(top + fb.unwrap_or(it.cross + it.pad.bottom + it.bd.bottom));
        } else {
            layout_item(cx, it, it.cross, column_main(it, def_main), main_avail, positioned);
        }
    }

    // Line cross sizes (§9.4 steps 8–9).
    let baseline_of = |it: &Item| row && !wrap_rev && matches!(align_of(&it.s, &cs), Align::Baseline | Align::LastBaseline) && it.margin[0].is_some() && it.margin[2].is_some();
    let mut line_cross: Vec<f32> = Vec::new();
    let mut line_asc: Vec<f32> = Vec::new();
    for &(a, z) in &lines {
        let (mut outer, mut asc, mut desc) = (0.0f32, 0.0f32, 0.0f32);
        for it in &items[a..z] {
            if let Some(c) = it.strut {
                outer = outer.max(c);
            } else if baseline_of(it) {
                let a = it.asc.unwrap_or(0.0);
                asc = asc.max(a);
                desc = desc.max(it.outer_cross(ax) - a);
            } else {
                outer = outer.max(it.outer_cross(ax));
            }
        }
        line_asc.push(asc);
        line_cross.push(outer.max(asc + desc));
    }
    if single && let (Some(c), Some(l)) = (cross_def, line_cross.first_mut()) {
        *l = c;
    } else if single && let Some(l) = line_cross.first_mut() {
        // A single line is clamped by the container's min / max height (§9.4 step 8).
        let pv = if cs.border_box_sizing { let (p, bd) = edges(&cs, w); p.v() + bd.v() } else { 0.0 };
        let px = |v: Option<Lp>| v.and_then(|v| resolve_opt(v, None)).map(|v| (v - pv).max(0.0));
        *l = l.min(px(cs.max_height).unwrap_or(f32::INFINITY)).max(px(Some(cs.min_height)).unwrap_or(0.0));
    }

    // align-content (§9.4 step 15 and §8.4): the free cross space between / inside the lines.
    let mut line_pos: Vec<f32> = alloc::vec![0.0; lines.len()];
    {
        let n = lines.len();
        let total: f32 = line_cross.iter().sum::<f32>() + gap_cross * n.saturating_sub(1) as f32;
        let free = cross_def.map_or(0.0, |c| c - total);
        let mut ac = cs.align_content;
        if wrap_rev {
            ac = match ac {
                Align::Start => Align::End,
                Align::End => Align::Start,
                a => a,
            };
        }
        let (mut off, mut between) = (0.0, 0.0);
        if !single && n > 0 && free < 0.0 && cs.content_safe & 1 != 0 {
            // safe: overflowing lines start at the container's start edge (Box Alignment 3 §4.4).
            off = if wrap_rev { free } else { 0.0 };
        } else if !single && n > 0 {
            match ac {
                Align::Normal | Align::Stretch if free > 0.0 => {
                    for l in line_cross.iter_mut() {
                        *l += free / n as f32;
                    }
                }
                Align::End | Align::FlexEnd => off = free,
                Align::Center => off = free / 2.0,
                Align::SpaceBetween if n > 1 && free > 0.0 => between = free / (n - 1) as f32,
                Align::SpaceAround if free > 0.0 => {
                    between = free / n as f32;
                    off = between / 2.0;
                }
                Align::SpaceEvenly if free > 0.0 => {
                    between = free / (n + 1) as f32;
                    off = between;
                }
                // Overflowing lines fall back to safe flex-start / safe center: the cross-start edge.
                Align::SpaceBetween | Align::SpaceAround | Align::SpaceEvenly => off = if wrap_rev { free } else { 0.0 },
                _ => {}
            }
        }
        let mut y = off;
        for (i, p) in line_pos.iter_mut().enumerate() {
            *p = y;
            y += line_cross[i] + gap_cross + between;
        }
    }
    let cross_total = cross_def.unwrap_or_else(|| line_cross.iter().sum::<f32>() + gap_cross * lines.len().saturating_sub(1) as f32);

    // Main size of the container (an indefinite column takes its longest line).
    let main_size = main_avail.unwrap_or_else(|| {
        lines.iter().map(|&(a, z)| items[a..z].iter().map(|it| it.outer_main(ax, it.target)).sum::<f32>() + gap_main * (z - a).saturating_sub(1) as f32).fold(0.0, f32::max)
    });

    for (li, &(a, z)) in lines.iter().enumerate() {
        // Stretch, then cross alignment inside the line (§9.4 step 11, §8.3).
        let lc = line_cross[li];
        for it in &mut items[a..z] {
            let al = align_of(&it.s, &cs);
            let cross_auto = if row { it.s.height.is_none() && matches!(it.s.height_kw, 0 | 4) } else { it.s.width.is_none() && matches!(it.s.width_kw, 0 | 4) };
            if al == Align::Stretch && cross_auto && it.strut.is_none() && it.margin[ax.cs].is_some() && it.margin[ax.ce].is_some() {
                let pb = it.cross_pb(ax);
                let want = (lc - it.m(ax.cs) - it.m(ax.ce) - pb).max(0.0);
                let c = if row { clamp_h(&it.s, want, cross_def, pb) } else { clamp_w(&it.s, want, w, pb).max(table_floor(cx, it)) };
                // (children with percentage heights see the stretched size as definite even when it is unchanged)
                if (c - it.cross).abs() > 0.01 || (row && pct_kids(cx, it.bx)) {
                    it.cross = c;
                    // Nested flex containers (and column items, whose width changed, and boxes whose children have
                    // percentage heights) are laid out again at the new size.
                    // (a table or grid too: its rows share the stretched height)
                    let nested = matches!(it.s.display, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid) || matches!(cx.boxes[it.bx].kind, Kind::Table);
                    if !row || nested || pct_kids(cx, it.bx) {
                        cx.abs.truncate(it.abs_mark.min(cx.abs.len()));
                        if row {
                            layout_item(cx, it, it.target, Some(c), cross_def, positioned);
                        } else {
                            layout_item(cx, it, c, column_main(it, def_main), main_avail, positioned);
                        }
                    }
                }
            }
            let free = lc - it.outer_cross(ax);
            let (auto_s, auto_e) = (it.margin[ax.cs].is_none(), it.margin[ax.ce].is_none());
            let off = if auto_s || auto_e {
                let f = free.max(0.0);
                match (auto_s, auto_e) {
                    (true, true) => {
                        it.margin[ax.cs] = Some(f / 2.0);
                        it.margin[ax.ce] = Some(f / 2.0);
                    }
                    (true, false) => it.margin[ax.cs] = Some(f),
                    _ => it.margin[ax.ce] = Some(f),
                }
                0.0
            } else {
                // `start` / `end` are the physical sides; the flow's cross start is the bottom / right under wrap-reverse.
                let al = match (al, wrap_rev) {
                    (Align::Start | Align::SelfStart, true) => Align::FlexEnd,
                    (Align::End | Align::SelfEnd, true) => Align::FlexStart,
                    (a, _) => a,
                };
                let safe = if it.s.align_self == Align::Auto || cs.webkit_box { cs.content_safe & 4 != 0 } else { it.s.self_safe & 1 != 0 };
                match al {
                    // safe: an overflowing item starts at the line's start edge.
                    _ if safe && free < 0.0 => if wrap_rev { free } else { 0.0 },
                    Align::End | Align::SelfEnd | Align::FlexEnd => free,
                    Align::Center => free / 2.0,
                    Align::Baseline | Align::LastBaseline if baseline_of(it) => line_asc[li] - it.asc.unwrap_or(0.0),
                    _ => 0.0,
                }
            };
            it.cross_pos = line_pos[li] + off;
        }

        // Main axis: auto margins, then justify-content (§9.5).
        let line = &mut items[a..z];
        let n = line.len();
        let gaps = gap_main * n.saturating_sub(1) as f32;
        let free = main_size - gaps - line.iter().map(|it| it.outer_main(ax, it.target)).sum::<f32>();
        let autos = line.iter().map(|it| it.margin[ax.ms].is_none() as usize + it.margin[ax.me].is_none() as usize).sum::<usize>();
        let (mut off, mut between) = (0.0, 0.0);
        if autos > 0 {
            let share = free.max(0.0) / autos as f32;
            for it in line.iter_mut() {
                for side in [ax.ms, ax.me] {
                    if it.margin[side].is_none() {
                        it.margin[side] = Some(share);
                    }
                }
            }
        } else {
            // left / right name the horizontal axis: on a column's main axis they mean start (Box Alignment 3 §5.1).
            let jv = if !row && cs.content_safe & 8 != 0 { Align::Start } else { cs.justify_content };
            let jc = match (jv, reverse) {
                (Align::Start, true) => Align::FlexEnd,
                (Align::End, true) => Align::FlexStart,
                (j, _) => j,
            };
            match jc {
                // safe: an overflowing line starts at the container's start edge.
                _ if free < 0.0 && cs.content_safe & 2 != 0 => off = if reverse { free } else { 0.0 },
                Align::End | Align::FlexEnd => off = free,
                Align::Center => off = free / 2.0,
                Align::SpaceBetween if n > 1 && free > 0.0 => between = free / (n - 1) as f32,
                Align::SpaceAround if free > 0.0 => {
                    between = free / n as f32;
                    off = between / 2.0;
                }
                Align::SpaceEvenly if free > 0.0 => {
                    between = free / (n + 1) as f32;
                    off = between;
                }
                // The distributed values fall back to safe flex-start (space-between) or safe center
                // (Flexbox §8.2): a single item centres, an overflowing line starts at the main-start edge.
                Align::SpaceBetween | Align::SpaceAround | Align::SpaceEvenly => off = 0.0,
                _ => {}
            }
        }
        let mut p = off;
        for it in line.iter_mut() {
            it.main_pos = p;
            p += it.outer_main(ax, it.target) + gap_main + between;
        }
    }

    // Physical positions (mirrored for the reverse directions), relative to the container's content box.
    let mut first_baseline = None;
    for it in &items {
        let om = it.outer_main(ax, it.target);
        let oc = it.outer_cross(ax);
        let pm = if reverse { main_size - it.main_pos - om } else { it.main_pos };
        let pc = if wrap_rev { cross_total - it.cross_pos - oc } else { it.cross_pos };
        let (x, y, cw, ch) = if row { (pm, pc, it.target, it.cross) } else { (pc, pm, it.cross, it.target) };
        let f = &mut cx.boxes[it.bx].frame;
        f.margin = Edges { top: it.m(0), right: it.m(1), bottom: it.m(2), left: it.m(3) };
        f.padding = it.pad;
        f.border = it.bd;
        f.content.x = x + it.m(3) + it.bd.left + it.pad.left;
        f.content.y = y + it.m(0) + it.bd.top + it.pad.top;
        f.content.w = cw;
        f.content.h = ch;
        if first_baseline.is_none() {
            let top = f.content.y;
            first_baseline = Some(top + cx.boxes[it.bx].first_baseline.unwrap_or(ch + it.pad.bottom + it.bd.bottom));
        }
    }
    if cs.rtl {
        super::grid::mirror_items(cx, b, w);
    }
    cx.boxes[b].first_baseline = first_baseline;
    cx.boxes[b].last_baseline = first_baseline;
    // The first pass gives each collapsed item its line's cross size (after the lines are stretched).
    let mut found = Vec::new();
    if struts.is_none() {
        for (li, &(a, z)) in lines.iter().enumerate() {
            found.extend(items[a..z].iter().filter(|it| it.s.collapse).map(|it| (it.bx, line_cross[li])));
        }
    }
    (if row { cross_total } else { main_size }, found)
}

/// (min-content, max-content) of a flex container's content box (CSS Flexbox 1 §9.9.1, simplified):
/// a row adds its items' contributions (a wrapping row's minimum is its largest item); a column takes the largest.
pub fn intrinsic_widths(cx: &mut Cx, b: BoxId) -> (f32, f32) {
    let cs = cx.boxes[b].style.clone();
    let row = cs.flex_direction.is_row();
    let gap = if row { cs.column_gap.map_or(0.0, |g| if let Lp::Px(v) = g { v } else { 0.0 }) } else { 0.0 };
    let (mut mn, mut mx) = (0.0f32, 0.0f32);
    let mut n = 0;
    let mut maxes = Vec::new();
    let mut col_items: Vec<(f32, f32, Option<f32>, i32)> = Vec::new();
    for k in cx.boxes[b].children.clone() {
        // (a collapsed item in a row is a strut: no width)
        if matches!(cx.boxes[k].style.position, Position::Absolute | Position::Fixed) || (row && cx.boxes[k].style.collapse) {
            continue;
        }
        // In a single line of definite height, an item stretched to it (or with a percentage height of it) has that
        // height while measured: content sized through a ratio sees it.
        let given = cx.icb_h.filter(|_| row && cs.flex_wrap == FlexWrap::NoWrap).and_then(|cross| {
            let ks = &cx.boxes[k].style;
            let (p, bd) = edges(ks, 0.0);
            let pv = p.v() + bd.v();
            if ks.height.is_some_and(|h| h.has_pct()) {
                spec_height(ks, Some(cross), pv)
            } else if ks.height.is_none() && matches!(ks.height_kw, 0 | 4) && align_of(ks, &cs) == Align::Stretch && ks.margin[0].is_some() && ks.margin[2].is_some() {
                Some((cross - lp(ks.margin[0].unwrap_or(Lp::Px(0.0)), 0.0) - lp(ks.margin[2].unwrap_or(Lp::Px(0.0)), 0.0) - pv).max(0.0))
            } else {
                None
            }
        });
        let saved = cx.given_h;
        if let Some(g) = given {
            cx.given_h = Some((k, g));
        }
        // A stretched replaced item is measured as if that height were its own.
        let stretched_img = given.is_some() && matches!(cx.boxes[k].kind, Kind::Replaced) && cx.boxes[k].style.height.is_none();
        let own = cx.boxes[k].style.clone();
        if let (true, Some(g)) = (stretched_img, given) {
            let pv = if own.border_box_sizing { let (p, bd) = edges(&own, 0.0); p.v() + bd.v() } else { 0.0 };
            Rc::make_mut(&mut cx.boxes[k].style).height = Some(Lp::Px(g + pv));
            cx.widths.remove(&k);
        }
        let (mut a, mut z) = intrinsic::margin_box_widths(cx, k);
        if stretched_img {
            cx.boxes[k].style = own;
            cx.widths.remove(&k);
        }
        cx.given_h = saved;
        // An inflexible row item with a fixed basis is that wide (at least its automatic minimum), whatever its
        // content (§9.9.1).
        let ks = &cx.boxes[k].style;
        if row && ks.flex_grow == 0.0 && ks.flex_shrink == 0.0 && let Some(Lp::Px(v)) = ks.flex_basis {
            let (p, bd) = edges(ks, 0.0);
            let inner = if ks.border_box_sizing { (v - p.h() - bd.h()).max(0.0) } else { v };
            let ms = |i: usize| ks.margin[i].map_or(0.0, |m| lp(m, 0.0));
            let fixed = inner + p.h() + bd.h() + ms(1) + ms(3);
            let auto_min = ks.min_width_auto && matches!(ks.overflow_x, Overflow::Visible | Overflow::Clip);
            a = if auto_min { fixed.max(a) } else { fixed };
            z = a;
        }
        maxes.push(z);
        // (a column item's outer main size, when fixed: its basis or its height)
        let ks = &cx.boxes[k].style;
        let (p, bd) = edges(ks, 0.0);
        let main = match (ks.flex_basis, ks.height) {
            (Some(Lp::Px(v)), _) | (None, Some(Lp::Px(v))) => {
                let inner = if ks.border_box_sizing { (v - p.v() - bd.v()).max(0.0) } else { v };
                let ms = |i: usize| ks.margin[i].map_or(0.0, |m| lp(m, 0.0));
                Some(inner + p.v() + bd.v() + ms(0) + ms(2))
            }
            _ => None,
        };
        col_items.push((a, z, main, ks.order));
        if row {
            mn = if cs.flex_wrap == FlexWrap::NoWrap { mn + a } else { mn.max(a) };
            mx += z;
        } else {
            mn = mn.max(a);
            mx = mx.max(z);
        }
        n += 1;
    }
    // A balanced container with flex-line-count N: at most N lines, as narrow as they can be.
    let lines = cs.flex_line_count as usize;
    if cs.flex_balance && !cs.webkit_box && cs.flex_wrap != FlexWrap::NoWrap && lines > 1 && n > 0 {
        if row {
            return (mn, balanced_length(&maxes, gap, lines).max(mn));
        }
        let k = lines.min(n) as f32;
        let g = cs.column_gap.map_or(0.0, |g| if let Lp::Px(v) = g { v } else { 0.0 });
        return (mn, mx * k + g * (k - 1.0));
    }
    // A wrapping column of definite height: its lines break where the height runs out; they sit side by side.
    if !row && cs.flex_wrap != FlexWrap::NoWrap && !cs.webkit_box && n > 1
        && let Some(h) = cx.icb_h.or_else(|| {
            // (an indefinite height breaks at its max-height)
            let (p, bd) = edges(&cs, 0.0);
            cs.max_height.and_then(|m| if let Lp::Px(v) = m { Some(if cs.border_box_sizing { (v - p.v() - bd.v()).max(0.0) } else { v }) } else { None })
        })
        && col_items.iter().all(|c| c.2.is_some())
    {
        // (in order-modified document order)
        col_items.sort_by_key(|c| c.3);
        let row_gap = cs.row_gap.map_or(0.0, |g| if let Lp::Px(v) = g { v } else { 0.0 });
        let col_gap = cs.column_gap.map_or(0.0, |g| if let Lp::Px(v) = g { v } else { 0.0 });
        let (mut used, mut line_a, mut line_z, mut tot_a, mut tot_z, mut lines) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0);
        for (i, &(a, z, m, _)) in col_items.iter().enumerate() {
            let m = m.unwrap_or(0.0);
            if i > 0 && used + row_gap + m > h + 1e-4 {
                tot_a += line_a;
                tot_z += line_z;
                lines += 1;
                (used, line_a, line_z) = (m, a, z);
            } else {
                used += if i > 0 { row_gap + m } else { m };
                line_a = line_a.max(a);
                line_z = line_z.max(z);
            }
        }
        let g = col_gap * lines as f32;
        return (tot_a + line_a + g, tot_z + line_z + g);
    }
    if row && n > 1 {
        let g = gap * (n - 1) as f32;
        mx += g;
        if cs.flex_wrap == FlexWrap::NoWrap {
            mn += g;
        }
    }
    (mn, mx.max(mn))
}

/// The shortest line length at which greedy wrapping puts `sizes` (with `gap` between them) on at most `lines`
/// lines: never less than the largest item.
fn balanced_length(sizes: &[f32], gap: f32, lines: usize) -> f32 {
    // (lines, longest line) of greedy wrapping at `len`.
    let count = |len: f32| {
        let (mut k, mut used, mut longest) = (1, 0.0f32, 0.0f32);
        for (i, &o) in sizes.iter().enumerate() {
            let o = o.max(0.0);
            if i > 0 && used + gap + o > len + 1e-4 {
                k += 1;
                used = o;
            } else {
                used += if i > 0 { gap + o } else { o };
            }
            longest = longest.max(used);
        }
        (k, longest)
    };
    let widest = sizes.iter().fold(0.0f32, |m, &o| m.max(o));
    let total = sizes.iter().map(|o| o.max(0.0)).sum::<f32>() + gap * sizes.len().saturating_sub(1) as f32;
    let (mut lo, mut hi) = (widest, total.max(widest));
    if count(lo).0 <= lines {
        return lo;
    }
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if count(mid).0 <= lines { hi = mid } else { lo = mid }
    }
    // The longest line found is an exact sum of sizes and gaps, free of the search's rounding.
    count(hi).1
}
