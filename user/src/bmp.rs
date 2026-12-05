//! BMP pictures (P6-TUF-15, the image viewer): the Windows bitmap with a BITMAPINFOHEADER or a later header (V4, V5),
//! uncompressed 1, 4, 8 (palette), 16 (5-5-5 or bit fields), 24 and 32 bits per pixel, bottom-up or top-down rows.
//! RLE-compressed files are refused with a clear message. Pictures larger than `png::MAX_PIXELS` are scaled down by a
//! whole factor. Written from Microsoft's public documentation of the format (BITMAPFILEHEADER, BITMAPINFOHEADER,
//! BI_BITFIELDS); no code from other decoders. Included with `#[path]` together with `png.rs`.

use crate::png::{MAX_PIXELS, Picture};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub fn is_bmp(data: &[u8]) -> bool {
    data.len() > 26 && data.starts_with(b"BM")
}

fn u16_at(d: &[u8], at: usize) -> Result<u32, String> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32).ok_or_else(|| String::from("BMP taiat"))
}

fn u32_at(d: &[u8], at: usize) -> Result<u32, String> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| String::from("BMP taiat"))
}

/// A channel taken out with a bit mask, scaled to 0..=255.
fn channel(v: u32, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    ((v & mask) >> shift) * 255 / max
}

pub fn decode(data: &[u8]) -> Result<Picture, String> {
    if !is_bmp(data) {
        return Err(String::from("nu e BMP"));
    }
    let offset = u32_at(data, 10)? as usize;
    let header = u32_at(data, 14)? as usize;
    if header < 40 {
        return Err(String::from("BMP vechi (OS/2): nu e suportat"));
    }
    let width = u32_at(data, 18)? as i32;
    let raw_height = u32_at(data, 22)? as i32;
    let bpp = u16_at(data, 28)?;
    let compression = u32_at(data, 30)?;
    let colours_used = u32_at(data, 46)? as usize;
    if width <= 0 || raw_height == 0 || width > 32768 || raw_height.unsigned_abs() > 32768 {
        return Err(String::from("BMP cu marime gresita"));
    }
    let (width, height, top_down) = (width as usize, raw_height.unsigned_abs() as usize, raw_height < 0);
    let masks = match (compression, bpp) {
        (0, 16) => (0x7C00, 0x03E0, 0x001F),
        (0, 24 | 32) => (0x00FF_0000, 0x0000_FF00, 0x0000_00FF),
        (0, 1 | 4 | 8) => (0, 0, 0),
        (3 | 6, 16 | 32) => {
            // The masks follow a 40-byte header, or are inside a V4 / V5 one.
            (u32_at(data, 54)?, u32_at(data, 58)?, u32_at(data, 62)?)
        }
        (1 | 2, _) => return Err(String::from("BMP comprimat RLE: nu e suportat")),
        _ => return Err(format!("BMP cu {} biti / compresia {}: nu e suportat", bpp, compression)),
    };
    // The palette (blue, green, red, unused) after the header.
    let mut palette = Vec::new();
    if bpp <= 8 {
        let n = if colours_used == 0 { 1usize << bpp } else { colours_used.min(256) };
        let start = 14 + header;
        for i in 0..n {
            let p = data.get(start + i * 4..start + i * 4 + 3).ok_or_else(|| String::from("BMP taiat (paleta)"))?;
            palette.push((p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32);
        }
    }
    let row_bytes = (width * bpp as usize).div_ceil(32) * 4;
    if data.len() < offset + row_bytes * height {
        return Err(String::from("BMP taiat (pixeli)"));
    }
    let mut step = 1;
    while (width / step).max(1) * (height / step).max(1) > MAX_PIXELS {
        step += 1;
    }
    let (w, h) = ((width / step).max(1), (height / step).max(1));
    let mut pixels = vec![0u32; w * h];
    for y in 0..h {
        let src_y = y * step;
        let file_row = if top_down { src_y } else { height - 1 - src_y };
        let row = &data[offset + file_row * row_bytes..offset + (file_row + 1) * row_bytes];
        for x in 0..w {
            let sx = x * step;
            pixels[y * w + x] = match bpp {
                1 | 4 | 8 => {
                    let bit = sx * bpp as usize;
                    let byte = row[bit / 8] as u32;
                    let index = (byte >> (8 - bpp as usize - bit % 8)) & ((1 << bpp) - 1);
                    palette.get(index as usize).copied().unwrap_or(0)
                }
                16 => {
                    let v = u16::from_le_bytes([row[sx * 2], row[sx * 2 + 1]]) as u32;
                    channel(v, masks.0) << 16 | channel(v, masks.1) << 8 | channel(v, masks.2)
                }
                24 => (row[sx * 3 + 2] as u32) << 16 | (row[sx * 3 + 1] as u32) << 8 | row[sx * 3] as u32,
                _ => {
                    let v = u32::from_le_bytes([row[sx * 4], row[sx * 4 + 1], row[sx * 4 + 2], row[sx * 4 + 3]]);
                    channel(v, masks.0) << 16 | channel(v, masks.1) << 8 | channel(v, masks.2)
                }
            };
        }
    }
    let kind = if step > 1 { format!("BMP {} biti, micsorat 1/{}", bpp, step) } else { format!("BMP {} biti", bpp) };
    Ok(Picture { width: w, height: h, pixels, kind })
}
