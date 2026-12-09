//! Fonts: the TrueType reader (`ttf`), the rasterizer (`raster`) and `FontSet`, which picks a face for a
//! computed style, measures text for layout and keeps rendered glyphs in a cache.

pub mod raster;
pub mod ttf;

use crate::layout::Fonts;
use crate::style::ComputedStyle;
use alloc::{collections::BTreeMap, rc::Rc, vec::Vec};
use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, Ordering};
pub use raster::{Bitmap, Place};
pub use ttf::{Font, Seg};

/// The styles a family can have; a missing one is made up from the regular face (slanted and / or thickened).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

/// The `ex` and `ch` sizes (in em) of the regular face of each generic family, as f32 bits (0: no face yet). Kept
/// here for the style code, which computes lengths without the font set.
static FONT_RATIOS: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

/// (ex, ch) in em for a generic family: from its regular face once one is added, else the usual fallbacks.
pub fn unit_ratios(g: Generic) -> (f32, f32) {
    let (ex, ch) = (FONT_RATIOS[g as usize * 2].load(Ordering::Relaxed), FONT_RATIOS[g as usize * 2 + 1].load(Ordering::Relaxed));
    if ex != 0 && ch != 0 {
        return (f32::from_bits(ex), f32::from_bits(ch));
    }
    if g == Generic::Ahem { (0.8, 1.0) } else { (0.5, 0.5) }
}

/// The generic families a page can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Generic {
    Sans,
    Serif,
    Mono,
    /// The `Ahem` test font of the web-platform tests (each glyph an em square): only when one is added, as the
    /// WPT runner does from the test checkout; elsewhere a page asking for it gets the sans-serif faces.
    Ahem,
}

/// A face chosen for a style, plus what has to be made up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub index: usize,
    pub skew: f32,
    /// Extra thickness, as a fraction of the font size.
    pub embolden: f32,
}

/// One glyph to draw: the face, the glyph, where its pen sits (relative to the start of the text, on the
/// baseline) and, for the characters a face lacks, a glyph built from two others (a letter and a comma below).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub face: Face,
    pub glyph: u16,
    pub x: f32,
    /// For the made-up ș / ț: the comma glyph and its offset (x, y down) from the pen, in pixels.
    pub below: Option<(u16, f32, f32)>,
}

type Key = (usize, u16, u32, u8, u32, u32);

/// The fonts of the browser: faces by family and style, the glyph cache.
pub struct FontSet {
    faces: Vec<Font<'static>>,
    slots: BTreeMap<(Generic, Slot), usize>,
    cache: RefCell<BTreeMap<Key, Rc<Bitmap>>>,
}

/// The x offsets a glyph is rendered at, per pixel (a quarter of a pixel is fine enough to see no difference).
const SUBPIXEL: f32 = 4.0;

/// Characters some fonts lack, made from a base letter and a comma below (Romanian ș ț Ș Ț, and the
/// cedilla forms ş ţ Ş Ţ shown as the correct comma forms).
fn comma_below(c: char) -> Option<char> {
    match c {
        'ș' | 'ş' => Some('s'),
        'ț' | 'ţ' => Some('t'),
        'Ș' | 'Ş' => Some('S'),
        'Ț' | 'Ţ' => Some('T'),
        _ => None,
    }
}

impl Default for FontSet {
    fn default() -> Self {
        Self::new()
    }
}

impl FontSet {
    pub fn new() -> FontSet {
        FontSet { faces: Vec::new(), slots: BTreeMap::new(), cache: RefCell::new(BTreeMap::new()) }
    }

    /// Adds a face for some generic families and a style. The bytes live as long as the program.
    pub fn add(&mut self, data: &'static [u8], families: &[Generic], slot: Slot) -> Result<(), ttf::Error> {
        let f = Font::parse(data)?;
        if slot == Slot::Regular
            && let Some(x) = f.x_height
        {
            let em = f32::from(f.units_per_em.max(1));
            let ex = f32::from(x) / em;
            let ch = f32::from(f.advance(f.glyph_index('0'))) / em;
            for &g in families {
                FONT_RATIOS[g as usize * 2].store(ex.to_bits(), Ordering::Relaxed);
                FONT_RATIOS[g as usize * 2 + 1].store(ch.to_bits(), Ordering::Relaxed);
            }
        }
        self.faces.push(f);
        let i = self.faces.len() - 1;
        for &g in families {
            self.slots.insert((g, slot), i);
        }
        Ok(())
    }

