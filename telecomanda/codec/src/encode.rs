//! The OS's side: pictures to `CEC3` frames.

use crate::{Error, HEAD, KEY, MAGIC, MAX_MOVES, MAX_SIDE, MORE, Move, PART, TILE, apply_moves, screen_hash, tile};
use alloc::{vec, vec::Vec};

/// Scrolled text is looked for when at least this many tiles changed.
const SCROLL_TILES: usize = 6;
/// The fewest rows and columns worth a move.
const SCROLL_ROWS: usize = 24;
const SCROLL_COLS: usize = 96;
/// Rows compared together when looking for the shift.
const BLOCK: usize = 12;

/// What one frame held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub moves: usize,
    pub tiles: usize,
    pub bytes: usize,
    /// The budget ended first: call again (with the same or a newer picture) for the rest.
    pub more: bool,
}

/// Remembers the picture the other side has.
pub struct Encoder {
    w: usize,
    h: usize,
    sent: Vec<u32>,
    number: u32,
    key: bool,
    /// The tile to start from (after a frame cut by its budget: where it stopped, so no part of the screen starves).
    from: usize,
    /// The place the user looks at now, for the next frame only.
    look: Option<(usize, usize)>,
    /// The budget ended inside that place: the next frame goes on with the rest of the screen.
    held: bool,
}

/// A rectangle: x, y, one past the right, one past the bottom.
type Area = (usize, usize, usize, usize);

/// The two rectangles share a pixel.
fn meets(a: Area, b: Area) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

impl Move {
    fn from(&self) -> Area {
        let (x, y) = (self.sx as usize, self.sy as usize);
        (x, y, x + self.w as usize, y + self.h as usize)
    }
    fn to(&self) -> Area {
        let (x, y) = (self.dx as usize, self.dy as usize);
        (x, y, x + self.w as usize, y + self.h as usize)
    }
}

