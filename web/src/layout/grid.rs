//! Grid layout (CSS Grid Layout 1): the explicit grid from the track lists (with `repeat()`, auto-fill / auto-fit,
//! line names and `grid-template-areas`), the placement of the items (§8: line numbers, names, spans, then the
//! auto-placement algorithm of §8.5, sparse or dense, by rows or by columns), the track sizing algorithm (§11:
//! fixed sizes, intrinsic sizes from the items, growth to the free space, `fr` tracks, stretched `auto` tracks),
//! then the alignment of the tracks (justify-content / align-content) and of the items in their areas
//! (justify-self / align-self, auto margins, stretch).
//!
//! Item coordinates are relative to the container's content box, as for every formatting root.

use super::block::{AbsPending, Cx, clamp_h, clamp_w, edges, lp, replaced_size, shrink_to_fit, spec_height};
use super::flex::layout_box_content;
use super::{BoxId, Edges, Kind, LBox, intrinsic};
use crate::css::props::{GridLine, RepeatCount};
use crate::style::{Align, CBreadth, CItem, CTrack, ComputedStyle, Display, Lp, Position};
use alloc::{rc::Rc, string::String, vec, vec::Vec};

/// One axis of the explicit grid: its tracks and named lines (line index, 0 = the first line).
struct Axis {
    tracks: Vec<CTrack>,
    names: Vec<(String, usize)>,
    /// auto-fit: the range of repeated tracks, collapsed when empty.
    auto_fit: Option<(usize, usize)>,
}

impl Axis {
    fn explicit(&self) -> usize {
        self.tracks.len()
    }
}

fn breadth_px(b: CBreadth, base: Option<f32>) -> Option<f32> {
    match b {
        CBreadth::Lp(v) => v.resolve_opt(base),
        _ => None,
    }
}

/// The size a track counts for when the auto-fill / auto-fit repetitions are counted (§7.2.3.2).
fn fixed_size(t: CTrack, base: Option<f32>) -> f32 {
    match t {
        // (The max sizing function when definite, floored by a definite min: Grid §7.2.3.2.)
        CTrack::MinMax(mn, mx) => {
            let lo = breadth_px(mn, base);
            breadth_px(mx, base).map(|m| m.max(lo.unwrap_or(0.0))).or(lo).unwrap_or(0.0)
        }
        CTrack::FitContent(l) => l.resolve(base.unwrap_or(0.0)),
    }
}

/// Expands a track list: `repeat()` written out, auto-fill / auto-fit counted for the available size.
fn expand(list: &[CItem], avail: Option<f32>, gap: f32) -> Axis {
    let mut axis = Axis { tracks: Vec::new(), names: Vec::new(), auto_fit: None };
    // The size of everything outside the auto repeat, for counting its repetitions.
    let (mut other, mut n_other) = (0.0f32, 0usize);
    let count_simple = |items: &[CItem], times: u32, other: &mut f32, n_other: &mut usize| {
        for i in items {
            if let CItem::Size(t) = i {
                *other += fixed_size(*t, avail) * times as f32;
                *n_other += times as usize;
            }
        }
    };
    for i in list {
        match i {
            CItem::Size(_) => count_simple(core::slice::from_ref(i), 1, &mut other, &mut n_other),
            CItem::Repeat(RepeatCount::Count(n), body) => count_simple(body, *n, &mut other, &mut n_other),
            _ => {}
        }
    }
    fn push(axis: &mut Axis, items: &[CItem]) {
        for i in items {
            match i {
                CItem::Names(ns) => {
                    for n in ns {
                        axis.names.push((n.clone(), axis.tracks.len()));
                    }
                }
                CItem::Size(t) => axis.tracks.push(*t),
                CItem::Repeat(_, _) | CItem::Subgrid => {}
            }
        }
    }
    for i in list {
        match i {
            CItem::Repeat(RepeatCount::Count(n), body) => {
                for _ in 0..*n {
                    push(&mut axis, body);
                }
            }
            CItem::Repeat(kind, body) => {
                let sizes: Vec<CTrack> = body.iter().filter_map(|i| if let CItem::Size(t) = i { Some(*t) } else { None }).collect();
                let rep: f32 = sizes.iter().map(|t| fixed_size(*t, avail)).sum();
                let k = sizes.len() as f32;
                let count = match avail {
                    // `as usize` truncates (floor for the positive values that count).
                    Some(a) if rep + k * gap > 0.0 => ((a - other - n_other as f32 * gap + gap) / (rep + k * gap)).max(1.0) as usize,
                    _ => 1,
                };
                let first = axis.tracks.len();
                for _ in 0..count.min(1000) {
                    push(&mut axis, body);
                }
                if *kind == RepeatCount::AutoFit {
                    axis.auto_fit = Some((first, axis.tracks.len()));
                }
            }
            _ => push(&mut axis, core::slice::from_ref(i)),
        }
    }
    axis
}

struct GItem {
    bx: BoxId,
    s: Rc<ComputedStyle>,
    pad: Edges,
    bd: Edges,
    /// Physical margins (top, right, bottom, left); None = auto.
    margin: [Option<f32>; 4],
    /// [start, end) track indices; after placement, relative to the final grid (implicit tracks included).
    col: (i32, i32),
    row: (i32, i32),
}

impl GItem {
    fn m(&self, i: usize) -> f32 {
        self.margin[i].unwrap_or(0.0)
    }
}

/// Subgrids (CSS Grid 2 §9) between a grid and its subgridded items, kept for one layout.
#[derive(Default)]
pub struct SubState {
    /// The spans (columns, rows) of the items that are subgrids on that axis (0: not subgridded), from the parent's
    /// placement.
    span: alloc::collections::BTreeMap<BoxId, [u32; 2]>,
    /// The parent's line names over a subgrid's span (columns, rows), as the subgrid's line indices.
    names: alloc::collections::BTreeMap<BoxId, [Vec<(String, usize)>; 2]>,
    /// The tracks given by the parent for the next layout of a subgrid, per axis: (start, size) relative to the
    /// subgrid's content box.
    given: Vec<(BoxId, usize, Vec<(f32, f32)>)>,
    /// The row contributions of a row subgrid's items, in its own tracks, from its last layout.
    rows: alloc::collections::BTreeMap<BoxId, Vec<Contrib>>,
}

/// The axes (columns, rows) on which a grid item is a subgrid: a grid container whose track list is `subgrid`.
/// A grid-lanes container is a subgrid only on its lane axis (CSS Grid 3 §2.6).
fn sub_axes(s: &ComputedStyle) -> [bool; 2] {
    // (Contained boxes and query containers are independent formatting contexts, never subgrids.)
    let grid = matches!(s.display, Display::Grid | Display::InlineGrid) && s.contain & 3 == 0 && !s.container;
    let (c, r) = if s.grid_lanes { (!s.lanes_rows(), s.lanes_rows()) } else { (true, true) };
    [grid && c && s.grid_columns.first() == Some(&CItem::Subgrid), grid && r && s.grid_rows.first() == Some(&CItem::Subgrid)]
}

/// The margin, border and padding of an item at the start and end of an axis (0: columns, 1: rows).
fn mbp(it: &GItem, axis: usize) -> (f32, f32) {
    if axis == 0 {
        (it.m(3) + it.bd.left + it.pad.left, it.m(1) + it.bd.right + it.pad.right)
    } else {
        (it.m(0) + it.bd.top + it.pad.top, it.m(2) + it.bd.bottom + it.pad.bottom)
    }
}

/// A subgrid's own gap on an axis; `normal` keeps the parent's.
fn sub_gap(s: &ComputedStyle, axis: usize, parent_gap: f32) -> f32 {
    let g = if axis == 0 { s.column_gap } else { s.row_gap };
    g.map_or(parent_gap, |g| if let Lp::Px(v) = g { v } else { parent_gap })
}

/// A subgrid's contributions to its parent's tracks (Grid 2 §9.5): its items' contributions in its tracks, with its
/// margin, border and padding added at the edge tracks (also when no item is there) and half the difference of the
/// gaps on the inner sides. Spans are moved to the parent's tracks.
fn sub_contribs(raw: &[Contrib], it: &GItem, axis: usize, parent_gap: f32) -> Vec<Contrib> {
    let (a, z) = if axis == 0 { it.col } else { it.row };
    let n = (z - a).max(1) as usize;
    let (e0, e1) = mbp(it, axis);
    let half = (sub_gap(&it.s, axis, parent_gap) - parent_gap) / 2.0;
    let mut out: Vec<Contrib> = raw
        .iter()
        .map(|c| {
            let x = if c.span.0 == 0 { e0 } else { half } + if c.span.1 >= n { e1 } else { half };
            Contrib { span: (c.span.0 + a as usize, c.span.1.min(n) + a as usize), min: c.min + x, max: c.max + x }
        })
        .collect();
    out.push(Contrib { span: (a as usize, a as usize + 1), min: e0, max: e0 });
    out.push(Contrib { span: (z as usize - 1, z as usize), min: e1, max: e1 });
    out
}

/// The column contributions of a column subgrid's items, in its own tracks (nested column subgrids included).
fn sub_col_raw(cx: &mut Cx, b: BoxId) -> Vec<Contrib> {
    let p = place(cx, b, None, None, None, false);
    let gap = sub_gap(&cx.boxes[b].style.clone(), 0, 0.0);
    let mut out = Vec::new();
    for it in &p.items {
        if sub_axes(&it.s)[0] {
            let raw = sub_col_raw(cx, it.bx);
            out.extend(sub_contribs(&raw, it, 0, gap));
        } else {
            let (mn, mx) = intrinsic::margin_box_widths(cx, it.bx);
            out.push(Contrib { span: (it.col.0 as usize, it.col.1 as usize), min: mn, max: mx });
        }
    }
    out
}

/// The tracks a subgrid item gets from its parent on one axis: (start, size) relative to its content box, its
/// edge tracks shrunk by its margin, border and padding, the inner ones by half the difference of the gaps.
fn sub_tracks(it: &GItem, axis: usize, pos: &[f32], sizes: &[f32], parent_gap: f32) -> Vec<(f32, f32)> {
    let (a, z) = if axis == 0 { it.col } else { it.row };
    let (a, z) = (a as usize, z as usize);
    let (e0, e1) = mbp(it, axis);
    let half = (sub_gap(&it.s, axis, parent_gap) - parent_gap) / 2.0;
    let origin = pos[a] + e0;
    (a..z)
        .map(|j| {
            let s0 = pos[j] + if j == a { e0 } else { half };
            let s1 = pos[j] + sizes[j] - if j + 1 == z { e1 } else { half };
            (s0 - origin, (s1 - s0).max(0.0))
        })
        .collect()
}

