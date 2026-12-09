//! Tables (CSS 2.1 §17): the grid of rows and cells (colspan / rowspan), the automatic column widths
//! (§17.5.2.2: every column between its min-content and max-content width), border-spacing,
//! row heights, vertical-align in cells, captions above or below.

use super::block::{Cx, clamp_h, clamp_w, edges, layout_root_content, lp, spec_height};
use super::{BoxId, CBorder, Frame};
use crate::style::{BorderStyle, ComputedStyle, Lp, VerticalAlign};
use alloc::{rc::Rc, vec, vec::Vec};

struct Grid {
    /// (cell, row, column, colspan, rowspan)
    cells: Vec<(BoxId, usize, usize, usize, usize)>,
    cols: usize,
    rows: usize,
}

fn grid(cx: &Cx, t: BoxId) -> Grid {
    let rows = &cx.boxes[t].children;
    let mut taken: Vec<Vec<bool>> = vec![Vec::new(); rows.len()];
    let mut cells = Vec::new();
    let mut cols = 0;
    for (ri, &r) in rows.iter().enumerate() {
        let mut c = 0;
        for &cell in &cx.boxes[r].children {
            while taken[ri].get(c).copied().unwrap_or(false) {
                c += 1;
            }
            let cs = cx.boxes[cell].colspan.max(1) as usize;
            let rs_raw = cx.boxes[cell].rowspan as usize;
            // rowspan=0 spans to the end of the table (of the row group, at N1 of the table).
            let rs = if rs_raw == 0 { rows.len() - ri } else { rs_raw.min(rows.len() - ri) }.max(1);
            for rr in ri..ri + rs {
                let row = &mut taken[rr];
                if row.len() < c + cs {
                    row.resize(c + cs, false);
                }
                for x in c..c + cs {
                    row[x] = true;
                }
            }
            cells.push((cell, ri, c, cs, rs));
            c += cs;
            cols = cols.max(c);
        }
        cols = cols.max(taken[ri].len());
    }
    // Columns past the cells exist only up to the last one with a definite, non-zero length width (a percentage or
    // an auto width has nothing to size it).
    let extra = cx.boxes[t].cols.iter().rposition(|c| matches!(c, Some(crate::style::Lp::Px(v)) if *v > 0.0)).map_or(0, |i| i + 1);
    cols = cols.max(extra);
    Grid { cells, cols, rows: rows.len() }
}

fn spacing(cx: &Cx, t: BoxId) -> (f32, f32) {
    let s = &cx.boxes[t].style;
    if s.border_collapse { (0.0, 0.0) } else { s.border_spacing }
}

/// Column (min, max) widths of the cells' border boxes.
fn columns(cx: &mut Cx, t: BoxId, g: &Grid) -> (Vec<f32>, Vec<f32>) {
    let mut mn = vec![0.0f32; g.cols];
    let mut mx = vec![0.0f32; g.cols];
    // A fixed `<col>` width is a minimum.
    for (i, c) in cx.boxes[t].cols.iter().enumerate().take(g.cols) {
        if let Some(Lp::Px(v)) = c {
            mn[i] = mn[i].max(*v);
            mx[i] = mx[i].max(*v);
        }
    }
    let mut multi = Vec::new();
    for &(cell, _, c, cs, _) in &g.cells {
        let (a, z) = super::intrinsic::margin_box_widths(cx, cell);
        if cs == 1 {
            mn[c] = mn[c].max(a);
            mx[c] = mx[c].max(z);
        } else {
            multi.push((c, cs, a, z));
        }
    }
    // Spanning cells: spread what the spanned columns lack, evenly.
    multi.sort_by_key(|m| m.1);
    for (c, cs, a, z) in multi {
        let have_mn: f32 = mn[c..c + cs].iter().sum();
        let have_mx: f32 = mx[c..c + cs].iter().sum();
        if a > have_mn {
            let add = (a - have_mn) / cs as f32;
            for v in &mut mn[c..c + cs] {
                *v += add;
            }
        }
        if z > have_mx {
            let add = (z - have_mx) / cs as f32;
            for v in &mut mx[c..c + cs] {
                *v += add;
            }
        }
    }
    for i in 0..g.cols {
        mx[i] = mx[i].max(mn[i]);
    }
    (mn, mx)
}