impl Encoder {
    /// For a `w` x `h` screen. The first frame is a whole one.
    pub fn new(w: usize, h: usize) -> Result<Encoder, Error> {
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
            return Err(Error::Bounds);
        }
        Ok(Encoder { w, h, sent: vec![0; w * h], number: 0, key: true, from: 0, look: None, held: false })
    }

    /// The next frame is a whole one (a new viewer, or one that lost its copy).
    pub fn reset(&mut self) {
        self.key = true;
    }

    /// In the next frame the tiles around (x, y) go first: where the user has just clicked or writes. It matters only when
    /// the budget cuts the frame. For one frame; and a film under the mouse gets at most every second one, so that it does
    /// not hold back the rest of the screen.
    pub fn look_at(&mut self, x: usize, y: usize) {
        self.look = Some((x / TILE, y / TILE));
    }

    /// The number of the last frame.
    pub fn number(&self) -> u32 {
        self.number
    }

    /// The number of the last frame and the sum of the picture the other side has after it: the answer to `verifica`
    /// (`HSH `), right also when the budget cut that frame.
    pub fn sent(&self) -> (u32, u64) {
        (self.number, screen_hash(&self.sent, self.w, self.h))
    }

    /// Puts the frame that turns the other side's picture into `px` (`stride` pixels a row) in `out` (cleared first).
    /// `hints` = areas the window server knows it moved; `input` = the last mouse or key message done; `budget` = about
    /// how many bytes the frame may have (0 = no limit). `Ok(None)` = nothing changed, nothing to send.
    pub fn frame(&mut self, px: &[u32], stride: usize, hints: &[Move], input: u32, budget: usize, out: &mut Vec<u8>) -> Result<Option<Stats>, Error> {
        out.clear();
        let (w, h) = (self.w, self.h);
        if stride < w || px.len() < stride * (h - 1) + w {
            return Err(Error::Bounds);
        }
        let key = self.key;
        let mut moves: Vec<Move> = Vec::new();
        if key {
            self.sent.fill(0);
            self.from = 0;
        } else {
            moves.extend(hints.iter().filter(|m| m.inside(w, h)).take(MAX_MOVES));
            apply_moves(&mut self.sent, w, &moves);
        }
        let mut changed = self.changed(px, stride);
        if !key && moves.len() < MAX_MOVES {
            // Scrolled text is looked for also next to the moves given (RO80-1), on the tiles they do not touch. The other
            // side applies the whole list at once, reading every source before writing: a scroll whose source is under a
            // given move's place would read there another picture than ours, so it is dropped.
            let hinted = |a: Area| moves.iter().any(|m| meets(a, m.from()) || meets(a, m.to()));
            let left: Vec<(usize, Area)> = changed.iter().copied().filter(|&(_, a)| !hinted(a)).collect();
            if left.len() >= SCROLL_TILES {
                let given = moves.len();
                let more: Vec<Move> = self.scrolled(px, stride, &left).into_iter().filter(|s| !moves.iter().any(|m| meets(s.from(), m.to()))).take(MAX_MOVES - given).collect();
                moves.extend(more);
                if moves.len() > given {
                    apply_moves(&mut self.sent, w, &moves[given..]);
                    changed = self.changed(px, stride);
                }
            }
        }
        if changed.is_empty() && moves.is_empty() && !key {
            return Ok(None);
        }
        out.resize(HEAD, 0);
        for m in &moves {
            for v in [m.sx, m.sy, m.dx, m.dy, m.w, m.h] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }

        let cols = w.div_ceil(TILE);
        let first = changed.partition_point(|&(at, _)| at < self.from);
        changed.rotate_left(first);
        // Around the place looked at: its tile, then the eight others.
        let look = self.look.take().filter(|_| !self.held);
        let far = |at: usize| look.map_or(2, |(x, y)| (at % cols).abs_diff(x).max((at / cols).abs_diff(y)).min(2));
        changed.sort_by_key(|&(at, _)| far(at));
        let mut tiles = 0;
        let mut cut = None;
        let mut part = Vec::with_capacity(TILE * TILE);
        for &(at, (x0, y0, x1, y1)) in &changed {
            if budget > 0 && tiles > 0 && out.len() >= budget {
                cut = Some(at);
                break;
            }
            let (tx, ty) = (at % cols * TILE, at / cols * TILE);
            part.clear();
            for y in y0..y1 {
                let row = &px[y * stride + x0..y * stride + x1];
                part.extend(row.iter().map(|p| p & 0xFF_FFFF));
                self.sent[y * w + x0..y * w + x1].copy_from_slice(&part[part.len() - row.len()..]);
            }
            out.extend_from_slice(&(at as u16).to_le_bytes());
            let whole = (x0, y0) == (tx, ty) && x1 == w.min(tx + TILE) && y1 == h.min(ty + TILE);
            let kind_at = out.len();
            out.push(0);
            if !whole {
                out.extend_from_slice(&[(x0 - tx) as u8, (y0 - ty) as u8, (x1 - x0 - 1) as u8, (y1 - y0 - 1) as u8]);
            }
            out[kind_at] = tile::encode(&part, x1 - x0, out) | if whole { 0 } else { PART };
            tiles += 1;
        }
        self.held = cut.is_some_and(|at| far(at) < 2);
        if !self.held {
            self.from = cut.unwrap_or(0);
        }
        self.key = false;
        self.number = self.number.wrapping_add(1);

        let flags = if key { KEY } else { 0 } | if cut.is_some() { MORE } else { 0 };
        out[..4].copy_from_slice(&MAGIC);
        out[4..8].copy_from_slice(&self.number.to_le_bytes());
        out[8..12].copy_from_slice(&input.to_le_bytes());
        out[12..14].copy_from_slice(&(w as u16).to_le_bytes());
        out[14..16].copy_from_slice(&(h as u16).to_le_bytes());
        out[16] = flags;
        out[17] = moves.len() as u8;
        out[18..20].copy_from_slice(&(tiles as u16).to_le_bytes());
        Ok(Some(Stats { moves: moves.len(), tiles, bytes: out.len(), more: cut.is_some() }))
    }

    /// The tiles that differ from what was sent, in order, each with the smallest rectangle that holds the differences.
    fn changed(&self, px: &[u32], stride: usize) -> Vec<(usize, Area)> {
        let w = self.w;
        let cols = w.div_ceil(TILE);
        let mut found = Vec::new();
        let mut band: Vec<Option<Area>> = vec![None; cols];
        for ty in (0..self.h).step_by(TILE) {
            for y in ty..self.h.min(ty + TILE) {
                let (new, old) = (&px[y * stride..y * stride + w], &self.sent[y * w..y * w + w]);
                if new == old {
                    continue;
                }
                for (tx, (n, o)) in new.chunks(TILE).zip(old.chunks(TILE)).enumerate() {
                    if n == o {
                        continue;
                    }
                    let differs = |(a, b): (&u32, &u32)| (a ^ b) & 0xFF_FFFF != 0;
                    let Some(l) = n.iter().zip(o).position(differs) else { continue };
                    let r = n.iter().zip(o).rposition(differs).unwrap_or(l) + 1;
                    let (l, r) = (tx * TILE + l, tx * TILE + r);
                    band[tx] = Some(match band[tx] {
                        Some((x0, y0, x1, _)) => (x0.min(l), y0, x1.max(r), y + 1),
                        None => (l, y, r, y + 1),
                    });
                }
            }
            for (tx, slot) in band.iter_mut().enumerate() {
                if let Some(a) = slot.take() {
                    found.push((ty / TILE * cols + tx, a));
                }
            }
        }
        found
    }

    /// Text scrolled up or down inside the changed area: the shift most rows agree on, then the runs of rows it explains.
    fn scrolled(&self, px: &[u32], stride: usize, changed: &[(usize, Area)]) -> Vec<Move> {
        let w = self.w;
        let (x0, y0, x1, y1) = changed.iter().fold((usize::MAX, usize::MAX, 0, 0), |a, &(_, b)| {
            (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
        });
        if x1 - x0 < SCROLL_COLS || y1 - y0 < 2 * SCROLL_ROWS {
            return Vec::new();
        }
        let sum = |row: &[u32]| row.iter().fold(0u64, |s, &p| (s ^ u64::from(p & 0xFF_FFFF)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23));
        let flat = |row: &[u32]| row.iter().all(|p| *p == row[0]);
        let new = |y: usize| &px[y * stride + x0..y * stride + x1];
        let old = |y: usize| &self.sent[y * w + x0..y * w + x1];
        // A row alone says little (letters drawn twice as large make every row a double), so a vote is a block of rows.
        let blocks = |row: &dyn Fn(usize) -> u64, flat: &dyn Fn(usize) -> bool| -> Vec<(u64, usize)> {
            let sums: Vec<u64> = (y0..y1).map(row).collect();
            let block = |i: usize| sums[i..i + BLOCK].iter().fold(0u64, |s, &r| (s.rotate_left(9) ^ r).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            (0..sums.len() + 1 - BLOCK).filter(|&i| !flat(y0 + i)).map(|i| (block(i), y0 + i)).collect()
        };
        let mut seen = blocks(&|y| sum(old(y)), &|y| flat(old(y)));
        seen.sort_unstable();
        // A block found in several places says nothing about the shift: only blocks met once vote.
        let span = y1 - y0;
        let mut votes = vec![0u32; 2 * span + 1];
        for (s, y) in blocks(&|y| sum(new(y)), &|y| flat(new(y))) {
            let i = seen.partition_point(|&(k, _)| k < s);
            if seen.get(i).is_some_and(|&(k, _)| k == s) && seen.get(i + 1).is_none_or(|&(k, _)| k != s) {
                votes[seen[i].1 + span - y] += 1;
            }
        }
        votes[span] = 0; // rows that did not move
        let Some((best, _)) = votes.iter().enumerate().max_by_key(|&(_, n)| *n).filter(|&(_, n)| *n >= 8) else { return Vec::new() };
        let mut moves = Vec::new();
        let mut run: Option<usize> = None;
        for y in y0..=y1 {
            let source = (y + best).checked_sub(span).filter(|s| (y0..y1).contains(s));
            let same = y < y1 && source.is_some_and(|s| new(y) == old(s));
            match (same, run) {
                (true, None) => run = Some(y),
                (false, Some(top)) => {
                    if y - top >= SCROLL_ROWS && moves.len() < MAX_MOVES {
                        let from = top + best - span;
                        moves.push(Move { sx: x0 as u16, sy: from as u16, dx: x0 as u16, dy: top as u16, w: (x1 - x0) as u16, h: (y - top) as u16 });
                    }
                    run = None;
                }
                _ => {}
            }
        }
        moves
    }
}
