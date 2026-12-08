//! Positioning (CSS 2.1 §9.3, §10.3.7, §10.6.4): relative offsets after the normal flow, then the absolutely
//! positioned boxes in their containing blocks (the nearest positioned ancestor's padding box, or the viewport).

use super::block::{AbsPending, Cx, clamp_h, clamp_w, edges, lp, replaced_size, shrink_to_fit, spec_height};
use super::{BoxId, Fonts, Inline, Kind, Layout, Piece, Rect};
use crate::style::{Lp, Position};
use alloc::{collections::BTreeMap, vec, vec::Vec};

/// Every box drawn with `b`: its in-flow descendants, floats and atomic inlines (not the absolutes).
pub fn subtree(lay: &Layout, b: BoxId) -> Vec<BoxId> {
    let mut out = Vec::new();
    let mut stack = vec![b];
    while let Some(k) = stack.pop() {
        out.push(k);
        let bx = &lay.boxes[k];
        stack.extend(bx.children.iter().chain(bx.captions.iter()).copied());
        for i in &bx.inlines {
            if let Inline::Atomic(a) | Inline::Float(a) = i {
                stack.push(*a);
            }
        }
    }
    out
}

fn shift_box(lay: &mut Layout, k: BoxId, dx: f32, dy: f32) {
    let bx = &mut lay.boxes[k];
    bx.frame.content.x += dx;
    bx.frame.content.y += dy;
    if let Some((mx, my)) = &mut bx.marker_at {
        *mx += dx;
        *my += dy;
    }
    for l in &mut bx.lines {
        l.rect.x += dx;
        l.rect.y += dy;
        l.baseline += dy;
        for p in &mut l.pieces {
            match p {
                Piece::Text { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
                Piece::Span { x, top, .. } => {
                    *x += dx;
                    *top += dy;
                }
                Piece::Atomic(_) => {}
            }
        }
    }
}

/// Relative positioning: shifts each relatively positioned box with everything drawn inside it. Percentages refer
/// to the containing block (the nearest element box around it); a vertical one counts as `auto` when that block's
/// height depends on its content. Returns each box's parent and its own shift (for the static positions of the
/// absolutes, which are not moved here).
pub fn apply_relative(lay: &mut Layout) -> (Vec<Option<BoxId>>, Vec<(f32, f32)>) {
    let (vw, vh) = lay.viewport;
    let mut parent: Vec<Option<BoxId>> = vec![None; lay.boxes.len()];
    for p in 0..lay.boxes.len() {
        let bx = &lay.boxes[p];
        for k in bx.children.iter().chain(bx.captions.iter()) {
            parent[*k] = Some(p);
        }
        // Inside the inline content, the inline boxes around a box are its parents.
        let mut open = vec![p];
        for i in &bx.inlines {
            match i {
                Inline::Start(k) => {
                    parent[*k] = open.last().copied();
                    open.push(*k);
                }
                Inline::End(_) if open.len() > 1 => {
                    open.pop();
                }
                Inline::Atomic(a) | Inline::Float(a) => parent[*a] = Some(p),
                Inline::Abs(a) => parent[*a] = open.last().copied(),
                _ => {}
            }
        }
    }
    let mut own = vec![(0.0, 0.0); lay.boxes.len()];
    for b in 0..lay.boxes.len() {
        let s = lay.boxes[b].style.clone();
        if s.position != Position::Relative {
            continue;
        }
        let mut cb = parent[b];
        while let Some(c) = cb
            && (lay.boxes[c].node.is_none() || lay.boxes[c].kind == Kind::InlineBox)
        {
            cb = parent[c];
        }
        let (cbw, cbh, rtl) = match cb {
            Some(c) => {
                let cs = &lay.boxes[c].style;
                let fixed = matches!(cs.height, Some(h) if !h.has_pct());
                (lay.boxes[c].frame.content.w, fixed.then_some(lay.boxes[c].frame.content.h), cs.rtl)
            }
            None => (vw, Some(vh), false),
        };
        // A vertical percentage against an indefinite height is `auto`.
        let vert = |v: Option<Lp>| v.and_then(|v| if v.has_pct() { cbh.map(|h| lp(v, h)) } else { Some(lp(v, 0.0)) });
        let (l, r) = (s.inset[3].map(|v| lp(v, cbw)), s.inset[1].map(|v| lp(v, cbw)));
        let dx = match (l, r) {
            (Some(_), Some(r)) if rtl => -r,
            (Some(l), _) => l,
            (None, Some(r)) => -r,
            _ => 0.0,
        };
        let dy = match (vert(s.inset[0]), vert(s.inset[2])) {
            (Some(t), _) => t,
            (None, Some(bm)) => -bm,
            _ => 0.0,
        };
        if dx == 0.0 && dy == 0.0 {
            continue;
        }
        own[b] = (dx, dy);
        // Inline boxes are moved where their lines are drawn; only the absolutes inside follow them here.
        if lay.boxes[b].kind == Kind::InlineBox {
            continue;
        }
        for k in subtree(lay, b) {
            shift_box(lay, k, dx, dy);
        }
    }
    // Relatively positioned inline boxes move where their lines are drawn: their text, their own parts and the atomic
    // inlines inside them, with the shifts of all the inline boxes around them.
    let around = |k: Option<BoxId>| {
        let (mut c, mut d) = (k, (0.0f32, 0.0f32));
        while let Some(x) = c
            && lay.boxes[x].kind == Kind::InlineBox
        {
            d = (d.0 + own[x].0, d.1 + own[x].1);
            c = parent[x];
        }
        d
    };
    let mut atomics = Vec::new();
    let mut moves = Vec::new();
    for p in 0..lay.boxes.len() {
        for (li, l) in lay.boxes[p].lines.iter().enumerate() {
            for (pi, pc) in l.pieces.iter().enumerate() {
                let d = match pc {
                    Piece::Text { bx, .. } | Piece::Span { bx, .. } => around(Some(*bx)),
                    Piece::Atomic(a) => {
                        let d = around(parent[*a]);
                        if d != (0.0, 0.0) {
                            atomics.push((*a, d));
                        }
                        continue;
                    }
                };
                if d != (0.0, 0.0) {
                    moves.push((p, li, pi, d));
                }
            }
        }
    }
    for (p, li, pi, (dx, dy)) in moves {
        match &mut lay.boxes[p].lines[li].pieces[pi] {
            Piece::Text { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Piece::Span { x, top, .. } => {
                *x += dx;
                *top += dy;
            }
            Piece::Atomic(_) => {}
        }
    }
    for (a, (dx, dy)) in atomics {
        for k in subtree(lay, a) {
            shift_box(lay, k, dx, dy);
        }
    }
    (parent, own)
}

/// Lays out the absolutely positioned boxes (and those found inside them), in page coordinates.
pub fn layout_absolutes(lay: &mut Layout, fonts: &dyn Fonts, mut queue: Vec<AbsPending>) {
    let (parent, own) = apply_relative(lay);
    let viewport = Rect { x: 0.0, y: 0.0, w: lay.viewport.0, h: lay.viewport.1 };
    let mut guard = 0;
    while !queue.is_empty() && guard < 100_000 {
        guard += 1;
        let p = queue.remove(0);
        let cb = match p.cb {
            Some(c) if lay.boxes[c].kind != Kind::InlineBox => {
                let mut r = lay.boxes[c].frame.padding_box();
                if let Some(a) = p.area {
                    // A grid area: its edges from the grid lines, the others stay on the padding edges.
                    let cnt = lay.boxes[c].frame.content;
                    let (l, t) = (a[0].map_or(r.x, |v| cnt.x + v), a[1].map_or(r.y, |v| cnt.y + v));
                    let (rr, bb) = (a[2].map_or(r.right(), |v| cnt.x + v), a[3].map_or(r.bottom(), |v| cnt.y + v));
                    r = Rect { x: l, y: t, w: (rr - l).max(0.0), h: (bb - t).max(0.0) };
                }
                r
            }
            _ => viewport,
        };
        let (sx, sy) = match p.origin {
            Some(o) => (lay.boxes[o].frame.content.x + p.sx, lay.boxes[o].frame.content.y + p.sy),
            None => (p.sx, p.sy),
        };
        // The static position moves with the relatively positioned boxes between the origin and the box.
        let (mut sx, mut sy) = (sx, sy);
        let mut up = parent.get(p.bx).copied().flatten();
        while let Some(a) = up
            && Some(a) != p.origin
        {
            sx += own[a].0;
            sy += own[a].1;
            up = parent[a];
        }
        let b = p.bx;
        let s = lay.boxes[b].style.clone();
        let (pad, bd) = edges(&s, cb.w);
        let ph = pad.h() + bd.h();
        let pv = pad.v() + bd.v();
        let ins = |i: usize, base: f32| s.inset[i].map(|v| lp(v, base));
        let (l, r, t, bt) = (ins(3, cb.w), ins(1, cb.w), ins(0, cb.h), ins(2, cb.h));
        let ml = s.margin[3].map_or(0.0, |m| lp(m, cb.w));
        let mr = s.margin[1].map_or(0.0, |m| lp(m, cb.w));
        let mt = s.margin[0].map_or(0.0, |m| lp(m, cb.w));
        let mb = s.margin[2].map_or(0.0, |m| lp(m, cb.w));
        // The insets that bound a stretched size: with both auto, the static position stands for the start one
        // (CSS Position 3 §4.1).
        let (sl, sr) = match (l, r) {
            (None, None) => ((sx - cb.x).max(0.0), 0.0),
            _ => (l.unwrap_or(0.0), r.unwrap_or(0.0)),
        };
        let (st, sb) = match (t, bt) {
            (None, None) => ((sy - cb.y).max(0.0), 0.0),
            _ => (t.unwrap_or(0.0), bt.unwrap_or(0.0)),
        };
        let mut new_abs = Vec::new();
        let (w, h);
        {
            let mut cx = Cx { fonts, boxes: &mut lay.boxes, viewport: lay.viewport, abs: Vec::new(), widths: BTreeMap::new(), doc_root: None, icb_h: None, grid_sub: Default::default(), clamping: false, clamp_n: None, given_h: None, grid_rows_hint: None, quirks: lay.quirks, stretch_open: (false, false) };
            let kind = cx.boxes[b].kind;
            if kind == Kind::Replaced {
                let sw = if s.width_kw == 4 { cb.w - sl - sr } else { cb.w };
                let sh = if s.height_kw == 4 { cb.h - st - sb } else { cb.h };
                let (rw, rh) = replaced_size(&cx.boxes[b], sw, Some(sh));
                w = rw;
                h = rh;
                cx.boxes[b].root = true;
            } else {
                let spec_w = s.width.map(|v| lp(v, cb.w)).map(|v| if s.border_box_sizing { (v - ph).max(0.0) } else { v });
                // aspect-ratio: a definite height (or top + bottom) gives the width when left / right do not.
                // (A height of its own wins over left + right: the width follows the ratio.)
                let spec_w = spec_w.or_else(|| {
                    if l.is_some() && r.is_some() && spec_height(&s, Some(cb.h), pv).is_none() {
                        return None;
                    }
                    let h = spec_height(&s, Some(cb.h), pv).or_else(|| match (t, bt) {
                        (Some(t), Some(bb)) if s.height.is_none() => Some((cb.h - t - bb - mt - mb - pv).max(0.0)),
                        _ => None,
                    })?;
                    super::block::ratio_width(&s, h, ph, pv)
                });
                let spec_w = spec_w.map(|v| if s.width.is_none() { super::block::ratio_width_min(&mut cx, b, v) } else { v });
                let r_set = r.is_some();
                let ww = match (spec_w, l, r) {
                    (Some(v), _, _) => v,
                    // A table's auto width is its fit-content width even between two insets (CSS Tables 3 §3.9.1).
                    (None, Some(l), Some(r)) if kind != Kind::Table => (cb.w - l - r - ml - mr - ph).max(0.0),
                    // width: stretch fills the containing block between the insets (CSS Sizing 4 §6.1).
                    (None, _, _) if s.width_kw == 4 && kind != Kind::Table => (cb.w - sl - sr - ml - mr - ph).max(0.0),
                    _ => {
                        let avail = (cb.w - l.unwrap_or(0.0) - r.unwrap_or(0.0) - ml - mr - ph).max(0.0);
                        if let (Some(t), Some(bb), None) = (t, bt, s.height) {
                            cx.given_h = Some((b, (cb.h - t - bb - mt - mb - pv).max(0.0)));
                        }
                        shrink_to_fit(&mut cx, b, avail)
                    }
                };
                // An auto width through a ratio keeps within the min / max heights carried over by it (CSS Sizing 4
                // §5.1), when the height is auto too.
                let ww = match s.aspect_ratio {
                    Some((r, _)) if r > 0.0 && s.width.is_none() && s.height.is_none() && !(l.is_some() && r_set) => {
                        let mx = s.max_height.and_then(|v| v.resolve_opt(Some(cb.h))).map_or(f32::INFINITY, |v| v * r);
                        let mn = if s.min_height_auto { 0.0 } else { s.min_height.resolve_opt(Some(cb.h)).map_or(0.0, |v| v * r) };
                        ww.min(mx).max(mn)
                    }
                    _ => ww,
                };
                w = clamp_w(&s, ww, cb.w, ph);
                let spec_h = spec_height(&s, Some(cb.h), pv)
                    .or_else(|| match (t, bt) {
                        (Some(t), Some(bb)) if s.height.is_none() && s.aspect_ratio.is_none() => Some((cb.h - t - bb - mt - mb - pv).max(0.0)),
                        _ => None,
                    })
                    .or_else(|| super::block::ratio_height(&s, w, ph, pv).map(|h| clamp_h(&s, h, Some(cb.h), pv)))
                    .or_else(|| match (t, bt) {
                        (Some(t), Some(bb)) if s.height.is_none() => Some((cb.h - t - bb - mt - mb - pv).max(0.0)),
                        // height: stretch, likewise between the vertical insets
                        _ if s.height.is_none() && s.height_kw == 4 => Some((cb.h - st - sb - mt - mb - pv).max(0.0)),
                        _ => None,
                    })
                    // min / max-height first: the children's percentages resolve against the used height (§10.7).
                    .map(|h| clamp_h(&s, h, Some(cb.h), pv));
                let mut f = super::Frame { padding: pad, border: bd, ..Default::default() };
                f.content.w = w;
                cx.boxes[b].frame = f;
                if kind == Kind::Table {
                    h = super::table::layout_table(&mut cx, b, w, Some(b), Some(cb.h), true);
                } else {
                    let ch = super::block::layout_root_ratio(&mut cx, b, w, spec_h, Some(b));
                    h = clamp_h(&s, super::block::ratio_or_content(&s, spec_h, ch), Some(cb.h), pv);
                }
            }
            new_abs.append(&mut cx.abs);
        }
        // The rectangle a grid child aligns in when its insets are auto.
        let arect = match (p.area, p.origin) {
            (None, Some(o)) => lay.boxes[o].frame.content,
            _ => cb,
        };
        // Both insets set: auto margins take what is left (CSS 2.1 §10.3.7, §10.6.4); two auto margins share it
        // equally (horizontally not below zero on the start side).
        let (mut ml, mut mr, mut mt, mut mb) = (ml, mr, mt, mb);
        if let (Some(l), Some(r)) = (l, r) {
            let free = cb.w - l - r - w - ph - ml - mr;
            match (s.margin[3].is_none(), s.margin[1].is_none()) {
                (true, true) if free < 0.0 => {
                    if s.rtl {
                        ml = free;
                    } else {
                        mr = free;
                    }
                }
                (true, true) => {
                    ml = free / 2.0;
                    mr = free / 2.0;
                }
                (true, false) => ml = free,
                (false, true) => mr = free,
                _ => {}
            }
        }
        if let (Some(t), Some(bb)) = (t, bt) {
            let free = cb.h - t - bb - h - pv - mt - mb;
            match (s.margin[0].is_none(), s.margin[2].is_none()) {
                // (Not below zero on the start side: CSS Position 3 §4.1.)
                (true, true) if free < 0.0 => mb = free,
                (true, true) => {
                    mt = free / 2.0;
                    mb = free / 2.0;
                }
                (true, false) => mt = free,
                (false, true) => mb = free,
                _ => {}
            }
        }
        // Over-constrained: the end inset gives way, `left` when the containing block is right to left (§10.3.7).
        let cb_rtl = p.cb.is_some_and(|c| lay.boxes[c].style.rtl);
        let x = match (l, r) {
            (Some(_), Some(r)) if cb_rtl => cb.right() - r - mr - w - ph,
            (Some(l), _) => cb.x + l + ml,
            (None, Some(r)) => cb.right() - r - mr - w - ph,
            // Right to left: the static position of an inline-level box is its right edge (CSS 2.1 §10.3.7).
            _ if s.rtl && s.abs_inline => sx - mr - w - ph,
            _ => match p.align {
                Some(((fx, safe), _)) => {
                    let free = arect.w - w - ph - ml - mr;
                    arect.x + ml + if safe && free < 0.0 { 0.0 } else { fx * free }
                }
                // A block-level box in right-to-left text: its static right edge is the content box's right.
                None if !s.abs_inline && let Some(sw) = p.rtl_w => sx + sw - mr - w - ph,
                None => sx + ml,
            },
        };
        let y = match (t, bt) {
            (Some(t), _) => cb.y + t + mt,
            (None, Some(bb)) => cb.bottom() - bb - mb - h - pv,
            _ => match p.align {
                Some((_, (fy, safe))) => {
                    let free = arect.h - h - pv - mt - mb;
                    arect.y + mt + if safe && free < 0.0 { 0.0 } else { fy * free }
                }
                None => sy + mt,
            },
        };
        {
            let f = &mut lay.boxes[b].frame;
            f.padding = pad;
            f.border = bd;
            f.margin = super::Edges { top: mt, right: mr, bottom: mb, left: ml };
            f.content = Rect { x: x + bd.left + pad.left, y: y + bd.top + pad.top, w, h };
        }
        // Its content was laid out relative to its content box: make it absolute.
        super::finish(lay, b);
        lay.boxes[b].frame.content.x = x + bd.left + pad.left;
        lay.boxes[b].frame.content.y = y + bd.top + pad.top;
        queue.extend(new_abs);
    }
}