/// The fixed table layout's column widths (CSS 2.1 §17.5.2.1) for a content width `w`: a `<col>` width, else the
/// first row's cell width (split over its span), else an equal share of what is left; extra width goes to the
/// automatic columns, else to all in proportion.
fn fixed_columns(cx: &mut Cx, t: BoxId, g: &Grid, w: f32, hs: f32) -> Vec<f32> {
    let n = g.cols;
    let fixed = fixed_specified(cx, t, g, w, hs);
    let avail = (w - hs * (n as f32 + 1.0)).max(0.0);
    let used: f32 = fixed.iter().flatten().sum();
    let autos = fixed.iter().filter(|f| f.is_none()).count();
    let left = (avail - used).max(0.0);
    if autos > 0 {
        return fixed.iter().map(|f| f.unwrap_or(left / autos as f32)).collect();
    }
    if used > 0.0 {
        fixed.iter().map(|f| f.unwrap_or(0.0) * (1.0 + left / used)).collect()
    } else {
        vec![avail / n.max(1) as f32; n]
    }
}

/// The fixed layout's specified column widths (None: automatic).
fn fixed_specified(cx: &mut Cx, t: BoxId, g: &Grid, w: f32, hs: f32) -> Vec<Option<f32>> {
    let n = g.cols;
    // Percentages of the width the columns share (without the spacing).
    let base = (w - hs * (n as f32 + 1.0)).max(0.0);
    let mut fixed: Vec<Option<f32>> = (0..n).map(|i| cx.boxes[t].cols.get(i).copied().flatten().map(|v| lp(v, base).max(0.0))).collect();
    for &(cell, ri, c, cs, _) in &g.cells {
        if ri != 0 {
            continue;
        }
        let s = cx.boxes[cell].style.clone();
        let Some(cw) = s.width else { continue };
        let (p, b) = edges(&s, w);
        let bw = lp(cw, base) + if s.border_box_sizing { 0.0 } else { p.h() + b.h() };
        let part = (bw - hs * (cs as f32 - 1.0)).max(0.0) / cs as f32;
        for f in fixed.iter_mut().skip(c).take(cs) {
            if f.is_none() {
                *f = Some(part);
            }
        }
    }
    fixed
}

fn is_fixed(s: &crate::style::ComputedStyle) -> bool {
    s.table_layout_fixed && s.width.is_some()
}

/// A border candidate: (style, width, color, its style, origin rank: cell 6, row 5, row group 4, column 3,
/// column group 2, table 1).
type Cand = (BorderStyle, f32, crate::css::color::Color, Rc<ComputedStyle>, u8);

fn cand(s: &Rc<ComputedStyle>, side: usize, origin: u8) -> Cand {
    (s.border_style[side], s.border_width[side], s.border_color[side], s.clone(), origin)
}

/// The border-conflict winner (CSS 2.1 §17.6.2.1): hidden wins, none loses, then the wider, then by style
/// (double, solid, dashed, dotted, ridge, outset, groove, inset), then the cell over the row, row group, column, column group and table;
/// among equals the first one (the one left / above).
fn winner(cands: Vec<Cand>) -> Option<Cand> {
    let rank = |s: BorderStyle| match s {
        BorderStyle::Double => 8,
        BorderStyle::Solid => 7,
        BorderStyle::Dashed => 6,
        BorderStyle::Dotted => 5,
        BorderStyle::Ridge => 4,
        BorderStyle::Outset => 3,
        BorderStyle::Groove => 2,
        BorderStyle::Inset => 1,
        _ => 0,
    };
    if let Some(h) = cands.iter().find(|c| c.0 == BorderStyle::Hidden) {
        return Some(h.clone());
    }
    let mut best: Option<Cand> = None;
    for c in cands {
        if c.0 == BorderStyle::None || c.1 <= 0.0 {
            continue;
        }
        let better = match &best {
            None => true,
            Some(b) => (c.1, rank(c.0), c.4) > (b.1, rank(b.0), b.4),
        };
        if better {
            best = Some(c);
        }
    }
    best
}

