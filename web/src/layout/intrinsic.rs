//! Intrinsic widths (CSS Sizing 3 §5): min-content and max-content, for shrink-to-fit boxes and table columns.
//! Results are cached per box for one layout.

use super::block::{Cx, clamp_w, edges, replaced_size};
use super::{BoxId, Kind};
use crate::style::Lp;

/// (min-content, max-content) of the content box.
pub fn content_widths(cx: &mut Cx, b: BoxId) -> (f32, f32) {
    if let Some(&w) = cx.widths.get(&b) {
        return w;
    }
    let kind = cx.boxes[b].kind;
    let saved = cx.icb_h;
    if kind != Kind::Replaced {
        let s = &cx.boxes[b].style;
        let f = cx.boxes[b].frame;
        cx.icb_h = super::block::spec_height(s, saved.filter(|_| s.height.is_some_and(|h| h.has_pct()) && matches!(s.display, crate::style::Display::Flex | crate::style::Display::InlineFlex) && !s.flex_direction.is_row()), f.padding.v() + f.border.v()).or(cx.given_h.filter(|g| g.0 == b).map(|g| g.1))
            // (An anonymous block lets the height around it through, as does an auto height in quirks mode.)
            .or(if (cx.quirks || cx.boxes[b].node.is_none()) && s.height.is_none() { saved } else { None });
    }
    let r = match kind {
        // A size-contained box is as wide as its contain-intrinsic-width, whatever it holds.
        _ if cx.boxes[b].style.size_contained().0 => {
            let w = cx.boxes[b].style.contain_w.unwrap_or(0.0);
            (w, w)
        }
        Kind::Replaced => {
            // (width: stretch has no containing block to fill here: it is measured as auto.)
            // (A grid area's height given while measuring is the base of a percentage height.)
            let cb_h = cx.given_h.filter(|g| g.0 == b).map(|g| g.1).or(cx.icb_h);
            let (w, _) = if cx.boxes[b].fills && cx.boxes[b].style.width.is_none() && cx.boxes[b].style.height.is_none() {
                // (no natural width: its default one)
                cx.boxes[b].intrinsic.unwrap_or((0.0, 0.0))
            } else if cx.boxes[b].style.width_kw == 4 {
                let mut lb = cx.boxes[b].clone();
                alloc::rc::Rc::make_mut(&mut lb.style).width_kw = 0;
                replaced_size(&lb, 0.0, cb_h)
            } else {
                replaced_size(&cx.boxes[b], 0.0, cb_h)
            };
            (w, w)
        }
        Kind::Table => super::table::intrinsic(cx, b),
        _ if matches!(cx.boxes[b].style.display, crate::style::Display::Flex | crate::style::Display::InlineFlex) => super::flex::intrinsic_widths(cx, b),
        _ if matches!(cx.boxes[b].style.display, crate::style::Display::Grid | crate::style::Display::InlineGrid) => super::grid::intrinsic_widths(cx, b),
        _ if !cx.boxes[b].inlines.is_empty() => super::inline::inline_content_widths(cx, b, 0.0),
        _ => {
            let kids = cx.boxes[b].children.clone();
            let (mut mn, mut mx) = (0.0f32, 0.0f32);
            for k in kids {
                if matches!(cx.boxes[k].style.position, crate::style::Position::Absolute | crate::style::Position::Fixed) {
                    continue;
                }
                let (a, z) = margin_box_widths(cx, k);
                mn = mn.max(a);
                mx = mx.max(z);
            }
            (mn, mx)
        }
    };
    // aspect-ratio with a fixed height gives the width, a fixed min-height a least width (CSS Sizing 4 §5.1); the
    // content's min-content width still counts while min-width is auto (§5.2). Not for table parts.
    let s = cx.boxes[b].style.clone();
    let r = match s.aspect_ratio {
        Some((ratio, auto)) if kind != Kind::Replaced && ratio > 0.0 && !s.display.is_table_part() => {
            let (p, bd) = edges(&s, 0.0);
            let (ph, pv) = (p.h() + bd.h(), p.v() + bd.v());
            let border_box = s.border_box_sizing && !auto;
            // The content width for a used height (given as box-sizing says).
            let width_for = |h: f32| {
                if border_box {
                    (h * ratio - ph).max(0.0)
                } else if s.border_box_sizing {
                    (h - pv).max(0.0) * ratio
                } else {
                    h * ratio
                }
            };
            let px = |v: Lp| if let Lp::Px(x) = v { Some(x) } else { None };
            let floor = if s.min_width_auto && s.overflow_x == crate::style::Overflow::Visible { r.0 } else { 0.0 };
            // (A percentage or stretched height resolved while measuring, given as the content height.)
            let given = (s.height.is_some() || matches!(s.height_kw, 0 | 4)).then(|| cx.given_h.filter(|g| g.0 == b).map(|g| g.1 + if s.border_box_sizing { pv } else { 0.0 })).flatten();
            // (a percentage height resolves against the parent's height, when that is known here)
            match s.height.and_then(px).or(given).or_else(|| s.height.and_then(|h| h.resolve_opt(saved))) {
                Some(h) if s.width.is_none() => {
                    let w = width_for(h).max(floor);
                    (w, w)
                }
                None if s.width.is_none() => match px(s.min_height) {
                    Some(m) if m > 0.0 => (r.0.max(width_for(m)), r.1.max(width_for(m))),
                    _ => r,
                },
                _ => r,
            }
        }
        _ => r,
    };
    cx.icb_h = saved;
    cx.widths.insert(b, r);
    r
}