/// The line index a line reference resolves to on one axis (None: auto or a span).
fn resolve_line(axis: &Axis, l: &GridLine, start: bool) -> Option<i32> {
    let explicit = axis.explicit() as i32;
    let named = |name: &str| -> Vec<usize> {
        let mut v: Vec<usize> = axis.names.iter().filter(|(n, _)| n == name).map(|(_, i)| *i).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    match l {
        GridLine::Line(n, None) => Some(if *n > 0 { n - 1 } else { explicit + 1 + n }),
        GridLine::Line(n, Some(name)) => {
            let lines = named(name);
            if *n > 0 {
                Some(match lines.get(*n as usize - 1) {
                    Some(&i) => i as i32,
                    // Every implicit line after the explicit grid is assumed to have the name.
                    None => explicit + (*n - lines.len() as i32),
                })
            } else {
                let k = (-n) as usize;
                Some(if k <= lines.len() { lines[lines.len() - k] as i32 } else { -((k - lines.len()) as i32) })
            }
        }
        GridLine::Name(name) => {
            let suffixed = alloc::format!("{}-{}", name, if start { "start" } else { "end" });
            let lines = named(&suffixed);
            let lines = if lines.is_empty() { named(name) } else { lines };
            Some(lines.first().map_or(explicit + 1, |&i| i as i32))
        }
        _ => None,
    }
}

fn span_of(l: &GridLine) -> Option<u32> {
    if let GridLine::Span(n, _) = l { Some(*n) } else { None }
}

/// The line a span reaches from line `from` (§8.3.1): `span n` counts lines, `span n name` the lines with that name
/// (implicit lines past the explicit grid count as having it).
fn span_to(axis: &Axis, from: i32, l: &GridLine, forward: bool) -> i32 {
    let (n, name) = match l {
        GridLine::Span(n, name) => (*n as i32, name.as_deref()),
        _ => (1, None),
    };
    let Some(name) = name else { return if forward { from + n } else { from - n } };
    let mut lines: Vec<i32> = axis.names.iter().filter(|(m, _)| m == name).map(|(_, i)| *i as i32).collect();
    lines.sort_unstable();
    lines.dedup();
    if forward {
        let after: Vec<i32> = lines.into_iter().filter(|&i| i > from).collect();
        let k = n as usize;
        after.get(k - 1).copied().unwrap_or_else(|| (axis.explicit() as i32).max(from) + (k - after.len()) as i32)
    } else {
        let before: Vec<i32> = lines.into_iter().filter(|&i| i < from).rev().collect();
        let k = n as usize;
        before.get(k - 1).copied().unwrap_or_else(|| 0.min(from) - (k - before.len()) as i32)
    }
}

/// (start, end) on one axis when definite, or the span to auto-place with.
fn place_axis(axis: &Axis, (a, b): &(GridLine, GridLine)) -> Result<(i32, i32), i32> {
    let (s, e) = (resolve_line(axis, a, true), resolve_line(axis, b, false));
    match (s, e) {
        (Some(s), Some(e)) => Ok(if e > s {
            (s, e)
        } else if e < s {
            (e, s)
        } else {
            (s, s + 1)
        }),
        (Some(s), None) => Ok((s, span_to(axis, s, b, true))),
        (None, Some(e)) => Ok((span_to(axis, e, a, false), e)),
        (None, None) => Err(span_of(a).or_else(|| span_of(b)).unwrap_or(1) as i32),
    }
}

/// The occupied cells while auto-placing (major = the flow axis's crossing lines).
struct Occupied {
    minor_len: usize,
    rows: Vec<Vec<bool>>,
}

impl Occupied {
    fn free(&self, major: (i32, i32), minor: (i32, i32)) -> bool {
        if minor.0 < 0 || minor.1 as usize > self.minor_len {
            return false;
        }
        (major.0..major.1).all(|r| self.rows.get(r as usize).is_none_or(|row| (minor.0..minor.1).all(|c| !row[c as usize])))
    }
    fn mark(&mut self, major: (i32, i32), minor: (i32, i32)) {
        while self.rows.len() < major.1 as usize {
            self.rows.push(vec![false; self.minor_len]);
        }
        for r in major.0..major.1 {
            for c in minor.0..minor.1 {
                self.rows[r as usize][c as usize] = true;
            }
        }
    }
}

/// Everything decided before sizing: the axes and the items' areas in the final grid.
struct Placed {
    cols: Axis,
    rows: Axis,
    items: Vec<GItem>,
    /// Track counts of the final grid and the implicit tracks added before the explicit ones.
    ncols: usize,
    nrows: usize,
    col_shift: usize,
    row_shift: usize,
}

fn place(cx: &mut Cx, b: BoxId, w: Option<f32>, spec_h: Option<f32>, positioned: Option<BoxId>, push_abs: bool) -> Placed {
    let cs = cx.boxes[b].style.clone();
    let col_gap = cs.column_gap.map_or(0.0, |g| lp(g, w.unwrap_or(0.0)));
    let row_gap = cs.row_gap.map_or(0.0, |g| g.resolve_opt(spec_h).unwrap_or_else(|| lp(g, 0.0)));
    // With no width yet (intrinsic sizing), a definite max-width bounds the auto-repeat count (§7.2.3.2).
    let rep_w = w.or_else(|| {
        let m = cs.max_width?.resolve_opt(None)?;
        let (p, bd) = edges(&cs, 0.0);
        Some(if cs.border_box_sizing { (m - p.h() - bd.h()).max(0.0) } else { m })
    });
    let mut cols = expand(&cs.grid_columns, rep_w, col_gap);
    let mut rows = expand(&cs.grid_rows, spec_h, row_gap);
    // A subgrid's axis has as many tracks as it spans in its parent; its line names are its own (Grid 2 §9.2).
    let own = cx.grid_sub.span.get(&b).copied().unwrap_or([0, 0]);
    for (axis, list, n) in [(&mut cols, &cs.grid_columns, own[0]), (&mut rows, &cs.grid_rows, own[1])] {
        if n > 0 {
            axis.tracks = vec![CTrack::MinMax(CBreadth::Auto, CBreadth::Auto); n as usize];
            axis.names.clear();
            axis.auto_fit = None;
            // An auto-fill repeat of names fills the lines the other names leave (Grid 2 §9.3).
            let as_names = |i: &CItem| if let CItem::Names(v) = i { Some(v.clone()) } else { None };
            let fixed = list.iter().filter(|i| matches!(i, CItem::Names(_))).count();
            let mut names: Vec<Vec<String>> = Vec::new();
            for i in list.iter() {
                match i {
                    CItem::Names(v) => names.push(v.clone()),
                    CItem::Repeat(_, body) if !body.is_empty() => {
                        let reps = (n as usize + 1).saturating_sub(fixed) / body.len();
                        for _ in 0..reps {
                            names.extend(body.iter().filter_map(as_names));
                        }
                    }
                    _ => {}
                }
            }
            for (line, ns) in names.iter().enumerate().take(n as usize + 1) {
                for nm in ns {
                    axis.names.push((nm.clone(), line));
                }
            }
        }
    }
    // The parent's names of the lines a subgrid spans are its names too, after its own.
    if let Some(inherited) = cx.grid_sub.names.get(&b) {
        for (axis, n, list) in [(&mut cols, own[0], &inherited[0]), (&mut rows, own[1], &inherited[1])] {
            if n > 0 {
                axis.names.extend(list.iter().cloned());
            }
        }
    }
    // grid-template-areas: the explicit grid covers them; every area names its lines (§7.3).
    let areas = &cs.grid_areas;
    if !areas.is_empty() {
        let (nr, nc) = (areas.len(), areas[0].len());
        while cols.tracks.len() < nc {
            cols.tracks.push(CTrack::MinMax(CBreadth::Auto, CBreadth::Auto));
        }
        while rows.tracks.len() < nr {
            rows.tracks.push(CTrack::MinMax(CBreadth::Auto, CBreadth::Auto));
        }
        let mut done: Vec<&String> = Vec::new();
        for (y, r) in areas.iter().enumerate() {
            for (x, n) in r.iter().enumerate() {
                if n == "." || done.contains(&n) {
                    continue;
                }
                done.push(n);
                let x1 = r.iter().rposition(|m| m == n).unwrap_or(x) + 1;
                let y1 = areas.iter().rposition(|row| &row[x] == n).unwrap_or(y) + 1;
                cols.names.push((alloc::format!("{}-start", n), x));
                cols.names.push((alloc::format!("{}-end", n), x1));
                rows.names.push((alloc::format!("{}-start", n), y));
                rows.names.push((alloc::format!("{}-end", n), y1));
            }
        }
    }

    let mut items = Vec::new();
    for k in cx.boxes[b].children.clone() {
        let s = cx.boxes[k].style.clone();
        if matches!(s.position, Position::Absolute | Position::Fixed) {
            let _ = (push_abs, positioned);
            continue;
        }
        let (pad, bd) = edges(&s, w.unwrap_or(0.0));
        let margin = [0, 1, 2, 3].map(|i| s.margin[i].map(|m| lp(m, w.unwrap_or(0.0))));
        items.push(GItem { bx: k, s, pad, bd, margin, col: (0, 0), row: (0, 0) });
    }
    items.sort_by_key(|it| it.s.order);

    // Definite positions; the flow axis is "major" (rows for grid-auto-flow: row).
    let by_col = cs.grid_flow_column;
    let mut major_of: Vec<Result<(i32, i32), i32>> = Vec::new();
    let mut minor_of: Vec<Result<(i32, i32), i32>> = Vec::new();
    for it in &items {
        let r = place_axis(&rows, &it.s.grid_row);
        let c = place_axis(&cols, &it.s.grid_column);
        if by_col {
            major_of.push(c);
            minor_of.push(r);
        } else {
            major_of.push(r);
            minor_of.push(c);
        }
    }
    // Implicit tracks before the explicit grid (negative lines): shift everything.
    let low = |v: &[Result<(i32, i32), i32>]| v.iter().filter_map(|x| x.ok()).map(|x| x.0).min().unwrap_or(0).min(0);
    let (major_shift, minor_shift) = ((-low(&major_of)) as i32, (-low(&minor_of)) as i32);
    for x in major_of.iter_mut().flatten() {
        x.0 += major_shift;
        x.1 += major_shift;
    }
    for x in minor_of.iter_mut().flatten() {
        x.0 += minor_shift;
        x.1 += minor_shift;
    }
    let explicit_minor = if by_col { rows.explicit() } else { cols.explicit() } as i32 + minor_shift;
    let mut minor_len = explicit_minor;
    for m in &minor_of {
        minor_len = minor_len.max(match m {
            Ok(x) => x.1,
            Err(span) => *span,
        });
    }
    let mut occ = Occupied { minor_len: minor_len.max(1) as usize, rows: Vec::new() };
    let mut placed: Vec<Option<((i32, i32), (i32, i32))>> = vec![None; items.len()];
    // 1. Items with both positions definite.
    for i in 0..items.len() {
        if let (Ok(ma), Ok(mi)) = (major_of[i], minor_of[i]) {
            occ.mark(ma, mi);
            placed[i] = Some((ma, mi));
        }
    }
    // 2. Items locked to a major track (a definite row in row flow): the first free minor position.
    let mut cursors: Vec<(i32, i32)> = Vec::new();
    for i in 0..items.len() {
        if let (Ok(ma), Err(span)) = (major_of[i], minor_of[i]) {
            let start = if cs.grid_flow_dense { 0 } else { cursors.iter().find(|c| c.0 == ma.0).map_or(0, |c| c.1) };
            let mut c = start;
            loop {
                if occ.free(ma, (c, c + span)) || c + span > occ.minor_len as i32 + 64 {
                    break;
                }
                c += 1;
            }
            if c + span > occ.minor_len as i32 {
                // Widen the grid on the minor axis.
                let grow = (c + span) as usize;
                for row in occ.rows.iter_mut() {
                    row.resize(grow, false);
                }
                occ.minor_len = grow;
            }
            occ.mark(ma, (c, c + span));
            placed[i] = Some((ma, (c, c + span)));
            cursors.retain(|x| x.0 != ma.0);
            cursors.push((ma.0, c + span));
        }
    }
    // 3. The rest, with the auto-placement cursor (§8.5 step 4).
    let (mut cur_ma, mut cur_mi) = (0i32, 0i32);
    for i in 0..items.len() {
        if placed[i].is_some() {
            continue;
        }
        if cs.grid_flow_dense {
            cur_ma = 0;
            cur_mi = 0;
        }
        let ma_span = match major_of[i] {
            Err(s) => s,
            Ok(_) => unreachable!(),
        };
        match minor_of[i] {
            Ok(mi) => {
                // A definite minor position: next major track where it fits, after the cursor.
                if mi.0 < cur_mi {
                    cur_ma += 1;
                }
                while !occ.free((cur_ma, cur_ma + ma_span), mi) {
                    cur_ma += 1;
                }
                cur_mi = mi.0;
                occ.mark((cur_ma, cur_ma + ma_span), mi);
                placed[i] = Some(((cur_ma, cur_ma + ma_span), mi));
            }
            Err(mi_span) => {
                let mi_span = mi_span.min(occ.minor_len as i32);
                loop {
                    if cur_mi + mi_span > occ.minor_len as i32 {
                        cur_ma += 1;
                        cur_mi = 0;
                        continue;
                    }
                    if occ.free((cur_ma, cur_ma + ma_span), (cur_mi, cur_mi + mi_span)) {
                        break;
                    }
                    cur_mi += 1;
                }
                occ.mark((cur_ma, cur_ma + ma_span), (cur_mi, cur_mi + mi_span));
                placed[i] = Some(((cur_ma, cur_ma + ma_span), (cur_mi, cur_mi + mi_span)));
                cur_mi += mi_span;
            }
        }
    }
    let explicit_major = if by_col { cols.explicit() } else { rows.explicit() } as i32 + major_shift;
    let mut n_major = explicit_major;
    let mut n_minor = occ.minor_len as i32;
    for (it, p) in items.iter_mut().zip(&placed) {
        let (ma, mi) = p.unwrap_or(((0, 1), (0, 1)));
        n_major = n_major.max(ma.1);
        n_minor = n_minor.max(mi.1);
        if by_col {
            it.col = ma;
            it.row = mi;
        } else {
            it.row = ma;
            it.col = mi;
        }
    }
    let (mut ncols, mut nrows, mut col_shift, mut row_shift) =
        if by_col { (n_major, n_minor, major_shift, minor_shift) } else { (n_minor, n_major, minor_shift, major_shift) };
    // A subgrid has no implicit tracks on its subgridded axes: its items are clamped to its explicit grid (Grid 2 §9.2).
    if own[0] > 0 {
        let n = own[0] as i32;
        for it in items.iter_mut() {
            let a = (it.col.0 - col_shift).clamp(0, n - 1);
            it.col = (a, (it.col.1 - col_shift).clamp(a + 1, n));
        }
        (ncols, col_shift) = (n, 0);
    }
    if own[1] > 0 {
        let n = own[1] as i32;
        for it in items.iter_mut() {
            let a = (it.row.0 - row_shift).clamp(0, n - 1);
            it.row = (a, (it.row.1 - row_shift).clamp(a + 1, n));
        }
        (nrows, row_shift) = (n, 0);
    }
    for it in &items {
        let sub = sub_axes(&it.s);
        let span = [if sub[0] { (it.col.1 - it.col.0) as u32 } else { 0 }, if sub[1] { (it.row.1 - it.row.0) as u32 } else { 0 }];
        cx.grid_sub.span.insert(it.bx, span);
        if sub[0] || sub[1] {
            let pass = |axis: &Axis, shift: i32, (a, z): (i32, i32)| -> Vec<(String, usize)> {
                axis.names
                    .iter()
                    .filter_map(|(nm, l)| {
                        let l = *l as i32 + shift - a;
                        (0..=z - a).contains(&l).then(|| (nm.clone(), l as usize))
                    })
                    .collect()
            };
            let inherited = [
                if sub[0] { pass(&cols, col_shift, it.col) } else { Vec::new() },
                if sub[1] { pass(&rows, row_shift, it.row) } else { Vec::new() },
            ];
            cx.grid_sub.names.insert(it.bx, inherited);
        }
    }
    Placed { cols, rows, items, ncols: ncols.max(0) as usize, nrows: nrows.max(0) as usize, col_shift: col_shift as usize, row_shift: row_shift as usize }
}

/// The sizing functions of track `i` of an axis in the final grid (implicit tracks from grid-auto-*).
/// The definite height of an item's rows, when they all have fixed sizes.
fn fixed_rows_of(rows: &Axis, row_shift: usize, cs: &ComputedStyle, it: &GItem, row_gap: f32, spec_h: Option<f32>) -> Option<f32> {
    let mut sum = row_gap * (it.row.1 - it.row.0 - 1).max(0) as f32;
    for i in it.row.0..it.row.1 {
        match track_at(rows, &cs.grid_auto_rows, row_shift, i as usize) {
            CTrack::MinMax(a, b) if a == b => sum += breadth_px(a, spec_h)?,
            _ => return None,
        }
    }
    Some(sum)
}

/// An item's (min-content, max-content) margin-box widths; a percentage height in fixed rows resolves against them
/// while measuring (so a ratio inside turns it into a width).
fn item_widths(cx: &mut Cx, it: &GItem, area_h: Option<f32>, cs: &ComputedStyle) -> (f32, f32) {
    // (A replaced item gets the area's height itself: it resolves its own percentage.)
    let replaced = cx.boxes[it.bx].kind == Kind::Replaced;
    let pct = it.s.height.is_some_and(|h| h.has_pct()) || (replaced && (it.s.max_height.is_some_and(|h| h.has_pct()) || it.s.min_height.has_pct()));
    // An item stretched to a fixed area height has that height while measured: a ratio, its own or its children's
    // percentage heights see it.
    let pv = it.pad.v() + it.bd.v();
    let stretched = it.s.height.is_none()
        && matches!(it.s.height_kw, 0 | 4)
        && self_align(it.s.align_self, cs.align_items, replaced || it.s.aspect_ratio.is_some()) == Align::Stretch
        && it.margin[0].is_some()
        && it.margin[2].is_some();
    let st = area_h.filter(|_| stretched).map(|a| clamp_h(&it.s, (a - it.m(0) - it.m(2) - pv).max(0.0), Some(a), pv));
    if let (true, Some(h)) = (replaced, st) {
        let own = cx.boxes[it.bx].style.clone();
        Rc::make_mut(&mut cx.boxes[it.bx].style).height = Some(Lp::Px(h + if own.border_box_sizing { pv } else { 0.0 }));
        cx.widths.remove(&it.bx);
        let r = intrinsic::margin_box_widths(cx, it.bx);
        cx.boxes[it.bx].style = own;
        cx.widths.remove(&it.bx);
        return r;
    }
    let given = st.or(area_h.filter(|_| pct).and_then(|h| {
        if replaced { Some(h) } else { spec_height(&it.s, Some(h), pv) }
    }));
    let Some(g) = given else { return intrinsic::margin_box_widths(cx, it.bx) };
    let saved = cx.given_h.replace((it.bx, g));
    let r = intrinsic::margin_box_widths(cx, it.bx);
    cx.given_h = saved;
    r
}

/// True when tracks are sized once more in the size they make up: percentages (auto at first, §7.2.1) or flexible
/// tracks whose fractions sum below 1 (they then leave part of it free, §12.7.1).
fn resized_in_found_size(defs: &[CTrack]) -> bool {
    let fr: f32 = defs.iter().filter_map(|t| if let CTrack::MinMax(_, CBreadth::Fr(f)) = t { Some(*f) } else { None }).sum();
    let pct = defs.iter().any(|t| matches!(t, CTrack::MinMax(a, b) if [a, b].iter().any(|x| matches!(x, CBreadth::Lp(v) if v.has_pct()))));
    (fr > 0.0 && fr < 1.0) || pct
}

/// True when a child of `b` (a block or an atomic inline) has a percentage height.
fn has_pct_kid(cx: &Cx, b: BoxId) -> bool {
    let pct = |k: BoxId| cx.boxes[k].style.height.is_some_and(|h| h.has_pct());
    cx.boxes[b].children.iter().any(|&k| pct(k)) || cx.boxes[b].inlines.iter().any(|i| matches!(i, super::Inline::Atomic(k) if pct(*k)))
}

fn track_at(axis: &Axis, auto: &[CTrack], shift: usize, i: usize) -> CTrack {
    if i >= shift && i - shift < axis.tracks.len() {
        return axis.tracks[i - shift];
    }
    // Implicit tracks repeat the auto list: forwards after the explicit grid, backwards before it.
    let n = auto.len().max(1);
    if i < shift {
        let back = shift - i; // 1 = the track just before the explicit grid
        auto[(n - (back - 1) % n - 1) % n]
    } else {
        auto[(i - shift - axis.tracks.len()) % n]
    }
}

struct Track {
    min: CBreadth,
    max: CBreadth,
    fit: Option<f32>,
    base: f32,
    limit: f32,
}

impl Track {
    fn flex(&self) -> Option<f32> {
        if let CBreadth::Fr(f) = self.max { Some(f) } else { None }
    }
}

/// One item's span on the axis being sized, and its (min-content, max-content) outer contributions.
#[derive(Clone)]
struct Contrib {
    span: (usize, usize),
    min: f32,
    max: f32,
}

/// The track sizing algorithm (§11.3–§11.8) for one axis; returns the track sizes.
fn size_tracks(defs: &[CTrack], contribs: &[Contrib], avail: Option<f32>, gap: f32, stretch_auto: bool, collapsed: &[bool]) -> Vec<f32> {
    let mut tracks: Vec<Track> = defs
        .iter()
        .map(|t| {
            let (min, max, fit) = match *t {
                CTrack::MinMax(a, b) => (a, b, None),
                CTrack::FitContent(l) => (CBreadth::Auto, CBreadth::MaxContent, Some(l.resolve(avail.unwrap_or(0.0)))),
            };
            // A percentage against an indefinite size behaves as auto (§7.2.1).
            let min = match min {
                CBreadth::Lp(v) if v.has_pct() && avail.is_none() => CBreadth::Auto,
                m => m,
            };
            let max = match max {
                CBreadth::Lp(v) if v.has_pct() && avail.is_none() => CBreadth::Auto,
                m => m,
            };
            let base = breadth_px(min, avail).unwrap_or(0.0);
            let limit = match max {
                CBreadth::Fr(_) => base,
                m => breadth_px(m, avail).map_or(f32::INFINITY, |l| l.max(base)),
            };
            Track { min, max, fit, base, limit }
        })
        .collect();
    for (t, &c) in tracks.iter_mut().zip(collapsed) {
        if c {
            t.min = CBreadth::Lp(Lp::Px(0.0));
            t.max = CBreadth::Lp(Lp::Px(0.0));
            t.base = 0.0;
            t.limit = 0.0;
        }
    }
    let gaps = |span: (usize, usize)| gap * (span.1 - span.0).saturating_sub(1) as f32;
    let intrinsic_min = |t: &Track| matches!(t.min, CBreadth::Auto | CBreadth::MinContent | CBreadth::MaxContent);
    let intrinsic_max = |t: &Track| matches!(t.max, CBreadth::Auto | CBreadth::MinContent | CBreadth::MaxContent);

    // §11.5: intrinsic sizes, items spanning one track first, then by growing span; items crossing a flexible track last.
    let mut order: Vec<&Contrib> = contribs.iter().collect();
    order.sort_by_key(|c| c.span.1 - c.span.0);
    let is_flex: Vec<bool> = tracks.iter().map(|t| t.flex().is_some()).collect();
    for c in order.iter().filter(|c| !(c.span.0..c.span.1).any(|i| is_flex[i])) {
        let range = c.span.0..c.span.1;
        if range.len() == 1 {
            let t = &mut tracks[c.span.0];
            if collapsed[c.span.0] {
                continue;
            }
            let min_want = match t.min {
                CBreadth::MaxContent => c.max,
                // The automatic minimum of an item in a track with a fixed maximum is at most that maximum (§6.6).
                CBreadth::Auto => breadth_px(t.max, avail).map_or(c.min, |m| c.min.min(m)),
                CBreadth::MinContent => c.min,
                _ => 0.0,
            };
            if intrinsic_min(t) {
                t.base = t.base.max(min_want);
            }
            if intrinsic_max(t) {
                let want = match (t.max, t.fit) {
                    (_, Some(f)) => c.max.min(f).max(c.min),
                    (CBreadth::MinContent, _) => c.min,
                    _ => c.max,
                };
                t.limit = if t.limit.is_infinite() { want } else { t.limit.max(want) };
            }
            continue;
        }
        // Several tracks: the extra space goes equally to the intrinsic ones.
        let sum_base: f32 = range.clone().map(|i| tracks[i].base).sum::<f32>() + gaps(c.span);
        let grow: Vec<usize> = range.clone().filter(|&i| intrinsic_min(&tracks[i]) && !collapsed[i]).collect();
        if c.min > sum_base && !grow.is_empty() {
            let each = (c.min - sum_base) / grow.len() as f32;
            for &i in &grow {
                tracks[i].base += each;
            }
        }
        let sum_lim: f32 = range.clone().map(|i| if tracks[i].limit.is_infinite() { tracks[i].base } else { tracks[i].limit }).sum::<f32>() + gaps(c.span);
        let grow: Vec<usize> = range.clone().filter(|&i| intrinsic_max(&tracks[i]) && !collapsed[i]).collect();
        if c.max > sum_lim && !grow.is_empty() {
            let each = (c.max - sum_lim) / grow.len() as f32;
            for &i in &grow {
                let t = &mut tracks[i];
                let cur = if t.limit.is_infinite() { t.base } else { t.limit };
                t.limit = cur + each;
            }
        }
    }
    for t in tracks.iter_mut() {
        if t.limit.is_infinite() {
            t.limit = t.base;
        }
        t.limit = t.limit.max(t.base);
    }
    // Items crossing flexible tracks: their minimum goes to the flexible tracks' bases (§11.5 step 4).
    for c in contribs {
        let flex: Vec<usize> = (c.span.0..c.span.1).filter(|&i| tracks[i].flex().is_some()).collect();
        if flex.is_empty() {
            continue;
        }
        let sum: f32 = (c.span.0..c.span.1).map(|i| tracks[i].base).sum::<f32>() + gaps(c.span);
        if c.min > sum {
            let each = (c.min - sum) / flex.len() as f32;
            for &i in &flex {
                if intrinsic_min(&tracks[i]) {
                    tracks[i].base += each;
                }
            }
        }
    }

    let n = tracks.len();
    // (collapsed tracks have their gaps collapsed too, §7.2.3.2)
    let all_gaps = gap * (n - collapsed.iter().take(n).filter(|c| **c).count()).saturating_sub(1) as f32;
    // §11.6: grow the bases to their limits with the free space.
    if let Some(a) = avail {
        for _ in 0..n.max(1) {
            let free = a - all_gaps - tracks.iter().map(|t| t.base).sum::<f32>();
            let open: Vec<usize> = (0..n).filter(|&i| tracks[i].flex().is_none() && tracks[i].base < tracks[i].limit - 0.001).collect();
            if free <= 0.001 || open.is_empty() {
                break;
            }
            let each = free / open.len() as f32;
            for i in open {
                let t = &mut tracks[i];
                t.base = (t.base + each).min(t.limit);
            }
        }
    }
    // §11.7: the flexible tracks.
    if tracks.iter().any(|t| t.flex().is_some()) {
        let fr = match avail {
            Some(a) => {
                let mut inflexible = vec![false; n];
                let mut fr = 0.0;
                for _ in 0..=n {
                    let left = a - all_gaps - (0..n).filter(|&i| tracks[i].flex().is_none() || inflexible[i]).map(|i| tracks[i].base).sum::<f32>();
                    let sum: f32 = (0..n).filter(|&i| !inflexible[i]).filter_map(|i| tracks[i].flex()).sum();
                    fr = if sum > 0.0 { left.max(0.0) / sum.max(1.0) } else { 0.0 };
                    let mut changed = false;
                    for i in 0..n {
                        if let Some(f) = tracks[i].flex()
                            && !inflexible[i]
                            && tracks[i].base > fr * f
                        {
                            inflexible[i] = true;
                            changed = true;
                        }
                    }
                    if !changed {
                        break;
                    }
                }
                fr
            }
            None => {
                // The largest of the flexible tracks' own needs and the items' max-content contributions.
                let mut fr: f32 = 0.0;
                for t in &tracks {
                    if let Some(f) = t.flex() {
                        fr = fr.max(if f > 1.0 { t.base / f } else { t.base });
                    }
                }
                for c in contribs {
                    let flex: f32 = (c.span.0..c.span.1).filter_map(|i| tracks[i].flex()).sum();
                    if flex > 0.0 {
                        let fixed: f32 = (c.span.0..c.span.1).filter(|&i| tracks[i].flex().is_none()).map(|i| tracks[i].base).sum::<f32>() + gaps(c.span);
                        fr = fr.max((c.max - fixed) / flex.max(1.0));
                    }
                }
                fr
            }
        };
        for t in tracks.iter_mut() {
            if let Some(f) = t.flex() {
                t.base = t.base.max(fr * f);
            }
        }
    }
    // §11.8: stretch the auto tracks.
    if stretch_auto && let Some(a) = avail {
        let free = a - all_gaps - tracks.iter().map(|t| t.base).sum::<f32>();
        let autos: Vec<usize> = (0..n).filter(|&i| tracks[i].max == CBreadth::Auto && tracks[i].fit.is_none() && !collapsed[i]).collect();
        if free > 0.0 && !autos.is_empty() {
            for &i in &autos {
                tracks[i].base += free / autos.len() as f32;
            }
        }
    }
    tracks.into_iter().map(|t| t.base).collect()
}

/// Collapsed tracks: the empty repeated tracks of auto-fit (§7.2.3.2).
fn collapsed_tracks(axis: &Axis, shift: usize, n: usize, items: &[GItem], col: bool) -> Vec<bool> {
    let mut out = vec![false; n];
    if let Some((a, z)) = axis.auto_fit {
        for (i, o) in out.iter_mut().enumerate().take((z + shift).min(n)).skip(a + shift) {
            *o = !items.iter().any(|it| {
                let (s, e) = if col { it.col } else { it.row };
                (s as usize) <= i && i < e as usize
            });
        }
    }
    out
}

/// Offsets of the tracks after justify-content / align-content (§10.5): (start offset, extra between tracks).
fn distribute(al: Align, free: f32, n: usize) -> (f32, f32) {
    if n == 0 {
        return (0.0, 0.0);
    }
    match al {
        Align::End | Align::FlexEnd => (free, 0.0),
        Align::Center => (free / 2.0, 0.0),
        Align::SpaceBetween if n > 1 && free > 0.0 => (0.0, free / (n - 1) as f32),
        Align::SpaceAround if free > 0.0 => (free / n as f32 / 2.0, free / n as f32),
        Align::SpaceEvenly if free > 0.0 => (free / (n + 1) as f32, free / (n + 1) as f32),
        // (their fallback is `safe center`: without free space the tracks stay at the start)
        _ => (0.0, 0.0),
    }
}

fn positions(sizes: &[f32], gap: f32, off: f32, between: f32, collapsed: &[bool]) -> Vec<f32> {
    let mut out = Vec::with_capacity(sizes.len() + 1);
    let mut p = off;
    for (i, s) in sizes.iter().enumerate() {
        out.push(p);
        if !collapsed[i] {
            p += s + gap + between;
        }
    }
    out.push(p - if sizes.is_empty() { 0.0 } else { gap + between });
    out
}

/// The width-to-height ratio of a replaced box: its aspect-ratio property, else its picture's own.
pub(crate) fn replaced_ratio(b: &LBox) -> Option<f32> {
    let (iw, ih) = b.intrinsic.unwrap_or((0.0, 0.0));
    match b.style.aspect_ratio {
        Some((r, auto)) if r > 0.0 && (!auto || iw <= 0.0 || ih <= 0.0) => Some(r),
        _ => (iw > 0.0 && ih > 0.0 && !b.no_ratio).then(|| iw / ih),
    }
}

/// The self-alignment of an item on one axis: `auto` from the container, `normal` as stretch (start for replaced).
fn self_align(own: Align, container: Align, replaced: bool) -> Align {
    let a = if own == Align::Auto { container } else { own };
    match a {
        Align::Normal | Align::Auto => {
            if replaced {
                Align::Start
            } else {
                Align::Stretch
            }
        }
        a => a,
    }
}

/// Places an item in its area on one axis: auto margins take the free space, else the alignment; returns the offset.
fn fit(margin: &mut [Option<f32>; 4], start: usize, end: usize, free: f32, al: Align) -> f32 {
    match (margin[start].is_none(), margin[end].is_none()) {
        (true, true) => {
            margin[start] = Some(free.max(0.0) / 2.0);
            margin[end] = Some(free.max(0.0) / 2.0);
            0.0
        }
        (true, false) => {
            margin[start] = Some(free.max(0.0));
            0.0
        }
        (false, true) => {
            margin[end] = Some(free.max(0.0));
            0.0
        }
        _ => match al {
            Align::End | Align::FlexEnd | Align::SelfEnd => free,
            Align::Center => free / 2.0,
            _ => 0.0,
        },
    }
}

/// Lays out the items of grid container `b` (content width `w`, definite content height `spec_h` if any);
/// returns the content height.
pub fn layout_grid(cx: &mut Cx, b: BoxId, w: f32, spec_h: Option<f32>, positioned: Option<BoxId>) -> f32 {
    if cx.boxes[b].style.grid_lanes {
        return layout_lanes(cx, b, w, spec_h, positioned);
    }
    cx.boxes[b].root = true;
    let abs_mark = cx.abs.len();
    // Items are painted (and laid out) in order-modified document order (Flexbox §5.4, Grid §9).
    let mut kids = core::mem::take(&mut cx.boxes[b].children);
    kids.sort_by_key(|&k| cx.boxes[k].style.order);
    cx.boxes[b].children = kids;
    let cs = cx.boxes[b].style.clone();
    let p = place(cx, b, Some(w), spec_h, positioned, true);
    // The tracks a parent grid gives this subgrid, per axis.
    let mut given: [Option<Vec<(f32, f32)>>; 2] = [None, None];
    cx.grid_sub.given.retain(|(k, axis, t)| {
        if *k == b {
            given[*axis] = Some(t.clone());
        }
        *k != b
    });
    let given = given.map(|g| g.filter(|t| !t.is_empty()));
    let col_gap = cs.column_gap.map_or(0.0, |g| lp(g, w));
    let row_gap = cs.row_gap.map_or(0.0, |g| g.resolve_opt(spec_h).unwrap_or_else(|| lp(g, 0.0)));
    let mut items = p.items;
    let _ = &items;
    // The rows of the first pass, when this is the second: an item's area height then counts for its contribution
    // to the columns (only there: its rows are sized as before).
    let hint = cx.grid_rows_hint.as_ref().filter(|h| h.0 == b).map(|h| (h.1.clone(), h.2));
    let area_rows = |it: &GItem| -> Option<f32> {
        fixed_rows_of(&p.rows, p.row_shift, &cs, it, row_gap, spec_h).or_else(|| {
            let (sizes, gap) = hint.as_ref()?;
            let (r0, r1) = (it.row.0 as usize, it.row.1 as usize);
            (r1 <= sizes.len()).then(|| sizes[r0..r1].iter().sum::<f32>() + gap * (r1 - r0).saturating_sub(1) as f32)
        })
    };
    // A percentage row gap in an indefinite height counts as 0 while sizing, then resolves against the height found.
    let row_gap_pct = match (cs.row_gap, spec_h) {
        (Some(g), None) if g.has_pct() => Some(g),
        _ => None,
    };

    // Columns.
    let col_defs: Vec<CTrack> = (0..p.ncols).map(|i| track_at(&p.cols, &cs.grid_auto_columns, p.col_shift, i)).collect();
    let col_collapsed = collapsed_tracks(&p.cols, p.col_shift, p.ncols, &items, true);
    let (col_sizes, col_pos) = match &given[0] {
        Some(t) if t.len() == p.ncols => (t.iter().map(|x| x.1).collect(), t.iter().map(|x| x.0).collect()),
        _ => {
            let mut contribs = Vec::new();
            for it in &items {
                if sub_axes(&it.s)[0] {
                    let raw = sub_col_raw(cx, it.bx);
                    contribs.extend(sub_contribs(&raw, it, 0, col_gap));
                    continue;
                }
                let (mn, mx) = item_widths(cx, it, area_rows(it), &cs);
                contribs.push(Contrib { span: (it.col.0 as usize, it.col.1 as usize), min: mn, max: mx });
            }
            let stretch_cols = matches!(cs.justify_content, Align::Normal | Align::Stretch);
            let col_sizes = size_tracks(&col_defs, &contribs, Some(w), col_gap, stretch_cols, &col_collapsed);
            let used_w: f32 = col_sizes.iter().sum::<f32>() + col_gap * (col_collapsed.iter().filter(|c| !**c).count().saturating_sub(1)) as f32;
            let (c_off, c_between) = distribute(cs.justify_content, w - used_w, col_collapsed.iter().filter(|c| !**c).count());
            let col_pos = positions(&col_sizes, col_gap, c_off, c_between, &col_collapsed);
            (col_sizes, col_pos)
        }
    };
    let area_w = |it: &GItem| {
        let (a, z) = (it.col.0 as usize, it.col.1 as usize);
        (col_pos[z - 1] + col_sizes[z - 1] - col_pos[a]).max(0.0)
    };

    // The definite height of an item's rows, when they all have fixed sizes (for percentage heights while measuring).
    let fixed_rows = |it: &GItem| fixed_rows_of(&p.rows, p.row_shift, &cs, it, row_gap, spec_h);
    // Percentage margins and paddings of an item are of its grid area's width (§6.1: the area is its containing block).
    for it in items.iter_mut() {
        let aw = area_w(it);
        it.pad = edges(&it.s, aw).0;
        it.margin = [0, 1, 2, 3].map(|i| it.s.margin[i].map(|m| lp(m, aw)));
    }
    // Item widths, then their heights at those widths (the row contributions).
    let mut widths = Vec::new();
    let mut heights = Vec::new();
    let mut marks = Vec::new();
    for it in &items {
        let aw = area_w(it);
        let ph = it.pad.h() + it.bd.h();
        let replaced = cx.boxes[it.bx].kind == Kind::Replaced;
        let js = self_align(it.s.justify_self, if cs.justify_items == Align::Normal { Align::Normal } else { cs.justify_items }, replaced || it.s.aspect_ratio.is_some());
        let avail = (aw - it.m(1) - it.m(3) - ph).max(0.0);
        let spec = it.s.width.map(|v| lp(v, aw)).map(|v| if it.s.border_box_sizing { (v - ph).max(0.0) } else { v });
        let pv = it.pad.v() + it.bd.v();
        let area_h = fixed_rows(it);
        // aspect-ratio with a definite height gives the width.
        let spec = spec.or_else(|| {
            (!replaced && js != Align::Stretch).then(|| spec_height(&it.s, area_h, pv).and_then(|h| super::block::ratio_width(&it.s, h, ph, pv))).flatten()
        });
        let spec = match spec {
            Some(v) if it.s.width.is_none() => Some(super::block::ratio_width_min(cx, it.bx, v)),
            v => v,
        };
        // A replaced item stretched explicitly on one axis keeps its ratio on the other (csswg issue 5713); stretched
        // on both, it fills its area.
        let al = self_align(it.s.align_self, cs.align_items, replaced || it.s.aspect_ratio.is_some());
        let ratio_item = !replaced && it.s.aspect_ratio.is_some();
        let st_h = ((replaced || ratio_item) && it.s.height.is_none() && al == Align::Stretch && it.margin[0].is_some() && it.margin[2].is_some())
            .then_some(area_h)
            .flatten()
            .map(|a| clamp_h(&it.s, (a - it.m(0) - it.m(2) - pv).max(0.0), area_h, pv));
        // A non-replaced item with a ratio and neither size fills its column (`normal` stretches it there), unless
        // its height is stretched: the height then follows the ratio.
        let raw_js = if it.s.justify_self == Align::Auto { cs.justify_items } else { it.s.justify_self };
        let js = if ratio_item && st_h.is_none() && it.s.height.is_none() && matches!(raw_js, Align::Normal | Align::Auto) { Align::Stretch } else { js };
        let st_w = (replaced || (ratio_item && st_h.is_some())) && it.s.width.is_none() && js == Align::Stretch && it.margin[1].is_some() && it.margin[3].is_some();
        let cw = match spec {
            Some(v) => v,
            None if st_w => avail,
            None if let Some(h) = st_h
                && let Some(r) = replaced_ratio(&cx.boxes[it.bx]) =>
            {
                h * r
            }
            // (A replaced item's percentage sizes resolve against its fixed rows, or in the second pass its rows of
            // the first.)
            None if replaced => replaced_size(&cx.boxes[it.bx], aw, area_rows(it)).0,
            None if js == Align::Stretch && it.margin[1].is_some() && it.margin[3].is_some() => avail,
            None => shrink_to_fit(cx, it.bx, avail),
        };
        let sub = sub_axes(&it.s);
        let cw = if sub[0] {
            cx.grid_sub.given.push((it.bx, 0, sub_tracks(it, 0, &col_pos, &col_sizes, col_gap)));
            avail
        } else {
            clamp_w(&it.s, cw, aw, ph)
        };
        marks.push(cx.abs.len());
        let sh = spec_height(&it.s, area_h, pv).or(st_h);
        let sh = sh.or_else(|| (!replaced).then(|| super::block::ratio_height(&it.s, cw, ph, pv)).flatten().map(|h| clamp_h(&it.s, h, area_h, pv)));
        let h = layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, cw, sh, area_h, positioned);
        let h = clamp_h(&it.s, super::block::ratio_or_content(&it.s, sh, h), area_h, pv);
        widths.push(cw);
        heights.push(h);
    }

    // Baseline alignment in the rows (§10.6, Box Alignment 3 §9.3): the items aligned by their first baseline that
    // start in the same row share it; each is shifted down by its shim, which also counts in the row's size.
    let base_of: Vec<Option<f32>> = items
        .iter()
        .zip(&heights)
        .map(|(it, &h)| {
            let replaced = cx.boxes[it.bx].kind == Kind::Replaced;
            let al = self_align(it.s.align_self, cs.align_items, replaced || it.s.aspect_ratio.is_some());
            // (An item whose height is a percentage of its row depends on the row: it aligns at the start.)
            (al == Align::Baseline && !sub_axes(&it.s)[1] && !it.s.height.is_some_and(|h| h.has_pct()))
                .then(|| it.m(0) + it.bd.top + it.pad.top + cx.boxes[it.bx].first_baseline.unwrap_or(h + it.pad.bottom + it.bd.bottom))
        })
        .collect();
    let shim: Vec<f32> = items
        .iter()
        .zip(&base_of)
        .map(|(it, b)| {
            let Some(b) = b else { return 0.0 };
            let top = items.iter().zip(&base_of).filter(|(o, _)| o.row.0 == it.row.0).filter_map(|(_, ob)| *ob).fold(*b, f32::max);
            top - b
        })
        .collect();

    // Rows.
    let row_defs: Vec<CTrack> = (0..p.nrows).map(|i| track_at(&p.rows, &cs.grid_auto_rows, p.row_shift, i)).collect();
    let row_collapsed = collapsed_tracks(&p.rows, p.row_shift, p.nrows, &items, false);
    let contribs: Vec<Contrib> = items
        .iter()
        .zip(heights.iter().zip(&shim))
        .flat_map(|(it, (h, sh))| {
            if sub_axes(&it.s)[1]
                && let Some(raw) = cx.grid_sub.rows.get(&it.bx)
            {
                return sub_contribs(raw, it, 1, row_gap);
            }
            let o = h + it.pad.v() + it.bd.v() + it.m(0) + it.m(2) + sh;
            vec![Contrib { span: (it.row.0 as usize, it.row.1 as usize), min: o, max: o }]
        })
        .collect();
    if cx.grid_sub.span.get(&b).is_some_and(|s| s[1] > 0) {
        cx.grid_sub.rows.insert(b, contribs.clone());
    }
    let stretch_rows = matches!(cs.align_content, Align::Normal | Align::Stretch);
    let (row_sizes, row_pos, used_h, row_gap) = match &given[1] {
        Some(t) if t.len() == p.nrows => {
            let end = t.last().map_or(0.0, |x| x.0 + x.1);
            (t.iter().map(|x| x.1).collect(), t.iter().map(|x| x.0).collect(), spec_h.unwrap_or(end), row_gap)
        }
        _ => {
            let mut row_sizes = size_tracks(&row_defs, &contribs, spec_h, row_gap, stretch_rows, &row_collapsed);
            let n_rows_open = row_collapsed.iter().filter(|c| !**c).count();
            let mut used_h: f32 = row_sizes.iter().sum::<f32>() + row_gap * n_rows_open.saturating_sub(1) as f32;
            // Rows that depend on the height they make up (percentages, fractions summing below 1) are sized once
            // more in the height found (§7.2.1, §12.7.1); a min-height above the content (or a max-height below it)
            // is filled by the stretched auto and flexible rows (§12.3, §12.7.1).
            let found = clamp_h(&cs, used_h, None, { let (cp, cbd) = edges(&cs, w); cp.v() + cbd.v() });
            let refit = (found - used_h).abs() > 0.01;
            let mut fill_h = None;
            if spec_h.is_none() && (resized_in_found_size(&row_defs) || refit) && given[1].is_none() {
                row_sizes = size_tracks(&row_defs, &contribs, Some(found), row_gap, stretch_rows, &row_collapsed);
                if refit {
                    used_h = row_sizes.iter().sum::<f32>() + row_gap * n_rows_open.saturating_sub(1) as f32;
                    fill_h = Some(found);
                }
            }
            // (against the height the grid gets: its content, within its min / max height)
            let row_gap = row_gap_pct.map_or(row_gap, |g| {
                let (cp, cbd) = edges(&cs, w);
                g.resolve(clamp_h(&cs, used_h, None, cp.v() + cbd.v()))
            });
            let (r_off, r_between) = match spec_h.or(fill_h) {
                Some(h) => distribute(cs.align_content, h - used_h, n_rows_open),
                None => (0.0, 0.0),
            };
            let row_pos = positions(&row_sizes, row_gap, r_off, r_between, &row_collapsed);
            (row_sizes, row_pos, used_h, row_gap)
        }
    };
    // §12.1 step 3: an item whose percentage height had no definite rows to resolve against may contribute otherwise
    // to the columns now that the rows are sized: the grid is laid out once more with them.
    if hint.is_none()
        && given[0].is_none()
        && given[1].is_none()
        && items.iter().any(|it| {
            let pct_kid = || {
                it.s.height.is_none()
                    && self_align(it.s.align_self, cs.align_items, it.s.aspect_ratio.is_some()) == Align::Stretch
                    && has_pct_kid(cx, it.bx)
            };
            (it.s.height.is_some_and(|h| h.has_pct()) || pct_kid()) && !sub_axes(&it.s)[0] && fixed_rows_of(&p.rows, p.row_shift, &cs, it, row_gap, spec_h).is_none()
        })
    {
        let saved = cx.grid_rows_hint.replace((b, row_sizes.clone(), row_gap));
        cx.widths.clear();
        cx.abs.truncate(abs_mark);
        let h = layout_grid(cx, b, w, spec_h, positioned);
        cx.grid_rows_hint = saved;
        return h;
    }

    // The items in their areas.
    let mut first_baseline: Option<(i32, i32, f32)> = None;
    for (i, it) in items.iter_mut().enumerate() {
        let (c0, c1) = (it.col.0 as usize, it.col.1 as usize);
        let (r0, r1) = (it.row.0 as usize, it.row.1 as usize);
        let (ax, aw) = (col_pos[c0], (col_pos[c1 - 1] + col_sizes[c1 - 1] - col_pos[c0]).max(0.0));
        let (ay, ah) = (row_pos[r0], (row_pos[r1 - 1] + row_sizes[r1 - 1] - row_pos[r0]).max(0.0));
        let replaced = cx.boxes[it.bx].kind == Kind::Replaced;
        let (ph, pv) = (it.pad.h() + it.bd.h(), it.pad.v() + it.bd.v());
        let (cw, mut ch) = (widths[i], heights[i]);
        // A percentage height resolves against the grid area (§6.1: the area is the containing block).
        if it.s.height.is_some_and(|h| h.has_pct())
            && let Some(h) = spec_height(&it.s, Some(ah), pv)
        {
            ch = clamp_h(&it.s, h, Some(ah), pv);
        }
        let al = self_align(it.s.align_self, cs.align_items, replaced || it.s.aspect_ratio.is_some());
        let sub = sub_axes(&it.s);
        if sub[0] || sub[1] {
            // A subgrid is laid out again in its area with the parent's tracks (Grid 2 §9.4).
            let stretch = al == Align::Stretch && it.s.height.is_none() && matches!(it.s.height_kw, 0 | 4) && it.margin[0].is_some() && it.margin[2].is_some();
            if sub[1] || stretch {
                ch = clamp_h(&it.s, (ah - it.m(0) - it.m(2) - pv).max(0.0), spec_h, pv);
            }
            if sub[1] {
                cx.grid_sub.given.push((it.bx, 1, sub_tracks(it, 1, &row_pos, &row_sizes, row_gap)));
            }
            if sub[0] {
                cx.grid_sub.given.push((it.bx, 0, sub_tracks(it, 0, &col_pos, &col_sizes, col_gap)));
            }
            cx.abs.truncate(marks[i].min(cx.abs.len()));
            let h = layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, cw, (sub[1] || stretch).then_some(ch), Some(ah), positioned);
            if !sub[1] && !stretch {
                ch = clamp_h(&it.s, h, Some(ah), pv);
            }
        } else if al == Align::Stretch && it.s.height.is_none() && matches!(it.s.height_kw, 0 | 4) && it.margin[0].is_some() && it.margin[2].is_some() && !replaced {
            let want = clamp_h(&it.s, (ah - it.m(0) - it.m(2) - pv).max(0.0), spec_h, pv);
            if (want - ch).abs() > 0.01 || has_pct_kid(cx, it.bx) {
                ch = want;
                // The stretched height is definite (§6.6): the item's content is laid out again in it (a block's
                // children then resolve their percentage heights against it).
                cx.abs.truncate(marks[i].min(cx.abs.len()));
                layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, cw, Some(ch), Some(ah), positioned);
            }
        } else if replaced
            && replaced_ratio(&cx.boxes[it.bx]).is_none()
            && al == Align::Stretch
            && it.s.height.is_none()
            && matches!(it.s.height_kw, 0 | 4)
            && it.margin[0].is_some()
            && it.margin[2].is_some()
        {
            // A replaced item without a ratio stretches like any box once its row is sized.
            ch = clamp_h(&it.s, (ah - it.m(0) - it.m(2) - pv).max(0.0), spec_h, pv);
        }
        // Auto margins take the free space; else the self-alignment.
        let js = self_align(it.s.justify_self, cs.justify_items, replaced || it.s.aspect_ratio.is_some());
        let free_x = aw - cw - ph - it.margin[1].unwrap_or(0.0) - it.margin[3].unwrap_or(0.0);
        let free_y = ah - ch - pv - it.margin[0].unwrap_or(0.0) - it.margin[2].unwrap_or(0.0);
        let dx = fit(&mut it.margin, 3, 1, free_x, js);
        let dy = if base_of[i].is_some() { fit(&mut it.margin, 0, 2, free_y - shim[i], Align::Start) + shim[i] } else { fit(&mut it.margin, 0, 2, free_y, al) };
        let f = &mut cx.boxes[it.bx].frame;
        f.margin = Edges { top: it.m(0), right: it.m(1), bottom: it.m(2), left: it.m(3) };
        f.padding = it.pad;
        f.border = it.bd;
        f.content.x = ax + dx + it.m(3) + it.bd.left + it.pad.left;
        f.content.y = ay + dy + it.m(0) + it.bd.top + it.pad.top;
        f.content.w = cw;
        f.content.h = ch;
        let base = f.content.y + cx.boxes[it.bx].first_baseline.unwrap_or(ch + it.pad.bottom + it.bd.bottom);
        if first_baseline.is_none_or(|(r, c, _)| (it.row.0, it.col.0) < (r, c)) {
            first_baseline = Some((it.row.0, it.col.0, base));
        }
    }
    if cs.rtl {
        mirror_items(cx, b, w);
    }
    // Absolutely positioned children: the grid area of their lines is their containing block when the grid is
    // (§9.1), and they start at that area; else they start at the grid's content box start (§9.2).
    let pad = edges(&cs, w).0;
    // The edges of the grid area an absolutely positioned box's lines give (right to left: from the right edge).
    let area_of = |s: &ComputedStyle| {
        let edge = |axis: &Axis, l: &GridLine, start: bool, shift: usize, pos: &[f32], sizes: &[f32], coll: &[bool]| -> Option<f32> {
            let i = resolve_line(axis, l, start)? + shift as i32;
            if i < 0 || i as usize > sizes.len() {
                return None;
            }
            let i = i as usize;
            if (start && i < sizes.len()) || i == 0 {
                return Some(pos[i]);
            }
            // An end edge is the previous open track's end (the gap is outside; collapsed tracks lose theirs).
            Some(match (0..i).rev().find(|&j| !coll.get(j).copied().unwrap_or(false)) {
                Some(j) => pos[j] + sizes[j],
                None => pos[0],
            })
        };
        let (cs0, ce0) = (&s.grid_column.0, &s.grid_column.1);
        let (rs0, re0) = (&s.grid_row.0, &s.grid_row.1);
        let [l, t, r, bt] = [
            edge(&p.cols, cs0, true, p.col_shift, &col_pos, &col_sizes, &col_collapsed),
            edge(&p.rows, rs0, true, p.row_shift, &row_pos, &row_sizes, &row_collapsed),
            edge(&p.cols, ce0, false, p.col_shift, &col_pos, &col_sizes, &col_collapsed),
            edge(&p.rows, re0, false, p.row_shift, &row_pos, &row_sizes, &row_collapsed),
        ];
        if cs.rtl { [r.map(|r| w - r), t, l.map(|l| w - l), bt] } else { [l, t, r, bt] }
    };
    // Deeper descendants whose containing block is the grid take their area too (§9.1); not yet those in a nested
    // grid (a subgrid's lines are its own).
    let deeper = cx.abs.len();
    for i in abs_mark..deeper {
        let in_grid = cx.abs[i].origin.is_some_and(|o| matches!(cx.boxes[o].style.display, Display::Grid | Display::InlineGrid));
        if cx.abs[i].cb == Some(b) && cx.abs[i].area.is_none() && !in_grid {
            let s = cx.boxes[cx.abs[i].bx].style.clone();
            cx.abs[i].area = Some(area_of(&s));
        }
    }
    for k in cx.boxes[b].children.clone() {
        let s = cx.boxes[k].style.clone();
        if !matches!(s.position, Position::Absolute | Position::Fixed) {
            continue;
        }
        let cb = if s.position == Position::Fixed { None } else { positioned };
        let area = (cb == Some(b)).then(|| area_of(&s));
        // With auto insets the box sits at its area's start (the padding box start when the lines are auto).
        let (sx, sy) = match area {
            Some(a) => (a[0].unwrap_or(-pad.left), a[1].unwrap_or(-pad.top)),
            None => (0.0, 0.0),
        };
        // Self-alignment in the area, or in the grid's content box when the grid is not the containing block (§9.2)
        // (auto takes the container's *-items; normal, stretch and baseline act as start, last baseline as end).
        let align = Some(()).map(|_| {
            let share = |own: Align, items: Align, rtl_cb: bool, rtl_self: bool| -> f32 {
                let a = if own == Align::Auto { items } else { own };
                let start = |rtl: bool| if rtl { 1.0 } else { 0.0 };
                match a {
                    Align::Center => 0.5,
                    Align::End | Align::FlexEnd | Align::LastBaseline => 1.0 - start(rtl_cb),
                    Align::SelfEnd => 1.0 - start(rtl_self),
                    Align::SelfStart => start(rtl_self),
                    _ => start(rtl_cb),
                }
            };
            // left / right are physical: the left (or right) edge whatever the direction (Box Alignment 3 §6.1).
            let js = match s.self_safe & 12 {
                4 => 0.0,
                8 => 1.0,
                _ => share(s.justify_self, cs.justify_items, cs.rtl, s.rtl),
            };
            (
                (js, s.self_safe & 2 != 0),
                (share(s.align_self, cs.align_items, false, false), s.self_safe & 1 != 0),
            )
        });
        cx.abs.push(AbsPending { bx: k, origin: Some(b), sx, sy, rtl_w: None, cb, area, align });
    }
    let fb = first_baseline.map(|x| x.2);
    cx.boxes[b].first_baseline = fb;
    cx.boxes[b].last_baseline = fb;
    used_h.max(0.0)
}

