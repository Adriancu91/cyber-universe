//! The remote control's screen codec, `CEC3` (step T0-c). The form of the bytes: `telecomanda/PROTOCOL.md`, section 3.
//!
//! [`Encoder`] keeps the picture the other side has. For a new picture it first looks for areas that only moved (a hint
//! from the window server, or text scrolled up or down, found here), then sends, tile by tile (64 x 64), only the
//! rectangle that still differs. So a wrong hint costs bytes, never a wrong picture. [`Screen`] is the other side.
//!
//! `no_std` + `alloc`, no dependencies, no `unsafe`. Pixels are `0x00RRGGBB`; the top byte is dropped.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod decode;
mod encode;
mod tile;

pub use decode::{Info, Screen};
pub use encode::{Encoder, Stats};

/// First bytes of every frame.
pub const MAGIC: [u8; 4] = *b"CEC3";
/// Tile side, in pixels.
pub const TILE: usize = 64;
/// The longest screen side.
pub const MAX_SIDE: usize = 8192;
/// Bytes of the frame's head.
pub const HEAD: usize = 20;
/// The most moves in a frame.
pub const MAX_MOVES: usize = 16;

/// Flag: the frame does not lean on the one before (the other side starts from a black screen).
pub const KEY: u8 = 1;
/// Flag: the byte budget ended before the changes did; the rest comes in the next frames.
pub const MORE: u8 = 2;

/// The kinds of tile.
pub const SOLID: u8 = 0;
pub const PALETTE: u8 = 1;
pub const TOKENS: u8 = 2;
pub const RAW: u8 = 3;
/// Added to the kind when the tile record covers only a rectangle of the tile.
pub const PART: u8 = 0x80;

/// An area that moved: the `w` x `h` pixels at (`sx`, `sy`) of the picture before are now at (`dx`, `dy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub sx: u16,
    pub sy: u16,
    pub dx: u16,
    pub dy: u16,
    pub w: u16,
    pub h: u16,
}

impl Move {
    fn inside(&self, w: usize, h: usize) -> bool {
        let (mw, mh) = (self.w as usize, self.h as usize);
        let fits = |x: u16, y: u16| x as usize + mw <= w && y as usize + mh <= h;
        mw > 0 && mh > 0 && fits(self.sx, self.sy) && fits(self.dx, self.dy)
    }
}

/// Why a frame or a picture was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a `CEC3` frame.
    Magic,
    /// The frame ends too early, or has bytes left over.
    Length,
    /// A size, a move or a tile outside its limits.
    Bounds,
    /// A tile's bytes do not make sense.
    Tile,
    /// The frame before this one is missing: a whole one (`cadru-intreg`) must be asked for.
    Order,
}

/// Does the moves on `px` (`w` pixels a row): every source is read from the picture before any of them.
fn apply_moves(px: &mut [u32], w: usize, moves: &[Move]) {
    use alloc::vec::Vec;
    let mut kept: Vec<u32> = Vec::with_capacity(moves.iter().map(|m| m.w as usize * m.h as usize).sum());
    for m in moves {
        for r in 0..m.h as usize {
            let at = (m.sy as usize + r) * w + m.sx as usize;
            kept.extend_from_slice(&px[at..at + m.w as usize]);
        }
    }
    let mut from = 0;
    for m in moves {
        for r in 0..m.h as usize {
            let at = (m.dy as usize + r) * w + m.dx as usize;
            px[at..at + m.w as usize].copy_from_slice(&kept[from..from + m.w as usize]);
            from += m.w as usize;
        }
    }
}

/// FNV-1a (64 bits) over the size and every pixel's 4 bytes, little-endian: the same sum as the one the OS gives today
/// after `verifica` (`HSH `), so both sides can check that the copy is exact.
pub fn screen_hash(px: &[u32], w: usize, h: usize) -> u64 {
    let mut s: u64 = 0xcbf2_9ce4_8422_2325 ^ ((w as u64) << 32 | h as u64);
    for p in px {
        for b in (p & 0xFF_FFFF).to_le_bytes() {
            s = (s ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    s
}