    pub fn face(&self, i: usize) -> &Font<'static> {
        &self.faces[i]
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The generic family for a `font-family` list: the first name we can map.
    pub fn generic(families: &[alloc::string::String]) -> Generic {
        for f in families {
            let f = f.to_ascii_lowercase();
            match f.as_str() {
                "ahem" => return Generic::Ahem,
                "monospace" | "ui-monospace" => return Generic::Mono,
                "serif" | "ui-serif" => return Generic::Serif,
                "sans-serif" | "system-ui" | "ui-sans-serif" | "-apple-system" | "blinkmacsystemfont" => return Generic::Sans,
                _ => {}
            }
            if ["mono", "courier", "consol", "menlo", "monaco", "code"].iter().any(|k| f.contains(k)) {
                return Generic::Mono;
            }
            if ["times", "georgia", "garamond", "serif", "palatino", "cambria"].iter().any(|k| f.contains(k))
                && !f.contains("sans")
            {
                return Generic::Serif;
            }
            if ["arial", "helvetica", "verdana", "tahoma", "sans", "segoe", "roboto", "ubuntu", "inter", "noto", "go"]
                .iter()
                .any(|k| f.contains(k))
            {
                return Generic::Sans;
            }
        }
        Generic::Serif
    }

    /// The face for a style. Panics if the set is empty.
    pub fn pick(&self, style: &ComputedStyle) -> Face {
        let g = Self::generic(&style.font_family);
        let bold = style.font_weight >= 600;
        let want = match (bold, style.italic) {
            (false, false) => Slot::Regular,
            (true, false) => Slot::Bold,
            (false, true) => Slot::Italic,
            (true, true) => Slot::BoldItalic,
        };
        let find = |g: Generic, s: Slot| {
            self.slots.get(&(g, s)).or_else(|| self.slots.get(&(Generic::Sans, s))).copied()
        };
        if let Some(i) = find(g, want) {
            return Face { index: i, skew: 0.0, embolden: 0.0 };
        }
        // Make up what is missing from the closest face we have.
        let (base, skew, embolden) = match want {
            Slot::BoldItalic => match (find(g, Slot::Bold), find(g, Slot::Italic)) {
                (Some(b), _) => (b, 0.2, 0.0),
                (None, Some(i)) => (i, 0.0, 0.04),
                _ => (find(g, Slot::Regular).unwrap_or(0), 0.2, 0.04),
            },
            Slot::Bold => (find(g, Slot::Regular).unwrap_or(0), 0.0, 0.04),
            Slot::Italic => (find(g, Slot::Regular).unwrap_or(0), 0.2, 0.0),
            Slot::Regular => (0, 0.0, 0.0),
        };
        Face { index: base, skew, embolden }
    }

    fn scale(&self, face: Face, size: f32) -> f32 {
        size / self.faces[face.index].units_per_em as f32
    }

    /// Lays out `text` in a face at `size` pixels: one entry per drawn glyph, with kerning.
    pub fn shape(&self, text: &str, face: Face, size: f32) -> (Vec<Placed>, f32) {
        self.shape_spaced(text, face, size, 0.0, 0.0)
    }

    /// As `shape`, with CSS `letter-spacing` after every character and `word-spacing` after every space.
    pub fn shape_spaced(&self, text: &str, face: Face, size: f32, letter: f32, word: f32) -> (Vec<Placed>, f32) {
        let f = &self.faces[face.index];
        let s = self.scale(face, size);
        let extra = face.embolden * size;
        let mut out = Vec::with_capacity(text.len());
        let mut x = 0.0;
        let mut prev: Option<u16> = None;
        for c in text.chars() {
            let (g, below) = match (f.has_char(c), comma_below(c)) {
                (false, Some(base)) => {
                    let g = f.glyph_index(base);
                    let comma = f.glyph_index(',');
                    // The comma sits under the letter's middle, its top a little under the baseline.
                    let cb = f.bbox(comma).unwrap_or((0, 0, 0, 0));
                    let lb = f.bbox(g).unwrap_or((0, 0, f.advance(g) as i16, 0));
                    let mid = (lb.0 as f32 + lb.2 as f32) / 2.0;
                    let cmid = (cb.0 as f32 + cb.2 as f32) / 2.0;
                    let dy = (cb.3 as f32 + f.units_per_em as f32 * 0.04) * s;
                    (g, Some((comma, (mid - cmid) * s, dy)))
                }
                _ => (f.glyph_index(c), None),
            };
            if let Some(p) = prev {
                x += f.kerning(p, g) as f32 * s;
            }
            // A space the face lacks is drawn blank (as a plain space), not as the missing-glyph box.
            let drawn = if matches!(c, '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}') && !f.has_char(c) { f.glyph_index(' ') } else { g };
            out.push(Placed { face, glyph: drawn, x, below });
            x += advance_of(f, g, c) as f32 * s + extra + letter;
            if c == ' ' || c == '\u{a0}' {
                x += word;
            }
            prev = Some(g);
        }
        (out, x)
    }