/// (min-content, max-content) of a grid container's content box: its columns sized for an indefinite width
/// with the items' min-content (then max-content) contributions.
pub fn intrinsic_widths(cx: &mut Cx, b: BoxId) -> (f32, f32) {
    if cx.boxes[b].style.grid_lanes {
        return lanes_intrinsic_widths(cx, b);
    }
    let cs = cx.boxes[b].style.clone();
    let p = place(cx, b, None, None, None, false);
    let col_gap = cs.column_gap.map_or(0.0, |g| lp(g, 0.0));
    let defs: Vec<CTrack> = (0..p.ncols).map(|i| track_at(&p.cols, &cs.grid_auto_columns, p.col_shift, i)).collect();
    let collapsed = collapsed_tracks(&p.cols, p.col_shift, p.ncols, &p.items, true);
    let mut mins = Vec::new();
    let mut maxs = Vec::new();
    for it in &p.items {
        if sub_axes(&it.s)[0] {
            let raw = sub_col_raw(cx, it.bx);
            for c in sub_contribs(&raw, it, 0, col_gap) {
                mins.push(Contrib { span: c.span, min: c.min, max: c.min });
                maxs.push(c);
            }
            continue;
        }
        let spec_h = cs.height.and_then(|h| h.resolve_opt(None)).map(|h| if cs.border_box_sizing { (h - edges(&cs, 0.0).0.v() - edges(&cs, 0.0).1.v()).max(0.0) } else { h });
        let row_gap = cs.row_gap.map_or(0.0, |g| g.resolve_opt(spec_h).unwrap_or_else(|| lp(g, 0.0)));
        let (mn, mx) = item_widths(cx, it, fixed_rows_of(&p.rows, p.row_shift, &cs, it, row_gap, spec_h), &cs);
        let span = (it.col.0 as usize, it.col.1 as usize);
        mins.push(Contrib { span, min: mn, max: mn });
        maxs.push(Contrib { span, min: mn, max: mx });
    }
    let open = collapsed.iter().filter(|c| !**c).count();
    let gaps = col_gap * open.saturating_sub(1) as f32;
    let mn: f32 = size_tracks(&defs, &mins, None, col_gap, false, &collapsed).iter().sum::<f32>() + gaps;
    let mx: f32 = size_tracks(&defs, &maxs, None, col_gap, false, &collapsed).iter().sum::<f32>() + gaps;
    (mn, mx.max(mn))
}