/// border-collapse: collapse — every cell side gets the winning border of the cells, rows, row groups and table
/// meeting there; the cell is laid out with half of each (its style's borders are replaced by those halves) and
/// the whole border is drawn centred on the grid line. The table itself keeps half of its border and no padding
/// (see `edges`).
fn collapse_borders(cx: &mut Cx, t: BoxId, g: &Grid) {
    let ts = cx.boxes[t].border_src.clone().unwrap_or_else(|| cx.boxes[t].style.clone());
    if !ts.border_collapse {
        return;
    }
    let mut outer = [0.0f32; 4];
    let rows = cx.boxes[t].children.clone();
    // The cell covering each slot.
    let mut owner = vec![vec![None::<usize>; g.cols]; g.rows];
    for (k, &(_, r, c, cs, rs)) in g.cells.iter().enumerate() {
        for row in owner.iter_mut().skip(r).take(rs) {
            for slot in row.iter_mut().skip(c).take(cs) {
                *slot = Some(k);
            }
        }
    }
    let src = |cx: &mut Cx, cell: BoxId| -> Rc<ComputedStyle> {
        if cx.boxes[cell].border_src.is_none() {
            cx.boxes[cell].border_src = Some(cx.boxes[cell].style.clone());
        }
        cx.boxes[cell].border_src.clone().unwrap()
    };
    let srcs: Vec<Rc<ComputedStyle>> = g.cells.iter().map(|&(cell, ..)| src(cx, cell)).collect();
    let row_s: Vec<Rc<ComputedStyle>> = rows.iter().map(|&r| cx.boxes[r].style.clone()).collect();
    let group: Vec<Option<Rc<ComputedStyle>>> = rows.iter().map(|&r| cx.boxes[r].group.clone()).collect();
    let same_group = |a: usize, b: usize| match (&group[a], &group[b]) {
        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
        _ => false,
    };
    // The physical sides at the start and the end of the rows (columns run right to left in a right-to-left table).
    let (st, en) = if ts.rtl { (1, 3) } else { (3, 1) };
    for (k, &(cell, r0, c0, cs, rs)) in g.cells.iter().enumerate() {
        let (r1, c1) = (r0 + rs, c0 + cs);
        let own = &srcs[k];
        let mut sides: [Vec<Cand>; 4] = [vec![cand(own, 0, 6)], vec![cand(own, en, 6)], vec![cand(own, 2, 6)], vec![cand(own, st, 6)]];
        // Top: the cells above, the rows on both sides of the line, a row group starting here, the table.
        for c in c0..c1 {
            // Among equal borders the cell above wins (it comes first).
            if r0 > 0 && let Some(o) = owner[r0 - 1][c] && o != k {
                sides[0].insert(0, cand(&srcs[o], 2, 6));
            }
            if r1 < g.rows && let Some(o) = owner[r1][c] && o != k {
                sides[2].push(cand(&srcs[o], 0, 6));
            }
        }
        sides[0].push(cand(&row_s[r0], 0, 5));
        if r0 > 0 {
            sides[0].push(cand(&row_s[r0 - 1], 2, 5));
        }
        sides[2].push(cand(&row_s[r1 - 1], 2, 5));
        if r1 < g.rows {
            sides[2].push(cand(&row_s[r1], 0, 5));
        }
        if let Some(gs) = &group[r0] && (r0 == 0 || !same_group(r0 - 1, r0)) {
            sides[0].push(cand(gs, 0, 4));
        }
        if r0 > 0 && let Some(gs) = &group[r0 - 1] && !same_group(r0 - 1, r0) {
            sides[0].push(cand(gs, 2, 4));
        }
        if let Some(gs) = &group[r1 - 1] && (r1 == g.rows || !same_group(r1 - 1, r1)) {
            sides[2].push(cand(gs, 2, 4));
        }
        if r1 < g.rows && let Some(gs) = &group[r1] && !same_group(r1 - 1, r1) {
            sides[2].push(cand(gs, 0, 4));
        }
        // Columns and column groups: their top / bottom at the table's edges, their sides where they meet.
        let cst = cx.boxes[t].col_styles.clone();
        let colgroup = |c: usize| cst.get(c).and_then(|x| x.1.clone());
        let same_cg = |a: usize, b: usize| match (colgroup(a), colgroup(b)) {
            (Some(x), Some(y)) => Rc::ptr_eq(&x, &y),
            _ => false,
        };
        for c in c0..c1 {
            if let Some((col, cg)) = cst.get(c) {
                for (s, rank) in [(col, 3u8), (cg, 2u8)] {
                    if let Some(s) = s {
                        if r0 == 0 {
                            sides[0].push(cand(s, 0, rank));
                        }
                        if r1 == g.rows {
                            sides[2].push(cand(s, 2, rank));
                        }
                    }
                }
            }
        }
        if let Some((col, cg)) = cst.get(c0) {
            if let Some(s) = col {
                sides[st].push(cand(s, st, 3));
            }
            if let Some(s) = cg && (c0 == 0 || !same_cg(c0 - 1, c0)) {
                sides[st].push(cand(s, st, 2));
            }
        }
        if c0 > 0 && let Some((col, cg)) = cst.get(c0 - 1) {
            if let Some(s) = col {
                sides[st].push(cand(s, en, 3));
            }
            if let Some(s) = cg && !same_cg(c0 - 1, c0) {
                sides[st].push(cand(s, en, 2));
            }
        }
        if let Some((col, cg)) = cst.get(c1 - 1) {
            if let Some(s) = col {
                sides[en].push(cand(s, en, 3));
            }
            if let Some(s) = cg && (c1 == g.cols || !same_cg(c1 - 1, c1)) {
                sides[en].push(cand(s, en, 2));
            }
        }
        if c1 < g.cols && let Some((col, cg)) = cst.get(c1) {
            if let Some(s) = col {
                sides[en].push(cand(s, st, 3));
            }
            if let Some(s) = cg && !same_cg(c1 - 1, c1) {
                sides[en].push(cand(s, st, 2));
            }
        }
        if r0 == 0 {
            sides[0].push(cand(&ts, 0, 1));
        }
        if r1 == g.rows {
            sides[2].push(cand(&ts, 2, 1));
        }
        // Left / right: the cells beside, and at the table's edges the rows, row groups and table.
        for r in r0..r1 {
            // Among equal borders the cell at the start of the row wins.
            if c0 > 0 && let Some(o) = owner[r][c0 - 1] && o != k {
                sides[st].insert(0, cand(&srcs[o], en, 6));
            }
            if c1 < g.cols && let Some(o) = owner[r][c1] && o != k {
                sides[en].push(cand(&srcs[o], st, 6));
            }
            if c0 == 0 {
                sides[st].push(cand(&row_s[r], st, 5));
                if let Some(gs) = &group[r] {
                    sides[st].push(cand(gs, st, 4));
                }
            }
            if c1 == g.cols {
                sides[en].push(cand(&row_s[r], en, 5));
                if let Some(gs) = &group[r] {
                    sides[en].push(cand(gs, en, 4));
                }
            }
        }
        if c0 == 0 {
            sides[st].push(cand(&ts, st, 1));
        }
        if c1 == g.cols {
            sides[en].push(cand(&ts, en, 1));
        }
        let none = || CBorder { width: 0.0, style: BorderStyle::None, color: crate::css::color::Color::Current, src: own.clone() };
        let res: [CBorder; 4] = sides.map(|c| match winner(c) {
            Some((st, w, col, s, _)) if st != BorderStyle::Hidden => CBorder { width: w, style: st, color: col, src: s },
            _ => none(),
        });
        // The cell's own borders become half of the collapsed ones (for its layout; drawing uses `collapsed`).
        let mut ns = (**own).clone();
        for i in 0..4 {
            ns.border_width[i] = res[i].width / 2.0;
            ns.border_style[i] = if res[i].width > 0.0 { BorderStyle::Solid } else { BorderStyle::None };
        }
        let mut edge = [r0 == 0, false, r1 == g.rows, false];
        edge[st] = c0 == 0;
        edge[en] = c1 == g.cols;
        for (i, on_edge) in edge.into_iter().enumerate() {
            if on_edge {
                outer[i] = outer[i].max(res[i].width);
            }
        }
        cx.boxes[cell].style = Rc::new(ns);
        cx.boxes[cell].collapsed = Some(Rc::new(res));
    }
    // The table's border (half of which it keeps, see `edges`): the widest collapsed border on each outer edge.
    if cx.boxes[t].border_src.is_none() {
        cx.boxes[t].border_src = Some(ts.clone());
    }
    let mut ns = (*ts).clone();
    for i in 0..4 {
        ns.border_width[i] = outer[i];
        ns.border_style[i] = if outer[i] > 0.0 { BorderStyle::Solid } else { BorderStyle::None };
    }
    cx.boxes[t].style = Rc::new(ns);
}

