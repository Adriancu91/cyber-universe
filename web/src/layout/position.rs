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

/// Relative positioning: shifts each relatively positioned box with everything drawn inside it.
pub fn apply_relative(lay: &mut Layout) {
    let (vw, vh) = lay.viewport;
    for b in 0..lay.boxes.len() {
        let s = lay.boxes[b].style.clone();
        if s.position != Position::Relative || lay.boxes[b].kind == Kind::InlineBox {
            continue;
        }
        let _ = vh;
        let cbw = vw;
        let dx = match (s.inset[3], s.inset[1]) {
            (Some(l), _) => lp(l, cbw),
            (None, Some(r)) => -lp(r, cbw),
            _ => 0.0,
        };
        let dy = match (s.inset[0], s.inset[2]) {
            (Some(Lp::Px(t)), _) => t,
            (None, Some(Lp::Px(bm))) => -bm,
            _ => 0.0,
        };
        if dx == 0.0 && dy == 0.0 {
            continue;
        }
        for k in subtree(lay, b) {
            shift_box(lay, k, dx, dy);
        }
    }
}

/// Lays out the absolutely positioned boxes (and those found inside them), in page coordinates.
pub fn layout_absolutes(lay: &mut Layout, fonts: &dyn Fonts, mut queue: Vec<AbsPending>) {
    apply_relative(lay);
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
        let mut new_abs = Vec::new();
        let (w, h);
        {
            let mut cx = Cx { fonts, boxes: &mut lay.boxes, viewport: lay.viewport, abs: Vec::new(), widths: BTreeMap::new(), doc_root: None, icb_h: None };
            let kind = cx.boxes[b].kind;
            if kind == Kind::Replaced {
                let (rw, rh) = replaced_size(&cx.boxes[b], cb.w, Some(cb.h));
                w = rw;
                h = rh;
                cx.boxes[b].root = true;
            } else {
                let spec_w = s.width.map(|v| lp(v, cb.w)).map(|v| if s.border_box_sizing { (v - ph).max(0.0) } else { v });
                // aspect-ratio: a definite height (or top + bottom) gives the width when left / right do not.
                let spec_w = spec_w.or_else(|| {
                    if l.is_some() && r.is_some() {
                        return None;
                    }
                    let h = spec_height(&s, Some(cb.h), pv).or_else(|| match (t, bt) {
                        (Some(t), Some(bb)) if s.height.is_none() => Some((cb.h - t - bb - mt - mb - pv).max(0.0)),
                        _ => None,
                    })?;
                    super::block::ratio_width(&s, h, ph, pv)
                });
                let spec_w = spec_w.map(|v| if s.width.is_none() { super::block::ratio_width_min(&mut cx, b, v) } else { v });
                let ww = match (spec_w, l, r) {
                    (Some(v), _, _) => v,
                    (None, Some(l), Some(r)) => (cb.w - l - r - ml - mr - ph).max(0.0),
                    _ => {
                        let avail = (cb.w - l.unwrap_or(0.0) - r.unwrap_or(0.0) - ml - mr - ph).max(0.0);
                        shrink_to_fit(&mut cx, b, avail)
                    }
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
                        _ => None,
                    });
                let mut f = super::Frame { padding: pad, border: bd, ..Default::default() };
                f.content.w = w;
                cx.boxes[b].frame = f;
                if kind == Kind::Table {
                    h = super::table::layout_table(&mut cx, b, w, Some(b), Some(cb.h));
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
        let x = match (l, r) {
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