/// The items of a grid-lanes container (CSS Grid 3): their lane placement (definite, or auto), the gap and the lane
/// track list, with the auto-placed items contributing to every lane they could go to (§ grid axis track sizing).
struct Lanes {
    items: Vec<(GItem, Result<(i32, i32), i32>)>,
    defs: Vec<CTrack>,
    gap: f32,
    stack_gap: f32,
    /// Each item's span in the lanes, before it is clamped to the lane count.
    spans: Vec<i32>,
    /// The tracks of an auto-fit repeat, [start, end).
    auto_fit: Option<(usize, usize)>,
}

/// The auto-fit lanes that collapse (CSS Grid 3 §3.3.1): the lanes of definitely placed items are occupied, and so
/// are as many other lanes as the auto-placed items span together; the rest of the repeat collapses.
fn lanes_collapsed(l: &Lanes) -> Vec<bool> {
    let n = l.defs.len();
    let mut out = vec![false; n];
    let Some((a, z)) = l.auto_fit else { return out };
    let mut occupied = vec![false; n];
    let mut auto = 0usize;
    for (_, place) in &l.items {
        match place {
            Ok((s, e)) => occupied[*s as usize..*e as usize].iter_mut().for_each(|o| *o = true),
            Err(span) => auto += *span as usize,
        }
    }
    for o in occupied.iter_mut().filter(|o| !**o).take(auto) {
        *o = true;
    }
    for i in a..z.min(n) {
        out[i] = !occupied[i];
    }
    out
}