/// (min, max) content width of the table box.
pub fn intrinsic(cx: &mut Cx, t: BoxId) -> (f32, f32) {
    let g = grid(cx, t);
    collapse_borders(cx, t, &g);
    let (mn, mx) = columns(cx, t, &g);
    let (hs, _) = spacing(cx, t);
    let sp = if g.cols > 0 { hs * (g.cols as f32 + 1.0) } else { 0.0 };
    let mut a = mn.iter().sum::<f32>() + sp;
    let mut z = mx.iter().sum::<f32>() + sp;
    for &c in &cx.boxes[t].captions.clone() {
        let (cm, _) = super::intrinsic::margin_box_widths(cx, c);
        a = a.max(cm);
        z = z.max(cm);
    }
    (a, z)
}

/// The table's used content width, given the width available to its margin box.
pub fn table_width(cx: &mut Cx, t: BoxId, avail: f32, cb_w: f32) -> f32 {
    // (First: with collapsed borders this settles the table's own.)
    let (mn, mx) = intrinsic(cx, t);
    let s = cx.boxes[t].style.clone();
    let (p, b) = edges(&s, cb_w);
    let ph = p.h() + b.h();
    match s.width {
        Some(w) if is_fixed(&s) => {
            // Fixed layout: the specified width, or the columns' when they need more.
            let w = lp(w, cb_w);
            let w = clamp_w(&s, if s.border_box_sizing { w - ph } else { w }, cb_w, ph);
            let g = grid(cx, t);
            let (hs, _) = spacing(cx, t);
            let need: f32 = fixed_specified(cx, t, &g, w, hs).iter().flatten().sum::<f32>() + if g.cols > 0 { hs * (g.cols as f32 + 1.0) } else { 0.0 };
            w.max(need)
        }
        Some(w) => {
            let w = lp(w, cb_w);
            let w = if s.border_box_sizing { w - ph } else { w };
            clamp_w(&s, w, cb_w, ph).max(mn)
        }
        None => clamp_w(&s, (avail - ph).min(mx), cb_w, ph).max(mn),
    }
}

