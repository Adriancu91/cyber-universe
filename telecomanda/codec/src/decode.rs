//! The other side: `CEC3` frames to a picture. The page does the same steps in JavaScript.

use crate::tile::{self, Reader};
use crate::{Error, KEY, MAGIC, MAX_MOVES, MAX_SIDE, MORE, Move, PART, TILE, apply_moves, screen_hash};
use alloc::vec::Vec;

/// What a frame said about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub number: u32,
    /// The number of the last mouse or key message that was done before the picture was taken (0 = none).
    pub input: u32,
    pub key: bool,
    pub more: bool,
    pub moves: usize,
    pub tiles: usize,
}

/// A copy of the OS's screen.
#[derive(Default)]
pub struct Screen {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
    number: u32,
    ready: bool,
}

impl Screen {
    pub fn new() -> Screen {
        Screen::default()
    }

    pub fn hash(&self) -> u64 {
        screen_hash(&self.pixels, self.width, self.height)
    }

    /// Paints one frame. After an error the copy is no longer good: only a whole frame ([`KEY`]) is taken next.
    pub fn apply(&mut self, frame: &[u8]) -> Result<Info, Error> {
        let done = self.paint(frame);
        self.ready = done.is_ok();
        done
    }

    fn paint(&mut self, frame: &[u8]) -> Result<Info, Error> {
        let mut r = Reader { data: frame };
        if r.take(4)? != MAGIC {
            return Err(Error::Magic);
        }
        let (number, input) = (r.u32()?, r.u32()?);
        let (w, h) = (r.u16()? as usize, r.u16()? as usize);
        let (flags, moves, tiles) = (r.u8()?, r.u8()? as usize, r.u16()? as usize);
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || flags & !(KEY | MORE) != 0 || moves > MAX_MOVES {
            return Err(Error::Bounds);
        }
        let key = flags & KEY != 0;
        if key {
            if moves > 0 {
                return Err(Error::Bounds);
            }
            (self.width, self.height) = (w, h);
            self.pixels.clear();
            self.pixels.resize(w * h, 0);
        } else if !self.ready || (w, h) != (self.width, self.height) || number != self.number.wrapping_add(1) {
            return Err(Error::Order);
        }
        self.number = number;

        let mut list = Vec::with_capacity(moves);
        for _ in 0..moves {
            let (sx, sy, dx, dy) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
            let m = Move { sx, sy, dx, dy, w: r.u16()?, h: r.u16()? };
            if !m.inside(w, h) {
                return Err(Error::Bounds);
            }
            list.push(m);
        }
        apply_moves(&mut self.pixels, w, &list);

        let (cols, rows) = (w.div_ceil(TILE), h.div_ceil(TILE));
        let mut px = Vec::with_capacity(TILE * TILE);
        for _ in 0..tiles {
            let at = r.u16()? as usize;
            if at >= cols * rows {
                return Err(Error::Bounds);
            }
            let (tx, ty) = (at % cols * TILE, at / cols * TILE);
            let (tw, th) = (TILE.min(w - tx), TILE.min(h - ty));
            let kind = r.u8()?;
            let (x, y, pw, ph) = if kind & PART != 0 {
                let b = r.take(4)?;
                (b[0] as usize, b[1] as usize, b[2] as usize + 1, b[3] as usize + 1)
            } else {
                (0, 0, tw, th)
            };
            if x + pw > tw || y + ph > th {
                return Err(Error::Bounds);
            }
            tile::decode(kind & !PART, pw, ph, &mut r, &mut px)?;
            for (i, row) in px.chunks(pw).enumerate() {
                let to = (ty + y + i) * w + tx + x;
                self.pixels[to..to + pw].copy_from_slice(row);
            }
        }
        if !r.data.is_empty() {
            return Err(Error::Length);
        }
        Ok(Info { number, input, key, more: flags & MORE != 0, moves, tiles })
    }
}