/// (min-content, max-content) of the margin box, a fixed width counting as both.
pub fn margin_box_widths(cx: &mut Cx, k: BoxId) -> (f32, f32) {
    super::block::settle_table_borders(cx, k);
    let s = cx.boxes[k].style.clone();
    let (p, bd) = edges(&s, 0.0);
    let m = |v: Option<Lp>| match v {
        Some(Lp::Px(x)) => x,
        _ => 0.0,
    };
    let ph = p.h() + bd.h();
    let outer = ph + m(s.margin[1]) + m(s.margin[3]);
    if let Some(Lp::Px(w)) = s.width
        && cx.boxes[k].kind != Kind::Table
    {
        let w = if s.border_box_sizing { (w - ph).max(0.0) } else { w };
        let w = clamp_w(&s, w, 0.0, ph);
        return (w + outer, w + outer);
    }
    // aspect-ratio with a fixed height gives the width (CSS Sizing 4 §5.1), at least min-content while min-width is auto.
    // (a percentage width has nothing to resolve against here: it is auto)
    if s.width.is_none_or(|w| matches!(w, Lp::Pct(_)))
        && cx.boxes[k].kind != Kind::Replaced
        && !matches!(s.display, crate::style::Display::TableCell | crate::style::Display::TableRow | crate::style::Display::TableColumn)
        && let Some(Lp::Px(h)) = s.height
        && let Some(w) = super::block::ratio_width_of(&s, if s.border_box_sizing { (h - p.v() - bd.v()).max(0.0) } else { h }, ph, p.v() + bd.v())
    {
        let w = super::block::ratio_width_min(cx, k, w);
        let w = clamp_w(&s, w, 0.0, ph);
        return (w + outer, w + outer);
    }
    let (mut mn, mut mx) = content_widths(cx, k);
    // width: fit-content(<length>) contributes min(max-content, max(min-content, length less the margins, borders and
    // padding)) to both sizes (CSS Sizing 4 §6.2); a percentage there is cyclic, so it acts as auto.
    if s.width_kw == 3
        && let Some(Lp::Px(l)) = s.fit_limit
    {
        let l = l - outer;
        mn = mn.max(l).min(mx);
        mx = mn;
    }
    if let Some(Lp::Px(w)) = s.width {
        // A table's width is a minimum.
        mn = mn.max(w - ph);
        mx = mx.max(w - ph);
    }
    if let Some(Lp::Px(v)) = s.max_width {
        let v = if s.border_box_sizing { v - ph } else { v };
        mx = mx.min(v).max(mn.min(v));
        mn = mn.min(v);
    }
    if let Lp::Px(v) = s.min_width {
        let v = if s.border_box_sizing { v - ph } else { v };
        mn = mn.max(v);
        mx = mx.max(v);
    }
    (mn + outer, mx.max(mn) + outer)
}