/// Lays out the table's rows and captions in a content box of width `w`; returns the content height.
pub fn layout_table(cx: &mut Cx, t: BoxId, w: f32, positioned: Option<BoxId>, cb_h: Option<f32>, own_min: bool) -> f32 {
    cx.boxes[t].root = true;
    let g = grid(cx, t);
    collapse_borders(cx, t, &g);
    let (mn, mx) = columns(cx, t, &g);
    let (hs, vs) = spacing(cx, t);
    let sp = if g.cols > 0 { hs * (g.cols as f32 + 1.0) } else { 0.0 };
    let avail = (w - sp).max(0.0);
    let (smn, smx): (f32, f32) = (mn.iter().sum(), mx.iter().sum());
    let widths: Vec<f32> = if is_fixed(&cx.boxes[t].style.clone()) {
        fixed_columns(cx, t, &g, w, hs)
    } else if smx <= avail {
        if smx > 0.0 { mx.iter().map(|m| m + (avail - smx) * m / smx).collect() } else { vec![avail / g.cols.max(1) as f32; g.cols] }
    } else if smn >= avail {
        mn.clone()
    } else {
        let f = (avail - smn) / (smx - smn);
        mn.iter().zip(&mx).map(|(a, z)| a + (z - a) * f).collect()
    };
    let rtl = cx.boxes[t].style.rtl;
    let mut col_x = Vec::with_capacity(g.cols + 1);
    let mut x = hs;
    for cw in &widths {
        col_x.push(x);
        x += cw + hs;
    }
    col_x.push(x);

    let mut y = 0.0;
    // Captions on top. They sit outside the table's border and padding, which are drawn around the rows only
    // (CSS 2.1 §17.4: the captions are beside the table box, in its wrapper).
    let (tp, tb) = edges(&cx.boxes[t].style.clone(), w);
    let captions = cx.boxes[t].captions.clone();
    for &c in &captions {
        if !cx.boxes[c].style.caption_bottom {
            y = caption(cx, c, w, y, positioned, -(tp.left + tb.left), -(tp.top + tb.top), tp.h() + tb.h());
        }
    }
    let top_h = y;
    y += vs;
    let rows = cx.boxes[t].children.clone();
    // Cells laid out at their widths; heights first.
    let mut cell_h: Vec<f32> = Vec::with_capacity(g.cells.len());
    for &(cell, _, c, cs, _) in &g.cells {
        let cw = col_x[c + cs] - col_x[c] - hs;
        let s = cx.boxes[cell].style.clone();
        let (p, b) = edges(&s, w);
        cx.boxes[cell].col = c as u32;
        let mut f = Frame { padding: p, border: b, ..Frame::default() };
        f.content.w = (cw - p.h() - b.h()).max(0.0);
        // Right to left: the first column at the right.
        let left = if rtl { col_x[g.cols] - col_x[c + cs] + hs } else { col_x[c] };
        f.content.x = left + b.left + p.left;
        cx.boxes[cell].frame = f;
        let h = layout_root_content(cx, cell, f.content.w, None, positioned);
        let h = spec_height(&s, None, p.v() + b.v()).map_or(h, |sh| sh.max(h));
        cell_h.push(h + p.v() + b.v());
    }
    let mut row_h = vec![0.0f32; g.rows];
    for (ri, &r) in rows.iter().enumerate() {
        if let Some(Lp::Px(h)) = cx.boxes[r].style.height {
            row_h[ri] = h;
        }
    }
    // Baseline-aligned cells (CSS 2.1 §17.5.3): a cell's baseline is its first line's, else its content box bottom;
    // the row's baseline is the lowest of them, and the row grows to hold what hangs below it.
    let is_base = |cx: &Cx, cell: BoxId| !matches!(cx.boxes[cell].style.vertical_align, VerticalAlign::Top | VerticalAlign::Bottom | VerticalAlign::Middle);
    // (A cell without a line does not take part: CSS Tables 3 §5.2.1.)
    let cell_base: Vec<Option<f32>> = g
        .cells
        .iter()
        .enumerate()
        .map(|(k, &(cell, ..))| {
            let f = cx.boxes[cell].frame;
            let content_h = cell_h[k] - f.padding.v() - f.border.v();
            cx.boxes[cell].first_baseline.map(|b| f.border.top + f.padding.top + b.min(content_h))
        })
        .collect();
    let mut row_base = vec![None::<f32>; g.rows];
    let mut row_below = vec![0.0f32; g.rows];
    for (k, &(cell, ri, _, _, rs)) in g.cells.iter().enumerate() {
        if rs == 1
            && is_base(cx, cell)
            && let Some(cb) = cell_base[k]
        {
            row_base[ri] = Some(row_base[ri].map_or(cb, |b: f32| b.max(cb)));
            row_below[ri] = row_below[ri].max(cell_h[k] - cb);
        }
    }
    for (k, &(_, ri, _, _, rs)) in g.cells.iter().enumerate() {
        if rs == 1 {
            row_h[ri] = row_h[ri].max(cell_h[k]);
        }
    }
    for ri in 0..g.rows {
        if let Some(b) = row_base[ri] {
            row_h[ri] = row_h[ri].max(b + row_below[ri]);
        }
    }
    for (k, &(_, ri, _, _, rs)) in g.cells.iter().enumerate() {
        if rs > 1 {
            let have: f32 = row_h[ri..ri + rs].iter().sum::<f32>() + vs * (rs as f32 - 1.0);
            if cell_h[k] > have {
                row_h[ri + rs - 1] += cell_h[k] - have;
            }
        }
    }
    // A table height above what the rows need: the rows grow, in proportion to their heights (all alike when
    // they have none). The height is the table's border box (CSS 2.1 §17.5.3; as browsers do).
    let ts = cx.boxes[t].style.clone();
    // (min-height counts too, without a height, except for a flex item: its container applies it.)
    let given = ts.height.and_then(|v| v.resolve_opt(cb_h));
    let h = if own_min || given.is_some() { clamp_h(&ts, given.unwrap_or(0.0), cb_h, 0.0) } else { 0.0 };
    if g.rows > 0 && h > 0.0 {
        let (tp, tb) = edges(&ts, w);
        // (the captions are outside that height)
        let want = h - tp.v() - tb.v() - (y - top_h) - vs;
        let have: f32 = row_h.iter().sum::<f32>() + vs * (g.rows as f32 - 1.0) + vs;
        let extra = want - have + vs;
        if extra > 0.0 {
            let sum: f32 = row_h.iter().sum();
            for rh in row_h.iter_mut() {
                *rh += if sum > 0.0 { extra * *rh / sum } else { extra / g.rows as f32 };
            }
        }
    }
    let mut row_y = Vec::with_capacity(g.rows + 1);
    for (ri, &r) in rows.iter().enumerate() {
        row_y.push(y);
        let f = &mut cx.boxes[r].frame;
        *f = Frame::default();
        f.content = super::Rect { x: hs, y, w: (w - 2.0 * hs).max(0.0), h: row_h[ri] };
        y += row_h[ri] + vs;
    }
    row_y.push(y);
    // Cells: full row height, content placed by vertical-align.
    // (Where each cell's stretched content box ends below its row's top: the baseline of a cell without lines.)
    let mut content_end = vec![0.0f32; g.cells.len()];
    for (k, &(cell, ri, _, _, rs)) in g.cells.iter().enumerate() {
        let full = row_y[ri + rs] - row_y[ri] - vs;
        content_end[k] = full - cx.boxes[cell].frame.padding.bottom - cx.boxes[cell].frame.border.bottom;
        let s = cx.boxes[cell].style.clone();
        let f = cx.boxes[cell].frame;
        let content_h = cell_h[k] - f.padding.v() - f.border.v();
        let free = (full - cell_h[k]).max(0.0);
        let off = match s.vertical_align {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Bottom => free,
            VerticalAlign::Middle => free / 2.0,
            _ => match row_base[ri] {
                Some(b) if rs == 1 && cell_base[k].is_some() => (b - cell_base[k].unwrap_or(b)).clamp(0.0, free),
                _ => 0.0,
            },
        };
        let fr = &mut cx.boxes[cell].frame;
        fr.padding.top += off;
        fr.padding.bottom += free - off;
        fr.content.y = row_y[ri] + fr.border.top + fr.padding.top;
        fr.content.h = content_h;
    }
    // The table's baseline: its first row's (CSS 2.1 §17.5.3; the first cell's baseline when no cell is
    // baseline-aligned), else its bottom.
    let first_row = (0..g.rows).find(|&ri| g.cells.iter().any(|c| c.1 == ri));
    let tbase = first_row.map(|ri| {
        let b = row_base[ri].or_else(|| g.cells.iter().position(|c| c.1 == ri).map(|k| {
            let cell = g.cells[k].0;
            let f = cx.boxes[cell].frame;
            cx.boxes[cell].first_baseline.map_or(content_end[k], |b| f.content.y - row_y[ri] + b.min(f.content.h))
        }));
        row_y[ri] + b.unwrap_or(0.0)
    });
    // Captions at the bottom.
    let grid_end = y;
    for &c in &captions {
        if cx.boxes[c].style.caption_bottom {
            y = caption(cx, c, w, y, positioned, -(tp.left + tb.left), tp.bottom + tb.bottom, tp.h() + tb.h());
        }
    }
    cx.boxes[t].captions_h = (top_h, y - grid_end);
    let _ = cb_h;
    cx.boxes[t].first_baseline = tbase;
    cx.boxes[t].last_baseline = tbase;
    y
}