/// Right to left (CSS Writing Modes 3 §2.1): the in-flow items, laid out left to right, are mirrored in the content
/// box of width `w` (their frames are relative to it).
pub(super) fn mirror_items(cx: &mut Cx, b: BoxId, w: f32) {
    for k in cx.boxes[b].children.clone() {
        if matches!(cx.boxes[k].style.position, Position::Absolute | Position::Fixed) {
            continue;
        }
        let m = cx.boxes[k].frame.margin_box();
        cx.boxes[k].frame.content.x += w - (m.x + m.w) - m.x;
    }
}

/// The auto repeat of a lane track list whose tracks are intrinsic (CSS Grid 3 §3.1.1): its index in the list and
/// its number of tracks.
fn intrinsic_repeat(list: &[CItem]) -> Option<(usize, usize)> {
    list.iter().enumerate().find_map(|(i, it)| match it {
        CItem::Repeat(RepeatCount::AutoFill | RepeatCount::AutoFit, body) => {
            let sizes: Vec<&CTrack> = body.iter().filter_map(|b| if let CItem::Size(t) = b { Some(t) } else { None }).collect();
            sizes
                .iter()
                .any(|t| matches!(t, CTrack::MinMax(mn, mx) if !matches!(mn, CBreadth::Lp(_)) && !matches!(mx, CBreadth::Lp(_))))
                .then_some((i, sizes.len()))
        }
        _ => None,
    })
}

