//! The user's profile (P6-TUF-74, coada #73 of the TUF lab): name, picture, colour and two preferences, kept in the
//! settings file (`nume`, `poza`, `culoare_profil`, `salut`, `profil_panou`) plus the small picture itself
//! (`<dosarul setarilor>/profil.bmp`, 96 x 96, made by `profil` from the picture chosen). Used by `profil` (the window),
//! the desktop (picture and greeting) and, through the kernel's pulse, the live panel (name and colour).
//! Included with `#[path]`; it needs only `alloc` and `cyber_user`. Our own code.

use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::Canvas;
use cyber_user::settings;

/// The side of the profile picture (pixels).
pub const SIDE: usize = 96;
/// The picture file next to each settings file (same order as `settings::PATHS`).
pub const PICTURE_PATHS: [&str; 2] = ["/usb/config/profil.bmp", "/disk/config/profil.bmp"];

/// The colours of the profile (the circle of the initials, the panel's mark): name and 0x00RRGGBB.
pub const COLOURS: [(&str, u32); 6] = [
    ("albastru", 0x00_20_70_C0),
    ("verde", 0x00_2E_8B_57),
    ("portocaliu", 0x00_D0_70_20),
    ("mov", 0x00_7A_4C_C0),
    ("rosu", 0x00_C0_3A_3A),
    ("gri", 0x00_5A_66_72),
];

pub struct Profile {
    pub name: String,
    /// The picture chosen (its path), empty = the initials.
    pub picture: String,
    pub colour: usize,
    /// "Salut, <nume>!" on the desktop.
    pub greet: bool,
    /// The name and colour go to the live panel with the OS's pulse.
    pub panel: bool,
}

impl Profile {
    pub fn from_settings(text: &str) -> Profile {
        let colour = settings::value(text, "culoare_profil").and_then(|c| COLOURS.iter().position(|(n, _)| *n == c)).unwrap_or(0);
        Profile {
            name: String::from(settings::value(text, "nume").unwrap_or("").trim()),
            picture: String::from(settings::value(text, "poza").unwrap_or("").trim()),
            colour,
            greet: settings::value(text, "salut") != Some("nu"),
            panel: settings::value(text, "profil_panou") != Some("nu"),
        }
    }

    pub fn read() -> Profile {
        let mut buf = [0u8; 4096];
        Profile::from_settings(settings::read(&mut buf))
    }

    pub fn rgb(&self) -> u32 {
        COLOURS[self.colour % COLOURS.len()].1
    }

    /// The (key, value) pairs written to the settings file.
    pub fn pairs(&self) -> [(&'static str, String); 5] {
        [
            ("nume", self.name.clone()),
            ("poza", self.picture.clone()),
            ("culoare_profil", String::from(COLOURS[self.colour % COLOURS.len()].0)),
            ("salut", String::from(if self.greet { "da" } else { "nu" })),
            ("profil_panou", String::from(if self.panel { "da" } else { "nu" })),
        ]
    }

    /// Saves into the settings file (every other line kept); returns the path written.
    pub fn save(&self) -> Result<&'static str, i64> {
        let mut old = [0u8; 4096];
        let mut text = String::from(settings::read(&mut old));
        let mut out = alloc::vec![0u8; 4600];
        for (key, value) in self.pairs() {
            // A value never holds `"` or a line break (the settings file is one line per key).
            let clean: String = value.chars().filter(|c| *c != '"' && *c != '\n' && *c != '\r').collect();
            let n = settings::with(&text, key, &clean, &mut out).ok_or(settings::E_TOO_BIG)?;
            text = String::from(core::str::from_utf8(&out[..n]).unwrap_or(""));
        }
        settings::save(text.as_bytes())
    }
}

/// Up to two capital letters of the name ("Adrian Popescu" -> "AP", "" -> "?").
pub fn initials(name: &str) -> String {
    let mut out: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(|c| c.to_uppercase()).collect();
    if out.is_empty() {
        out.push('?');
    }
    out
}

/// A 24-bit BMP of a `SIDE` x `SIDE` picture (rows bottom-up, no padding: 96 * 3 is a multiple of 4).
pub fn bmp_bytes(pixels: &[u32]) -> Vec<u8> {
    let size = 54 + SIDE * SIDE * 3;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(SIDE as i32).to_le_bytes());
    out.extend_from_slice(&(SIDE as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    for y in (0..SIDE).rev() {
        for &p in &pixels[y * SIDE..(y + 1) * SIDE] {
            out.extend_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8]);
        }
    }
    out
}