/// A caption from `y` down, shifted by (dx, dy) to sit outside the table's border, as wide as its border box
/// (`w` + `extra_w`); returns where the next one starts.
#[allow(clippy::too_many_arguments)]
fn caption(cx: &mut Cx, c: BoxId, w: f32, y: f32, positioned: Option<BoxId>, dx: f32, dy: f32, extra_w: f32) -> f32 {
    let s = cx.boxes[c].style.clone();
    let w = w + extra_w;
    let (p, b) = edges(&s, w);
    let mut f = Frame { padding: p, border: b, ..Frame::default() };
    f.margin.top = s.margin[0].map_or(0.0, |m| lp(m, w));
    f.margin.bottom = s.margin[2].map_or(0.0, |m| lp(m, w));
    // Its own width (narrower than the table: placed at the start) and height, when it has them.
    let own_w = s.width.map(|v| lp(v, w)).map(|v| if s.border_box_sizing { v - p.h() - b.h() } else { v });
    f.content.w = clamp_w(&s, own_w.unwrap_or(w - p.h() - b.h()), w, p.h() + b.h()).max(0.0);
    f.content.x = dx + b.left + p.left;
    f.content.y = y + dy + f.margin.top + b.top + p.top;
    cx.boxes[c].frame = f;
    let own_h = spec_height(&s, None, p.v() + b.v()).map(|h| clamp_h(&s, h, None, p.v() + b.v()));
    let h = layout_root_content(cx, c, f.content.w, own_h, positioned);
    cx.boxes[c].frame.content.h = clamp_h(&s, own_h.unwrap_or(h), None, p.v() + b.v());
    cx.boxes[c].frame.margin_box().bottom() - dy
}
