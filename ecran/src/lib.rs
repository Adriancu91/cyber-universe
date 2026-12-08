//! C-189 / P6-399 step 1: the remote screen's tiles. The screen (32-bit pixels, row-major, `stride` pixels per row) is
//! cut into `TILE`×`TILE` tiles (the last row / column of tiles may be smaller); [`Tracker`] remembers a hash of every
//! tile it sent and, on the next frame, returns only the tiles that changed (all of them on the first frame or after
//! [`Tracker::reset`]). [`Frame`] is our own wire message (not RFB): magic, frame number, screen size, then every tile as
//! position + size + raw pixels. [`Screen`] rebuilds the screen on the other side. `no_std` + `alloc`, no dependencies,
//! no unsafe. Compression (PNG per tile) is the next step's, in the OS.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// Tile side in pixels.
pub const TILE: u32 = 64;
/// First bytes of every frame message (raw pixels).
pub const MAGIC: [u8; 4] = *b"CEC1";
/// First bytes of a compressed frame message ([`Frame::encode_packed`]): every tile raw or as runs of one color.
pub const MAGIC_PACKED: [u8; 4] = *b"CEC2";
/// Largest screen side accepted by [`Frame::decode`] (protects the other side's memory).
pub const MAX_SIDE: u32 = 8192;

/// One changed tile: its place on the screen and its pixels, row-major, `w * h` of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u32>,
}

/// A frame: its number, the screen size and the tiles that changed since the frame before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub number: u32,
    pub width: u32,
    pub height: u32,
    pub tiles: Vec<Tile>,
}

/// Why a message was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not our magic.
    Magic,
    /// The message ends too early or has bytes left over.
    Length,
    /// A size of zero or above [`MAX_SIDE`], or a tile outside the screen / larger than [`TILE`].
    Bounds,
}