    /// The advance width of `text` in a face at `size` pixels.
    pub fn measure(&self, text: &str, face: Face, size: f32) -> f32 {
        let f = &self.faces[face.index];
        let s = self.scale(face, size);
        let extra = face.embolden * size;
        let mut units = 0i32;
        let mut n = 0usize;
        let mut prev: Option<u16> = None;
        for c in text.chars() {
            let g = match (comma_below(c), f.has_char(c)) {
                (Some(base), false) => f.glyph_index(base),
                _ => f.glyph_index(c),
            };
            if let Some(p) = prev {
                units += f.kerning(p, g) as i32;
            }
            units += advance_of(f, g, c) as i32;
            prev = Some(g);
            n += 1;
        }
        units as f32 * s + extra * n as f32
    }

    /// (ascent, descent, line gap) of a face at `size` pixels, all positive.
    pub fn vmetrics(&self, face: Face, size: f32) -> (f32, f32, f32) {
        let f = &self.faces[face.index];
        let s = self.scale(face, size);
        (f.ascent as f32 * s, -(f.descent as f32) * s, f.line_gap.max(0) as f32 * s)
    }

    /// The bitmap of a glyph at `size` pixels with the pen at fractional x `fx` (0..1); cached.
    pub fn render(&self, face: Face, glyph: u16, size: f32, fx: f32) -> Rc<Bitmap> {
        let sub = ((fx - libm_floor(fx) as f32) * SUBPIXEL) as u8 % SUBPIXEL as u8;
        let key = (face.index, glyph, size.to_bits(), sub, face.skew.to_bits(), face.embolden.to_bits());
        if let Some(b) = self.cache.borrow().get(&key) {
            return b.clone();
        }
        let f = &self.faces[face.index];
        let segs = f.outline(glyph);
        let bb = f.bbox(glyph).map_or((0.0, 0.0, 0.0, 0.0), |b| (b.0 as f32, b.1 as f32, b.2 as f32, b.3 as f32));
        let bm = Rc::new(raster::rasterize(
            &segs,
            bb,
            Place { scale: self.scale(face, size), dx: sub as f32 / SUBPIXEL, skew: face.skew, embolden: face.embolden * size },
        ));
        let mut cache = self.cache.borrow_mut();
        // Keep the cache bounded: a page uses a few thousand glyphs at most.
        if cache.len() > 8192 {
            cache.clear();
        }
        cache.insert(key, bm.clone());
        bm
    }

    pub fn cached_glyphs(&self) -> usize {
        self.cache.borrow().len()
    }
}

use raster::libm_floor;

/// East Asian wide and fullwidth characters (UAX #11, the main blocks).
fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1B000..=0x1B2FF | 0x20000..=0x3FFFD)
}

/// A glyph's advance in font units; a wide character the face lacks takes one em, as it would in the fallback
/// font a page expects for it (its box is drawn in that space).
fn advance_of(f: &ttf::Font<'_>, g: u16, c: char) -> u16 {
    if f.has_char(c) {
        return f.advance(g);
    }
    // Space separators the face lacks: their usual widths, in fractions of the em.
    let em = f32::from(f.units_per_em);
    let frac = match c {
        '\u{2000}' | '\u{2002}' => 0.5,
        '\u{2001}' | '\u{2003}' => 1.0,
        '\u{2004}' => 1.0 / 3.0,
        '\u{2005}' => 0.25,
        '\u{2006}' => 1.0 / 6.0,
        '\u{2007}' => return f.advance(f.glyph_index('0')),
        '\u{2008}' => return f.advance(f.glyph_index('.')),
        '\u{2009}' => 0.2,
        '\u{200A}' => 0.1,
        '\u{205F}' => 4.0 / 18.0,
        _ if wide(c) => 1.0,
        _ => return f.advance(g),
    };
    (em * frac) as u16
}

impl Fonts for FontSet {
    fn width(&self, text: &str, style: &ComputedStyle) -> f32 {
        if self.faces.is_empty() {
            return text.chars().count() as f32 * style.font_size * 0.5;
        }
        self.measure(text, self.pick(style), style.font_size)
    }

    fn metrics(&self, style: &ComputedStyle) -> (f32, f32) {
        if self.faces.is_empty() {
            return (style.font_size * 0.8, style.font_size * 0.2);
        }
        let (a, d, _) = self.vmetrics(self.pick(style), style.font_size);
        (a, d)
    }

    fn normal_line_height(&self, style: &ComputedStyle) -> f32 {
        if self.faces.is_empty() {
            return style.font_size * 1.2;
        }
        let (a, d, g) = self.vmetrics(self.pick(style), style.font_size);
        a + d + g
    }
}