/// Reads back a picture written by `bmp_bytes` (anything else: None).
pub fn bmp_pixels(data: &[u8]) -> Option<Vec<u32>> {
    if data.len() != 54 + SIDE * SIDE * 3 || &data[..2] != b"BM" || data[28] != 24 {
        return None;
    }
    let w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]);
    let h = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
    if w != SIDE as i32 || h != SIDE as i32 {
        return None;
    }
    let mut out = alloc::vec![0u32; SIDE * SIDE];
    for row in 0..SIDE {
        let y = SIDE - 1 - row;
        for x in 0..SIDE {
            let at = 54 + (row * SIDE + x) * 3;
            out[y * SIDE + x] = (data[at + 2] as u32) << 16 | (data[at + 1] as u32) << 8 | data[at] as u32;
        }
    }
    Some(out)
}

/// The saved profile picture, if any (the stick's first).
pub fn load_picture() -> Option<Vec<u32>> {
    for path in PICTURE_PATHS {
        let fd = cyber_user::open(path);
        if fd < 0 {
            continue;
        }
        let mut data = alloc::vec![0u8; 54 + SIDE * SIDE * 3 + 1];
        let mut at = 0;
        while at < data.len() {
            let n = cyber_user::read(fd, &mut data[at..]);
            if n <= 0 {
                break;
            }
            at += n as usize;
        }
        cyber_user::close(fd);
        data.truncate(at);
        if let Some(p) = bmp_pixels(&data) {
            return Some(p);
        }
    }
    None
}

/// Writes the profile picture next to the settings file that `settings::save` used (`settings_path`).
pub fn save_picture(settings_path: &str, pixels: &[u32]) -> Result<&'static str, i64> {
    let path = if settings_path.starts_with("/usb/") { PICTURE_PATHS[0] } else { PICTURE_PATHS[1] };
    let data = bmp_bytes(pixels);
    let _ = cyber_user::remove(path);
    let r = cyber_user::create(path, false);
    let fd = if r < 0 { r } else { cyber_user::open(path) };
    if fd < 0 {
        return Err(fd);
    }
    let n = cyber_user::write(fd as u64, &data);
    cyber_user::close(fd);
    if n != data.len() as i64 {
        return Err(if n < 0 { n } else { -10 });
    }
    Ok(path)
}

/// Removes the saved profile picture (back to the initials).
pub fn remove_picture() {
    for path in PICTURE_PATHS {
        let _ = cyber_user::remove(path);
    }
}

/// A `w` x `h` picture cut to its middle square and scaled to `SIDE` x `SIDE` (box average when shrinking).
pub fn square(w: usize, h: usize, pixels: &[u32]) -> Vec<u32> {
    let side = w.min(h).max(1);
    let (x0, y0) = ((w - side.min(w)) / 2, (h - side.min(h)) / 2);
    let mut out = alloc::vec![0u32; SIDE * SIDE];
    for y in 0..SIDE {
        let (sy0, sy1) = (y0 + y * side / SIDE, (y0 + (y + 1) * side / SIDE).max(y0 + y * side / SIDE + 1));
        for x in 0..SIDE {
            let (sx0, sx1) = (x0 + x * side / SIDE, (x0 + (x + 1) * side / SIDE).max(x0 + x * side / SIDE + 1));
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for sy in sy0..sy1.min(h) {
                for sx in sx0..sx1.min(w) {
                    let p = pixels[sy * w + sx];
                    r += (p >> 16) & 0xFF;
                    g += (p >> 8) & 0xFF;
                    b += p & 0xFF;
                    n += 1;
                }
            }
            let n = n.max(1);
            out[y * SIDE + x] = (r / n) << 16 | (g / n) << 8 | b / n;
        }
    }
    out
}

/// Draws the profile's mark in a circle of diameter `d` at (x, y): the picture when given, else the initials on the
/// profile's colour; `bg` is what is around the circle.
pub fn draw(c: &mut Canvas, x: usize, y: usize, d: usize, p: &Profile, picture: Option<&[u32]>, bg: u32) {
    let r2 = (d * d / 4) as isize;
    let half = (d / 2) as isize;
    for dy in 0..d {
        for dx in 0..d {
            let (px, py) = (x + dx, y + dy);
            if px >= c.width || py >= c.height {
                continue;
            }
            let (ox, oy) = (dx as isize - half, dy as isize - half);
            let inside = ox * ox + oy * oy <= r2;
            let colour = if !inside {
                bg
            } else if let Some(pic) = picture {
                pic[(dy * SIDE / d) * SIDE + dx * SIDE / d]
            } else {
                p.rgb()
            };
            c.pixels[py * c.width + px] = colour;
        }
    }
    if picture.is_none() {
        let text = initials(&p.name);
        let scale = if d >= 64 { 4 } else if d >= 32 { 2 } else { 1 };
        use cyber_user::gfx::{GLYPH_H, GLYPH_W};
        let (tw, th) = (text.chars().count() * (GLYPH_W + 1) * scale, GLYPH_H * scale);
        c.text(x + d.saturating_sub(tw) / 2, y + d.saturating_sub(th) / 2, &text, 0x00_FF_FF_FF, scale);
    }
}