/// FNV-1a over the tile's pixels, with the tile's size mixed in (64-bit; a change in one pixel always changes the hash
/// in practice; [`Tracker`] also compares sizes).
fn tile_hash(px: &[u32], stride: usize, x: u32, y: u32, w: u32, h: u32) -> u64 {
    let mut hsh: u64 = 0xcbf2_9ce4_8422_2325 ^ (u64::from(w) << 32 | u64::from(h));
    for row in y..y + h {
        let at = row as usize * stride + x as usize;
        for p in &px[at..at + w as usize] {
            for b in p.to_le_bytes() {
                hsh ^= u64::from(b);
                hsh = hsh.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    hsh
}

/// Remembers what the other side already has.
pub struct Tracker {
    width: u32,
    height: u32,
    hashes: Vec<Option<u64>>,
    next: u32,
}

impl Tracker {
    /// A tracker for a `width`×`height` screen; the first frame sends every tile.
    pub fn new(width: u32, height: u32) -> Tracker {
        let n = (width.div_ceil(TILE) * height.div_ceil(TILE)) as usize;
        Tracker { width, height, hashes: alloc::vec![None; n], next: 1 }
    }

    /// Forget what was sent (a new viewer connected): the next frame sends every tile.
    pub fn reset(&mut self) {
        self.hashes.iter_mut().for_each(|h| *h = None);
    }

    /// The tiles of `px` (`stride` pixels per row, at least `width`) that changed since the last frame, as a [`Frame`].
    /// `None` when `px` is too small for the screen. A frame with no tiles means nothing changed.
    pub fn frame(&mut self, px: &[u32], stride: usize) -> Option<Frame> {
        if stride < self.width as usize || px.len() < stride * self.height as usize {
            return None;
        }
        let cols = self.width.div_ceil(TILE);
        let mut tiles = Vec::new();
        for ty in 0..self.height.div_ceil(TILE) {
            for tx in 0..cols {
                let (x, y) = (tx * TILE, ty * TILE);
                let (w, h) = (TILE.min(self.width - x), TILE.min(self.height - y));
                let hsh = tile_hash(px, stride, x, y, w, h);
                let slot = &mut self.hashes[(ty * cols + tx) as usize];
                if *slot == Some(hsh) {
                    continue;
                }
                *slot = Some(hsh);
                let mut pixels = Vec::with_capacity((w * h) as usize);
                for row in y..y + h {
                    let at = row as usize * stride + x as usize;
                    pixels.extend_from_slice(&px[at..at + w as usize]);
                }
                tiles.push(Tile { x, y, w, h, pixels });
            }
        }
        let number = self.next;
        self.next = self.next.wrapping_add(1);
        Some(Frame { number, width: self.width, height: self.height, tiles })
    }
}

fn put(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn get(b: &[u8], at: &mut usize) -> Result<u32, Error> {
    let s = b.get(*at..*at + 4).ok_or(Error::Length)?;
    *at += 4;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

impl Frame {
    /// The wire form: `MAGIC`, number, width, height, tile count, then per tile x, y, w, h and `w*h` pixels (all
    /// little-endian u32).
    pub fn encode(&self) -> Vec<u8> {
        let px: usize = self.tiles.iter().map(|t| t.pixels.len()).sum();
        let mut out = Vec::with_capacity(20 + self.tiles.len() * 16 + px * 4);
        out.extend_from_slice(&MAGIC);
        for v in [self.number, self.width, self.height, self.tiles.len() as u32] {
            put(&mut out, v);
        }
        for t in &self.tiles {
            for v in [t.x, t.y, t.w, t.h] {
                put(&mut out, v);
            }
            for p in &t.pixels {
                put(&mut out, *p);
            }
        }
        out
    }

    /// The compressed wire form (P6-399 step 2): `MAGIC_PACKED`, number, width, height, tile count, then per tile x, y, w,
    /// h, a kind byte and its body. Kind 0 = `w*h` raw pixels; kind 1 = a run count (u32) and that many runs of
    /// (length u16, 1..=65535, pixel u32) covering exactly `w*h` pixels. Each tile takes the smaller of the two, so a
    /// screen of flat colors (windows, menus, text on a background) shrinks a lot and noise never grows by more than one
    /// byte per tile.
    pub fn encode_packed(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC_PACKED);
        for v in [self.number, self.width, self.height, self.tiles.len() as u32] {
            put(&mut out, v);
        }
        let mut runs: Vec<(u16, u32)> = Vec::new();
        for t in &self.tiles {
            for v in [t.x, t.y, t.w, t.h] {
                put(&mut out, v);
            }
            runs.clear();
            for &p in &t.pixels {
                match runs.last_mut() {
                    Some((n, q)) if *q == p && *n < u16::MAX => *n += 1,
                    _ => runs.push((1, p)),
                }
            }
            if 4 + runs.len() * 6 < t.pixels.len() * 4 {
                out.push(1);
                put(&mut out, runs.len() as u32);
                for &(n, p) in &runs {
                    out.extend_from_slice(&n.to_le_bytes());
                    put(&mut out, p);
                }
            } else {
                out.push(0);
                for p in &t.pixels {
                    put(&mut out, *p);
                }
            }
        }
        out
    }

    /// Reads a message written by [`Frame::encode`] or [`Frame::encode_packed`]; refuses anything malformed (never panics, never allocates more
    /// than the message can hold).
    pub fn decode(b: &[u8]) -> Result<Frame, Error> {
        let packed = match b.get(..4) {
            Some(m) if m == MAGIC => false,
            Some(m) if m == MAGIC_PACKED => true,
            _ => return Err(Error::Magic),
        };
        let mut at = 4;
        let number = get(b, &mut at)?;
        let width = get(b, &mut at)?;
        let height = get(b, &mut at)?;
        let n = get(b, &mut at)? as usize;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(Error::Bounds);
        }
        if n > (b.len() - at) / 16 {
            return Err(Error::Length);
        }
        let mut tiles = Vec::with_capacity(n);
        for _ in 0..n {
            let (x, y, w, h) = (get(b, &mut at)?, get(b, &mut at)?, get(b, &mut at)?, get(b, &mut at)?);
            if w == 0 || h == 0 || w > TILE || h > TILE || x >= width || y >= height || w > width - x || h > height - y {
                return Err(Error::Bounds);
            }
            let count = (w * h) as usize;
            let raw = if packed {
                let kind = *b.get(at).ok_or(Error::Length)?;
                at += 1;
                match kind {
                    0 => true,
                    1 => false,
                    _ => return Err(Error::Length),
                }
            } else {
                true
            };
            let pixels = if raw {
                if count > (b.len() - at) / 4 {
                    return Err(Error::Length);
                }
                (0..count).map(|_| get(b, &mut at)).collect::<Result<Vec<u32>, Error>>()?
            } else {
                let nruns = get(b, &mut at)? as usize;
                if nruns > count || nruns > (b.len() - at) / 6 {
                    return Err(Error::Length);
                }
                let mut px = Vec::with_capacity(count);
                for _ in 0..nruns {
                    let s = b.get(at..at + 2).ok_or(Error::Length)?;
                    let n = u16::from_le_bytes([s[0], s[1]]) as usize;
                    at += 2;
                    let p = get(b, &mut at)?;
                    if n == 0 || n > count - px.len() {
                        return Err(Error::Length);
                    }
                    px.resize(px.len() + n, p);
                }
                if px.len() != count {
                    return Err(Error::Length);
                }
                px
            };
            tiles.push(Tile { x, y, w, h, pixels });
        }
        if at != b.len() {
            return Err(Error::Length);
        }
        Ok(Frame { number, width, height, tiles })
    }
}

/// The other side's copy of the screen.
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl Screen {
    /// FNV-1a over every pixel (little-endian), with the size mixed in: the same value as [`screen_hash`] of the
    /// screen it copies, so both sides can check that the copy is exact.
    pub fn hash(&self) -> u64 {
        screen_hash(&self.pixels, self.width as usize, self.width, self.height)
    }

    pub fn new(width: u32, height: u32) -> Screen {
        Screen { width, height, pixels: alloc::vec![0; (width * height) as usize] }
    }

    /// Paints the frame's tiles; a frame of another size starts a new screen first.
    pub fn apply(&mut self, f: &Frame) {
        if f.width != self.width || f.height != self.height {
            *self = Screen::new(f.width, f.height);
        }
        for t in &f.tiles {
            for r in 0..t.h {
                let at = ((t.y + r) * self.width + t.x) as usize;
                let src = (r * t.w) as usize;
                self.pixels[at..at + t.w as usize].copy_from_slice(&t.pixels[src..src + t.w as usize]);
            }
        }
    }
}

/// FNV-1a over a `width`×`height` screen (`stride` pixels per row), with the size mixed in (see [`Screen::hash`]).
pub fn screen_hash(px: &[u32], stride: usize, width: u32, height: u32) -> u64 {
    tile_hash(px, stride, 0, 0, width, height)
}
