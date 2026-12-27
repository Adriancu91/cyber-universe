//! The names of a font file (OpenType / TrueType, and collections of them), for the fonts of the computer that pages may
//! list (WICG Local Font Access, `queryLocalFonts`). Written after the OpenType specification, the `name` table: nameID 1
//! (family), 2 (subfamily, the "style"), 4 (full name), 6 (PostScript name).

use alloc::string::String;
use alloc::vec::Vec;

/// One font of the computer, as a page sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalFont {
    /// The PostScript name (nameID 6): printable ASCII, fewer than 64 letters, without `[](){}<>/%`.
    pub postscript: String,
    /// The full name (nameID 4), e.g. "Arial Bold".
    pub full: String,
    /// The family (nameID 1), e.g. "Arial".
    pub family: String,
    /// The style (nameID 2), e.g. "Bold".
    pub style: String,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at.checked_add(1)?)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// Is this a PostScript name that pages may be given?
pub fn good_postscript(name: &str) -> bool {
    !name.is_empty() && name.len() < 64 && name.bytes().all(|c| (0x21..=0x7e).contains(&c) && !b"[](){}<>/%".contains(&c))
}

/// The fonts in a file: one for a plain font, several for a collection (`ttcf`); none when it is no such font, or
/// when a font has no good PostScript name (a page could not ask for it).
pub fn names(file: &[u8]) -> Vec<LocalFont> {
    let mut out = Vec::new();
    if file.get(..4) == Some(b"ttcf") {
        let count = u32_at(file, 8).unwrap_or(0).min(1024) as usize;
        for i in 0..count {
            if let Some(f) = u32_at(file, 12 + 4 * i).and_then(|at| one(file, at as usize)) {
                out.push(f);
            }
        }
    } else if let Some(f) = one(file, 0) {
        out.push(f);
    }
    out.retain(|f| good_postscript(&f.postscript));
    out
}

/// The font whose table directory starts at `at`.
fn one(file: &[u8], at: usize) -> Option<LocalFont> {
    let tag = file.get(at..at.checked_add(4)?)?;
    if !matches!(tag, [0, 1, 0, 0] | b"OTTO" | b"true") {
        return None;
    }
    let tables = u16_at(file, at + 4)? as usize;
    let name = (0..tables).find_map(|i| {
        let r = at.checked_add(12 + 16 * i)?;
        (file.get(r..r + 4)? == b"name").then_some(())?;
        let (offset, length) = (u32_at(file, r + 8)? as usize, u32_at(file, r + 12)? as usize);
        file.get(offset..offset.checked_add(length)?)
    })?;
    Some(LocalFont { postscript: pick(name, 6)?, full: pick(name, 4).unwrap_or_default(), family: pick(name, 1).unwrap_or_default(), style: pick(name, 2).unwrap_or_default() })
}

/// The text of one name: US English from Windows, else the Mac's English, else the first one that can be read.
fn pick(table: &[u8], id: u16) -> Option<String> {
    let count = u16_at(table, 2)? as usize;
    let strings = u16_at(table, 4)? as usize;
    let mut best: Option<(u8, String)> = None;
    for i in 0..count {
        let r = 6 + 12 * i;
        let (Some(platform), Some(encoding), Some(language), Some(name)) = (u16_at(table, r), u16_at(table, r + 2), u16_at(table, r + 4), u16_at(table, r + 6)) else { break };
        if name != id {
            continue;
        }
        let (Some(length), Some(offset)) = (u16_at(table, r + 8), u16_at(table, r + 10)) else { break };
        let start = strings + offset as usize;
        let Some(bytes) = table.get(start..start + length as usize) else { continue };
        let (rank, text) = match (platform, encoding) {
            (3, 0 | 1 | 10) | (0, _) => (if platform == 3 && language == 0x409 { 0 } else if platform == 3 { 3 } else { 2 }, utf16(bytes)),
            (1, 0) => (if language == 0 { 1 } else { 4 }, mac_roman(bytes)),
            _ => continue,
        };
        if text.is_empty() {
            continue;
        }
        if best.as_ref().is_none_or(|b| rank < b.0) {
            best = Some((rank, text));
        }
    }
    best.map(|b| b.1)
}

fn utf16(b: &[u8]) -> String {
    char::decode_utf16(b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('\u{fffd}')).collect()
}

/// Mac Roman: the upper half, after Apple's mapping table (`VENDORS/APPLE/ROMAN.TXT` of the Unicode data; written out by a script).
fn mac_roman(b: &[u8]) -> String {
    const HIGH: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
    b.iter().map(|&c| if c < 0x80 { c as char } else { HIGH.chars().nth(c as usize - 0x80).unwrap_or('\u{fffd}') }).collect()
}