/// The repetitions of an intrinsic auto repeat (CSS Grid 3 §3.1.1): the listing is written out often enough for
/// every auto placement of the widest spanner, every item counts as auto-placed, and the largest track at each
/// index of the repeat is its hypothetical size; with those sizes the repeat is counted like a fixed one.
fn intrinsic_repeat_count(list: &[CItem], (ri, k): (usize, usize), spans: &[i32], sizes: &[(f32, f32)], avail: f32, gap: f32) -> u32 {
    let CItem::Repeat(kind, body) = &list[ri] else { return 1 };
    let widest = spans.iter().copied().max().unwrap_or(1).max(1);
    let reps = (2 + (widest - 2).div_euclid(k.max(1) as i32)).max(1) as u32;
    let mut hyp_list = list.to_vec();
    hyp_list[ri] = CItem::Repeat(RepeatCount::Count(reps), body.clone());
    let defs = expand(&hyp_list, None, gap).tracks;
    let n = defs.len() as i32;
    let mut contribs = Vec::new();
    // Sized under a max-content constraint: the tracks reach their growth limits
    for (&span, &(mn, mx)) in spans.iter().zip(sizes) {
        let span = span.clamp(1, n.max(1));
        for a in 0..=(n - span) {
            contribs.push(Contrib { span: (a as usize, (a + span) as usize), min: mn, max: mx });
        }
    }
    // (as if the free space were unlimited).
    let sized = size_tracks(&defs, &contribs, Some(1.0e7), gap, false, &vec![false; defs.len()]);
    let start = expand(&list[..ri], None, gap).tracks.len();
    let mut hyp = vec![0.0f32; k];
    for r in 0..reps as usize {
        for (j, h) in hyp.iter_mut().enumerate() {
            *h = h.max(sized.get(start + r * k + j).copied().unwrap_or(0.0));
        }
    }
    // Count with the hypothetical sizes as fixed tracks.
    let mut j = 0;
    let fixed: Vec<CItem> = body
        .iter()
        .map(|it| match it {
            CItem::Size(_) => {
                let px = CBreadth::Lp(Lp::Px(hyp[j]));
                j += 1;
                CItem::Size(CTrack::MinMax(px, px))
            }
            other => other.clone(),
        })
        .collect();
    let mut count_list = list.to_vec();
    count_list[ri] = CItem::Repeat(*kind, fixed);
    let total = expand(&count_list, Some(avail), gap).tracks.len();
    let mut none_list = list.to_vec();
    none_list.remove(ri);
    let others = expand(&none_list, None, gap).tracks.len();
    (total.saturating_sub(others) / k.max(1)).max(1) as u32
}

fn lanes_setup(cx: &mut Cx, b: BoxId, w: Option<f32>, spec_h: Option<f32>) -> Lanes {
    lanes_setup_list(cx, b, w, spec_h, None)
}

fn lanes_setup_list(cx: &mut Cx, b: BoxId, w: Option<f32>, spec_h: Option<f32>, list_override: Option<&[CItem]>) -> Lanes {
    let cs = cx.boxes[b].style.clone();
    let row = cs.lanes_rows();
    let gap_of = |g: Option<Lp>, base: Option<f32>| {
        g.map_or(0.0, |g| g.resolve_opt(base).unwrap_or(0.0))
    };
    let (col_gap, row_gap) = (gap_of(cs.column_gap, w), gap_of(cs.row_gap, spec_h));
    let (gap, stack_gap) = if row { (row_gap, col_gap) } else { (col_gap, row_gap) };
    let (list, avail) = if row { (&cs.grid_rows, spec_h) } else { (&cs.grid_columns, w) };
    let list: &[CItem] = list_override.unwrap_or(list);
    let mut axis = expand(list, avail, gap);
    if axis.tracks.is_empty() {
        axis.tracks.push(CTrack::MinMax(CBreadth::Auto, CBreadth::Auto));
    }
    // grid-template-areas name the lines of the lane axis (§7.3).
    let areas = &cs.grid_areas;
    let mut done: Vec<&String> = Vec::new();
    for (y, r) in areas.iter().enumerate() {
        for (x, nm) in r.iter().enumerate() {
            if nm == "." || done.contains(&nm) {
                continue;
            }
            done.push(nm);
            let (a, z) = if row {
                (y, areas.iter().rposition(|rr| &rr[x] == nm).unwrap_or(y) + 1)
            } else {
                (x, r.iter().rposition(|m| m == nm).unwrap_or(x) + 1)
            };
            axis.names.push((alloc::format!("{}-start", nm), a));
            axis.names.push((alloc::format!("{}-end", nm), z));
        }
    }
    let n = axis.tracks.len() as i32;
    let mut items = Vec::new();
    let mut spans = Vec::new();
    for k in cx.boxes[b].children.clone() {
        let s = cx.boxes[k].style.clone();
        if matches!(s.position, Position::Absolute | Position::Fixed) {
            continue;
        }
        let (pad, bd) = edges(&s, w.unwrap_or(0.0));
        let margin = [0, 1, 2, 3].map(|i| s.margin[i].map(|m| lp(m, w.unwrap_or(0.0))));
        let lines = if row { &s.grid_row } else { &s.grid_column };
        let raw = place_axis(&axis, lines);
        let place = match raw {
            Ok((a, z)) => {
                let a = a.clamp(0, n - 1);
                Ok((a, z.clamp(a + 1, n)))
            }
            Err(span) => Err(span.clamp(1, n)),
        };
        let span = match raw {
            Ok((a, z)) => z - a,
            Err(span) => span,
        };
        // A subgrid item is one only on the grid axis (CSS Grid 3 §2.6); on the stacking axis `subgrid` acts as none.
        let sub = sub_axes(&s);
        let n_sub = span.clamp(1, n) as u32;
        cx.grid_sub.span.insert(k, [if sub[0] && !row { n_sub } else { 0 }, if sub[1] && row { n_sub } else { 0 }]);
        cx.grid_sub.names.remove(&k);
        items.push((GItem { bx: k, s, pad, bd, margin, col: (0, 0), row: (0, 0) }, place, span));
    }
    items.sort_by_key(|(it, _, _)| it.s.order);
    for (_, _, span) in &items {
        spans.push(*span);
    }
    let items = items.into_iter().map(|(it, place, _)| (it, place)).collect();
    Lanes { items, defs: axis.tracks, gap, stack_gap, spans, auto_fit: axis.auto_fit }
}

/// The contributions of the items to the lanes: a definite item to its own lanes, an auto-placed one to every place.
/// A subgrid item gives its own items' contributions instead (`sizes` is ignored for it).
fn lane_contribs(cx: &mut Cx, l: &Lanes, row: bool, sizes: &[(f32, f32)]) -> Vec<Contrib> {
    let n = l.defs.len() as i32;
    let mut out = Vec::new();
    for ((it, place), &(mn, mx)) in l.items.iter().zip(sizes) {
        let axis = row as usize;
        if sub_axes(&it.s)[axis] {
            let raw = if row { cx.grid_sub.rows.get(&it.bx).cloned() } else { Some(sub_col_raw(cx, it.bx)) };
            if let Some(raw) = raw {
                let at: Vec<(i32, i32)> = match place {
                    Ok(p) => vec![*p],
                    Err(span) => (0..=(n - span)).map(|a| (a, a + span)).collect(),
                };
                for span in at {
                    let g = GItem { bx: it.bx, s: it.s.clone(), pad: it.pad, bd: it.bd, margin: it.margin, col: span, row: span };
                    out.extend(sub_contribs(&raw, &g, axis, l.gap));
                }
                continue;
            }
        }
        match place {
            Ok((a, z)) => out.push(Contrib { span: (*a as usize, *z as usize), min: mn, max: mx }),
            Err(span) => {
                for a in 0..=(n - span) {
                    out.push(Contrib { span: (a as usize, (a + span) as usize), min: mn, max: mx });
                }
            }
        }
    }
    out
}

fn layout_lanes(cx: &mut Cx, b: BoxId, w: f32, spec_h: Option<f32>, positioned: Option<BoxId>) -> f32 {
    cx.boxes[b].root = true;
    let mut kids = core::mem::take(&mut cx.boxes[b].children);
    kids.sort_by_key(|&k| cx.boxes[k].style.order);
    cx.boxes[b].children = kids;
    let cs = cx.boxes[b].style.clone();
    let row = cs.lanes_rows();
    let mut l = lanes_setup(cx, b, Some(w), spec_h);
    let tol = match cs.fit_tolerance {
        None => cs.font_size,
        Some(t) => t.resolve(if row { w } else { spec_h.unwrap_or(0.0) }),
    };

    // Column lanes: widths from the items' inline contributions; each item laid out at its lane width.
    // Row lanes: the items' widths are their max-content (fit-content) widths; the heights at those widths size the lanes.
    let mut widths = Vec::new();
    let mut outer_sizes = Vec::new();
    if row {
        for (it, _) in &l.items {
            let ph = it.pad.h() + it.bd.h();
            let spec = it.s.width.map(|v| lp(v, w)).map(|v| if it.s.border_box_sizing { (v - ph).max(0.0) } else { v });
            let cw = match spec {
                Some(v) => v,
                None if cx.boxes[it.bx].kind == Kind::Replaced => replaced_size(&cx.boxes[it.bx], w, None).0,
                None => shrink_to_fit(cx, it.bx, (w - it.m(1) - it.m(3) - ph).max(0.0)),
            };
            let cw = clamp_w(&it.s, cw, w, ph);
            let pv = it.pad.v() + it.bd.v();
            let sh = spec_height(&it.s, None, pv);
            let mark = cx.abs.len();
            let h = layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, cw, sh, None, positioned);
            cx.abs.truncate(mark);
            let h = clamp_h(&it.s, sh.unwrap_or(h), None, pv);
            widths.push(cw);
            let o = h + pv + it.m(0) + it.m(2);
            outer_sizes.push((o, o));
        }
    } else {
        for (it, _) in &l.items {
            outer_sizes.push(intrinsic::margin_box_widths(cx, it.bx));
        }
    }
    let avail = if row { spec_h } else { Some(w) };
    let list = if row { &cs.grid_rows } else { &cs.grid_columns };
    if let Some(r) = intrinsic_repeat(list)
        && let Some(a) = avail
    {
        let count = intrinsic_repeat_count(list, r, &l.spans, &outer_sizes, a, l.gap);
        let mut fixed = list.to_vec();
        let mut fit = false;
        if let CItem::Repeat(kind, body) = &list[r.0] {
            fit = *kind == RepeatCount::AutoFit;
            fixed[r.0] = CItem::Repeat(RepeatCount::Count(count), body.clone());
        }
        l = lanes_setup_list(cx, b, Some(w), spec_h, Some(&fixed));
        if fit {
            let start = expand(&list[..r.0], None, l.gap).tracks.len();
            l.auto_fit = Some((start, start + count as usize * r.1));
        }
    }
    // A subgrid on the lane axis: the lanes are the tracks its parent gives (CSS Grid 3 §2.6).
    let axis_i = usize::from(row);
    let mut given: Option<Vec<(f32, f32)>> = None;
    cx.grid_sub.given.retain(|(k, axis, t)| {
        if *k == b && *axis == axis_i && !t.is_empty() {
            given = Some(t.clone());
        }
        !(*k == b && *axis == axis_i)
    });
    if let Some(t) = &given
        && l.defs.len() != t.len()
    {
        let fixed: Vec<CItem> = t.iter().map(|x| CItem::Size(CTrack::MinMax(CBreadth::Lp(Lp::Px(x.1)), CBreadth::Lp(Lp::Px(x.1))))).collect();
        l = lanes_setup_list(cx, b, Some(w), spec_h, Some(&fixed));
    }
    let n = l.defs.len();
    let collapsed = lanes_collapsed(&l);
    let open = collapsed.iter().filter(|c| !**c).count();
    let contribs: Vec<Contrib> = lane_contribs(cx, &l, row, &outer_sizes)
        .into_iter()
        .filter(|c| matches!(c.span, (a, z) if !collapsed[a..z].iter().any(|x| *x)) || l.auto_fit.is_none())
        .collect();
    let stretch = matches!(if row { cs.align_content } else { cs.justify_content }, Align::Normal | Align::Stretch);
    let given = given.filter(|t| t.len() == n);
    let sizes = match &given {
        Some(t) => t.iter().map(|x| x.1).collect(),
        None => size_tracks(&l.defs, &contribs, avail, l.gap, stretch, &collapsed),
    };
    let mut used: f32 = sizes.iter().sum::<f32>() + l.gap * open.saturating_sub(1) as f32;
    // Rows of indefinite height are sized again in the height found: their own, within min / max height (§12.3,
    // §12.7.1).
    let found = if row { clamp_h(&cs, used, None, { let (cp, cbd) = edges(&cs, w); cp.v() + cbd.v() }) } else { used };
    let refit = (found - used).abs() > 0.01;
    let sizes = if avail.is_none() && given.is_none() && (resized_in_found_size(&l.defs) || refit) {
        size_tracks(&l.defs, &contribs, Some(found), l.gap, stretch, &collapsed)
    } else {
        sizes
    };
    let avail = if avail.is_none() && given.is_none() && refit {
        used = sizes.iter().sum::<f32>() + l.gap * open.saturating_sub(1) as f32;
        Some(found)
    } else {
        avail
    };
    let (off, between) = match avail {
        Some(a) => distribute(if row { cs.align_content } else { cs.justify_content }, a - used, open),
        None => (0.0, 0.0),
    };
    let mut pos = match &given {
        Some(t) => t.iter().map(|x| x.0).collect(),
        None => positions(&sizes, l.gap, off, between, &collapsed),
    };
    let lane_total = avail.unwrap_or(used);
    if cs.lanes_track_reverse {
        // Lane 1 at the end of the grid axis.
        for i in 0..n {
            pos[i] = lane_total - pos[i] - sizes[i];
        }
    }
    let lane_span = |a: usize, z: usize| -> (f32, f32) {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for i in a..z {
            lo = lo.min(pos[i]);
            hi = hi.max(pos[i] + sizes[i]);
        }
        (lo, (hi - lo).max(0.0))
    };

    // Stacking: each item goes where it sits earliest; among the places tied with it (within the tolerance), the
    // first at or after the auto-placement cursor (the line after the last auto-placed item), else the first one
    // (CSS Grid 3 §4.4).
    let mut running = vec![0.0f32; n];
    let mut cursor = 0usize;
    let mut placed = Vec::new();
    // Dense packing (grid-lanes-pack: dense): what each lane holds, (start, end) on the stacking axis.
    let dense = cs.lanes_dense || cs.grid_flow_dense;
    let mut held: Vec<Vec<(f32, f32)>> = vec![Vec::new(); n];
    for (idx, (it, place)) in l.items.iter_mut().enumerate() {
        let prev_cursor = cursor;
        let (a, z) = match *place {
            Ok((a, z)) => (a as usize, z as usize),
            Err(span) => {
                let span = span as usize;
                let at = |s: usize| running[s..s + span].iter().copied().fold(0.0f32, f32::max);
                // A collapsed lane takes no auto-placed item.
                let ok = |s: &usize| !collapsed[*s..*s + span].iter().any(|c| *c);
                let best = (0..=n - span).filter(ok).map(at).fold(f32::MAX, f32::min);
                let tied = |s: &usize| at(*s) <= best + tol + 0.001;
                let s = (cursor..=n - span).filter(ok).find(tied).or_else(|| (0..=n - span).filter(ok).find(tied)).unwrap_or(0);
                cursor = s + span;
                (s, s + span)
            }
        };
        let start = running[a..z].iter().copied().fold(0.0f32, f32::max);
        let (lane_pos, lane_size) = lane_span(a, z);
        let replaced = cx.boxes[it.bx].kind == Kind::Replaced;
        let (ph, pv) = (it.pad.h() + it.bd.h(), it.pad.v() + it.bd.v());
        let (cw, ch, extent);
        if row {
            // The lane is the item's height (stretched unless aligned otherwise).
            let al = self_align(it.s.align_self, cs.align_items, replaced);
            // (A replaced item's percentage height is of its lane, now sized: its width follows.)
            let w0 = if replaced && it.s.width.is_none() && it.s.height.is_some_and(|h| h.has_pct()) {
                clamp_w(&it.s, replaced_size(&cx.boxes[it.bx], w, Some(lane_size)).0, w, ph)
            } else {
                widths[idx]
            };
            let natural = outer_sizes[idx].0 - pv - it.m(0) - it.m(2);
            let sub = sub_axes(&it.s)[1] && !cs.lanes_track_reverse;
            let h = if sub {
                it.row = (a as i32, z as i32);
                cx.grid_sub.given.push((it.bx, 1, sub_tracks(it, 1, &pos, &sizes, l.gap)));
                (lane_size - it.m(0) - it.m(2) - pv).max(0.0)
            } else if al == Align::Stretch && it.s.height.is_none() && matches!(it.s.height_kw, 0 | 4) && it.margin[0].is_some() && it.margin[2].is_some() && !replaced {
                clamp_h(&it.s, (lane_size - it.m(0) - it.m(2) - pv).max(0.0), None, pv)
            } else if it.s.height.is_some_and(|v| v.has_pct()) {
                // A percentage height is of the lane, now that it is sized.
                let sh = spec_height(&it.s, Some(lane_size), pv).unwrap_or(natural);
                clamp_h(&it.s, sh, Some(lane_size), pv)
            } else {
                natural
            };
            let mark = cx.abs.len();
            layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, w0, Some(h), Some(lane_size), positioned);
            let _ = mark;
            let free = lane_size - h - pv - it.margin[0].unwrap_or(0.0) - it.margin[2].unwrap_or(0.0);
            let dy = fit(&mut it.margin, 0, 2, free, al);
            cw = w0;
            ch = h;
            extent = w0 + ph + it.m(1) + it.m(3);
            it.col = (0, 0);
            placed.push((idx, start, lane_pos + dy, a, z, extent));
        } else {
            let js = self_align(it.s.justify_self, cs.justify_items, replaced);
            let avail_w = (lane_size - it.m(1) - it.m(3) - ph).max(0.0);
            let spec = it.s.width.map(|v| lp(v, lane_size)).map(|v| if it.s.border_box_sizing { (v - ph).max(0.0) } else { v });
            let w0 = match spec {
                Some(v) => v,
                None if js == Align::Stretch && it.margin[1].is_some() && it.margin[3].is_some() => avail_w,
                None if replaced => replaced_size(&cx.boxes[it.bx], lane_size, None).0,
                None => shrink_to_fit(cx, it.bx, avail_w),
            };
            let w0 = clamp_w(&it.s, w0, lane_size, ph);
            let w0 = if sub_axes(&it.s)[0] && !cs.lanes_track_reverse {
                it.col = (a as i32, z as i32);
                cx.grid_sub.given.push((it.bx, 0, sub_tracks(it, 0, &pos, &sizes, l.gap)));
                avail_w
            } else {
                w0
            };
            let sh = spec_height(&it.s, None, pv).or_else(|| (!replaced).then(|| super::block::ratio_height(&it.s, w0, ph, pv)).flatten());
            let h = layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, w0, sh, None, positioned);
            let h = clamp_h(&it.s, sh.unwrap_or(h), None, pv);
            let free = lane_size - w0 - ph - it.margin[1].unwrap_or(0.0) - it.margin[3].unwrap_or(0.0);
            let dx = fit(&mut it.margin, 3, 1, free, js);
            cw = w0;
            ch = h;
            extent = h + pv + it.m(0) + it.m(2);
            placed.push((idx, start, lane_pos + dx, a, z, extent));
        }
        let (mut a, mut z, mut start) = (a, z, start);
        if dense {
            // The earliest opening the item fits in (then the start-most), among the places of the same lane size
            // (its layout stays valid there); a definitely placed item keeps its lanes.
            let span = z - a;
            let size = lane_span(a, z).1;
            let firsts: Vec<usize> = if place.is_ok() { alloc::vec![a] } else { (0..=n - span).filter(|&s| !collapsed[s..s + span].iter().any(|c| *c)).collect() };
            let fits = |s: usize, y: f32| (s..s + span).all(|j| held[j].iter().all(|&(h0, h1)| y + extent + l.stack_gap <= h0 + 0.01 || y >= h1 + l.stack_gap - 0.01));
            // (With the fit tolerance: the start-most of the places within it of the earliest one.)
            let mut options: Vec<(f32, usize)> = alloc::vec![(start, a)];
            for &s in &firsts {
                if (lane_span(s, s + span).1 - size).abs() > 0.5 {
                    continue;
                }
                let ys = core::iter::once(0.0).chain((s..s + span).flat_map(|j| held[j].iter().map(|h| h.1 + l.stack_gap)));
                for y in ys {
                    if y < start - 0.01 && fits(s, y) {
                        options.push((y, s));
                    }
                }
            }
            let earliest = options.iter().map(|o| o.0).fold(f32::MAX, f32::min);
            let best = options
                .iter()
                .filter(|o| o.0 <= earliest + tol + 0.01)
                .min_by(|p, q| p.1.cmp(&q.1).then(p.0.partial_cmp(&q.0).unwrap_or(core::cmp::Ordering::Equal)))
                .copied()
                .filter(|&(y, s)| (y, s) != (start, a));
            if let Some((y, s)) = best
                && let Some(p) = placed.last_mut()
            {
                let off = p.2 - lane_span(a, z).0;
                // (Backfilling leaves the cursor where it was.)
                if place.is_err() {
                    cursor = prev_cursor;
                }
                (a, z, start) = (s, s + span, y);
                *p = (idx, start, lane_span(a, z).0 + off, a, z, extent);
            }
            for h in held.iter_mut().take(z).skip(a) {
                h.push((start, start + extent));
            }
        }
        for r in running.iter_mut().take(z).skip(a) {
            *r = r.max(start + extent + l.stack_gap);
        }
        let f = &mut cx.boxes[it.bx].frame;
        f.padding = it.pad;
        f.border = it.bd;
        f.content.w = cw;
        f.content.h = ch;
    }
    let stack_total = if l.items.is_empty() { 0.0 } else { (running.iter().copied().fold(0.0f32, f32::max) - l.stack_gap).max(0.0) };
    // The container's size on the stacking axis: definite, or the tallest lane.
    let stack_size = if row { w } else { spec_h.unwrap_or(stack_total) };
    // On the stacking axis an item's room reaches the next item below it in any of its lanes, or the container's end:
    // an explicit `stretch` (normal acts as start there) fills it, center / end move the item in it.
    let mut placed = placed;
    // (Below it in its lanes, whatever the order they were placed in: dense packing fills openings above others.)
    let starts: Vec<(f32, usize, usize)> = placed.iter().map(|q| (q.1, q.3, q.4)).collect();
    for i in 0..placed.len() {
        let (idx, start, _, a, z, extent) = placed[i];
        let it = &l.items[idx].0;
        let (own, all) = if row { (it.s.justify_self, cs.justify_items) } else { (it.s.align_self, cs.align_items) };
        let al = if own == Align::Auto { all } else { own };
        let size_set = if row { it.s.width.is_some() } else { it.s.height.is_some() };
        let auto_margin = if row { it.margin[1].is_none() || it.margin[3].is_none() } else { it.margin[0].is_none() || it.margin[2].is_none() };
        let next = starts.iter().enumerate().filter(|&(j, q)| j != i && q.1 < z && a < q.2 && (q.0 > start + 0.01 || (q.0 >= start - 0.01 && j > i))).map(|(_, q)| q.0 - l.stack_gap).fold(f32::MAX, f32::min);
        let limit = if next < f32::MAX { next } else { stack_size };
        let grow = limit - start - extent;
        // center / end: the item moves within that room. The room runs in the placement direction: under
        // fill-reverse start / end (physical) swap, flex-start / flex-end (flow-start / flow-end) follow placement.
        let rev = cs.lanes_fill_reverse;
        let shift = match al {
            Align::Center => 0.5,
            Align::FlexEnd => 1.0,
            Align::End | Align::SelfEnd if !rev => 1.0,
            Align::Start | Align::SelfStart if rev => 1.0,
            _ => 0.0,
        };
        if shift > 0.0 && !auto_margin {
            placed[i].1 += (grow * shift).max(0.0);
            continue;
        }
        if al != Align::Stretch || size_set || auto_margin || cx.boxes[it.bx].kind == Kind::Replaced {
            continue;
        }
        if grow > 0.0 {
            let f = &mut cx.boxes[it.bx].frame;
            if row {
                let w2 = clamp_w(&it.s, f.content.w + grow, w, it.pad.h() + it.bd.h());
                placed[i].5 += w2 - f.content.w;
                f.content.w = w2;
            } else {
                let pv = it.pad.v() + it.bd.v();
                let h2 = clamp_h(&it.s, f.content.h + grow, spec_h, pv);
                placed[i].5 += h2 - f.content.h;
                let cw = f.content.w;
                // The stretched height is definite: the content is laid out again in it.
                layout_box_content(cx, it.bx, &it.s, it.pad, it.bd, cw, Some(h2), Some(h2), positioned);
                cx.boxes[it.bx].frame.content.h = h2;
            }
        }
    }
    let mut first_baseline = None;
    for (idx, start, lane_off, _, _, extent) in placed {
        let it = &l.items[idx].0;
        let s = if cs.lanes_fill_reverse { stack_size - start - extent } else { start };
        let f = &mut cx.boxes[it.bx].frame;
        f.margin = Edges { top: it.m(0), right: it.m(1), bottom: it.m(2), left: it.m(3) };
        let (x, y) = if row { (s, lane_off) } else { (lane_off, s) };
        f.content.x = x + it.m(3) + it.bd.left + it.pad.left;
        f.content.y = y + it.m(0) + it.bd.top + it.pad.top;
        let (cy, chh) = (f.content.y, f.content.h);
        if first_baseline.is_none() {
            first_baseline = Some(cy + cx.boxes[it.bx].first_baseline.unwrap_or(chh + it.pad.bottom + it.bd.bottom));
        }
    }
    for k in cx.boxes[b].children.clone() {
        let s = cx.boxes[k].style.clone();
        if matches!(s.position, Position::Absolute | Position::Fixed) {
            let cb = if s.position == Position::Fixed { None } else { positioned };
            cx.abs.push(AbsPending { bx: k, origin: Some(b), sx: 0.0, sy: 0.0, rtl_w: None, cb, area: None, align: None });
        }
    }
    cx.boxes[b].first_baseline = first_baseline;
    cx.boxes[b].last_baseline = first_baseline;
    let _ = &mut l;
    if row { used } else { stack_total }
}

/// (min-content, max-content) widths of a grid-lanes container.
fn lanes_intrinsic_widths(cx: &mut Cx, b: BoxId) -> (f32, f32) {
    let cs = cx.boxes[b].style.clone();
    let l = lanes_setup(cx, b, None, None);
    let sizes: Vec<(f32, f32)> = l.items.iter().map(|(it, _)| intrinsic::margin_box_widths(cx, it.bx)).collect();
    if cs.lanes_rows() {
        // Every item could be in one lane: the widest single item, or all of them side by side.
        let mn = sizes.iter().map(|s| s.0).fold(0.0, f32::max);
        let mx = sizes.iter().map(|s| s.1).sum::<f32>() + l.stack_gap * sizes.len().saturating_sub(1) as f32;
        return (mn, mx.max(mn));
    }
    let n = l.defs.len();
    let gaps = l.gap * n.saturating_sub(1) as f32;
    let no = vec![false; n];
    let mins: Vec<(f32, f32)> = sizes.iter().map(|s| (s.0, s.0)).collect();
    let min_c: Vec<Contrib> = lane_contribs(cx, &l, false, &mins).into_iter().map(|c| Contrib { max: c.min, ..c }).collect();
    let max_c = lane_contribs(cx, &l, false, &sizes);
    let mn: f32 = size_tracks(&l.defs, &min_c, None, l.gap, false, &no).iter().sum::<f32>() + gaps;
    let mx: f32 = size_tracks(&l.defs, &max_c, None, l.gap, false, &no).iter().sum::<f32>() + gaps;
    (mn, mx.max(mn))
}
